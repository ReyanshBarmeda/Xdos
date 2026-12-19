//! PCI config space (port I/O).

use crate::cpu::{inl, outl};
use crate::println;
use core::sync::atomic::{AtomicUsize, Ordering};

static DEVICE_COUNT: AtomicUsize = AtomicUsize::new(0);

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;

#[derive(Clone, Copy, Debug)]
pub struct PciDevice {
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub vendor: u16,
    pub device: u16,
    pub class: u8,
    pub subclass: u8,
}

fn config_read32(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
    unsafe {
        let address = 0x8000_0000u32
            | u32::from(bus) << 16
            | u32::from(slot) << 11
            | u32::from(func) << 8
            | u32::from(offset & 0xFC);
        // CONFIG_ADDRESS and CONFIG_DATA are 32-bit registers. Byte-wide
        // writes to 0xCF8+n do not set the upper address bytes (they hit
        // unrelated ports), which made every slot read back the same
        // garbage vendor/device id.
        outl(CONFIG_ADDRESS, address);
        inl(CONFIG_DATA)
    }
}

pub fn scan() -> alloc::vec::Vec<PciDevice> {
    let mut found = alloc::vec::Vec::new();
    for bus in 0..=0 {
        for slot in 0..32 {
            for func in 0..8 {
                let reg = config_read32(bus, slot, func, 0);
                let vendor = (reg & 0xFFFF) as u16;
                if vendor == 0xFFFF {
                    continue;
                }
                let device = (reg >> 16) as u16;
                let class_reg = config_read32(bus, slot, func, 0x08);
                let class = ((class_reg >> 24) & 0xFF) as u8;
                let subclass = ((class_reg >> 16) & 0xFF) as u8;
                found.push(PciDevice {
                    bus,
                    slot,
                    func,
                    vendor,
                    device,
                    class,
                    subclass,
                });
                if func == 0 {
                    // Header type (config offset 0x0C, bits 16-23) bit 7
                    // is the multifunction flag; when clear, only
                    // function 0 exists for this slot.
                    let header = config_read32(bus, slot, func, 0x0C);
                    if header & (1 << 23) == 0 {
                        break;
                    }
                }
            }
        }
    }
    found
}

pub fn init() -> alloc::vec::Vec<PciDevice> {
    let devices = scan();
    DEVICE_COUNT.store(devices.len(), Ordering::Relaxed);
    println!("[ ok ] PCI: {} device(s)", devices.len());
    for d in &devices {
        println!(
            "       {:02x}:{:02x}.{} {:04x}:{:04x} class {:02x}/{:02x}",
            d.bus,
            d.slot,
            d.func,
            d.vendor,
            d.device,
            d.class,
            d.subclass
        );
    }
    devices
}

/// Number of PCI functions found during the boot scan.
pub fn device_count() -> usize {
    DEVICE_COUNT.load(Ordering::Relaxed)
}
