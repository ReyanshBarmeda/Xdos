//! Multiboot2 information — framebuffer, cmdline, memory tags.

#[derive(Clone, Copy, Debug, Default)]
pub struct FramebufferInfo {
    pub addr: u64,
    pub pitch: u64,
    pub width: u32,
    pub height: u32,
    pub bpp: u8,
    /// Multiboot2 framebuffer type: 1 = direct RGB, 2 = EGA text.
    pub fb_type: u8,
    pub red_pos: u8,
    pub red_size: u8,
    pub green_pos: u8,
    pub green_size: u8,
    pub blue_pos: u8,
    pub blue_size: u8,
}

const TAG_END: u32 = 0;
const TAG_CMDLINE: u32 = 1;
const TAG_MODULE: u32 = 3;
const TAG_FRAMEBUFFER: u32 = 8;

/// Maximum number of Multiboot2 boot modules (initrd images) we track.
pub const MAX_MODULES: usize = 4;

/// One boot module loaded by GRUB (`module2`). `start`/`end` are physical
/// addresses of the module payload; the direct map reaches them.
#[derive(Clone, Copy, Debug, Default)]
pub struct BootModule {
    pub start: u64,
    pub end: u64,
    pub cmdline: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub struct BootInfo {
    pub framebuffer: Option<FramebufferInfo>,
    pub cmdline: Option<&'static str>,
    pub modules: [BootModule; MAX_MODULES],
    pub module_count: usize,
}

impl Default for BootInfo {
    fn default() -> Self {
        BootInfo {
            framebuffer: None,
            cmdline: None,
            modules: [BootModule::default(); MAX_MODULES],
            module_count: 0,
        }
    }
}

static mut STORED: BootInfo = BootInfo {
    framebuffer: None,
    cmdline: None,
    modules: [BootModule {
        start: 0,
        end: 0,
        cmdline: None,
    }; MAX_MODULES],
    module_count: 0,
};

/// Parse tags once during early boot.
///
/// # Safety
/// `info_addr` must be the Multiboot2 pointer from GRUB.
pub unsafe fn init(info_addr: u64) -> BootInfo {
    let mut info = BootInfo::default();
    if info_addr == 0 {
        store(info);
        return info;
    }

    let total_size = *(info_addr as *const u32) as u64;
    let mut tag_addr = info_addr + 8;
    let end = info_addr + total_size;

    while tag_addr < end {
        let tag_type = *(tag_addr as *const u32);
        let tag_size = *((tag_addr + 4) as *const u32) as u64;
        if tag_type == TAG_END {
            break;
        }

        match tag_type {
            TAG_CMDLINE => {
                let s_ptr = (tag_addr + 8) as *const u8;
                if let Some(s) = cstr_to_str(s_ptr) {
                    info.cmdline = Some(s);
                }
            }
            TAG_MODULE => {
                // u32 type, u32 size, u32 mod_start, u32 mod_end, char cmdline[]
                if tag_size >= 16 {
                    let start = *((tag_addr + 8) as *const u32) as u64;
                    let end = *((tag_addr + 12) as *const u32) as u64;
                    let cmdline = cstr_to_str((tag_addr + 16) as *const u8);
                    if start < end && info.module_count < MAX_MODULES {
                        info.modules[info.module_count] = BootModule {
                            start,
                            end,
                            cmdline,
                        };
                        info.module_count += 1;
                    }
                }
            }
            TAG_FRAMEBUFFER => {
                if tag_size >= 32 {
                    let addr = *((tag_addr + 8) as *const u64);
                    let pitch = *((tag_addr + 16) as *const u32) as u64;
                    let width = *((tag_addr + 20) as *const u32);
                    let height = *((tag_addr + 24) as *const u32);
                    let bpp = *((tag_addr + 28) as *const u8);
                    let fb_type = *((tag_addr + 29) as *const u8);

                    // Defaults used when the tag is too short to carry the
                    // colour layout, or reports all-zero fields.
                    let (mut red_pos, mut red_size) = match bpp {
                        16 => (11, 5),
                        24 | 32 => (16, 8),
                        _ => (0, 0),
                    };
                    let (mut green_pos, mut green_size) = match bpp {
                        16 => (5, 6),
                        24 | 32 => (8, 8),
                        _ => (0, 0),
                    };
                    let (mut blue_pos, mut blue_size) = match bpp {
                        16 => (0, 5),
                        24 | 32 => (0, 8),
                        _ => (0, 0),
                    };

                    if tag_size >= 38 && fb_type == 1 {
                        let rp = *((tag_addr + 32) as *const u8);
                        let rs = *((tag_addr + 33) as *const u8);
                        let gp = *((tag_addr + 34) as *const u8);
                        let gs = *((tag_addr + 35) as *const u8);
                        let bp = *((tag_addr + 36) as *const u8);
                        let bs = *((tag_addr + 37) as *const u8);
                        if rs != 0 && gs != 0 && bs != 0 {
                            red_pos = rp;
                            red_size = rs;
                            green_pos = gp;
                            green_size = gs;
                            blue_pos = bp;
                            blue_size = bs;
                        }
                    }

                    // EGA text mode (type 2) or anything that isn't a linear
                    // RGB framebuffer is not usable by the graphics layer.
                    if addr != 0 && width > 0 && height > 0 && bpp >= 8 && fb_type != 2 {
                        info.framebuffer = Some(FramebufferInfo {
                            addr,
                            pitch,
                            width,
                            height,
                            bpp,
                            fb_type,
                            red_pos,
                            red_size,
                            green_pos,
                            green_size,
                            blue_pos,
                            blue_size,
                        });
                    }
                }
            }
            _ => {}
        }

        tag_addr += (tag_size + 7) & !7;
    }

    store(info);
    info
}

pub fn get() -> BootInfo {
    unsafe { STORED }
}

unsafe fn store(info: BootInfo) {
    STORED = info;
}

unsafe fn cstr_to_str(ptr: *const u8) -> Option<&'static str> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
        if len > 4096 {
            return None;
        }
    }
    let slice = core::slice::from_raw_parts(ptr, len);
    core::str::from_utf8(slice).ok()
}
