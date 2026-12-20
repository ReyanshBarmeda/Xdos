#!/usr/bin/env python3
"""Build the small PE32+ regression fixtures used by the QEMU test matrix:

  assets/exe/reloc.exe   - preferred base 0x400000, uses a DIR64 base
                           relocation to print through a relocated pointer
  assets/exe/bigbss.exe  - 72 MiB sparse SizeOfImage with a 40 MiB zeroed
                           .bss section; prints from the far end of .bss
  assets/exe/memapi.exe  - exercises GetProcessHeap/HeapAlloc/HeapFree
                           and VirtualAlloc/VirtualFree (reserve+commit)
  assets/exe/crash.exe   - writes to NULL to verify ring-3 fault isolation
  assets/exe/spin.exe    - busy-loops for several seconds printing a start
                           and end marker to verify user-mode preemption

The release ramfs embeds only hello.exe. Build a development ISO with
the fixtures using:

    powershell -File build-windows.ps1 iso -TestFixtures

Run from the repository root to regenerate the binaries:

    python tools/make-test-exes.py
"""

import os
import struct

SECTION_ALIGN = 0x1000
FILE_ALIGN = 0x200
SIZE_OF_HEADERS = 0x400
DEFAULT_BASE = 0x140000000
KERNEL32 = b"KERNEL32.DLL\x00"


def align_up(v, a):
    return (v + a - 1) & ~(a - 1)


def build_idata(base_rva, funcs):
    """Build one KERNEL32 import descriptor + ILT + hint/names + IAT."""
    n = len(funcs)
    desc_off = 0
    ilt_off = 0x40
    ilt_size = (n + 1) * 8
    dll_off = align_up(ilt_off + ilt_size, 8)
    hint_off = align_up(dll_off + len(KERNEL32), 8)

    cursor = hint_off
    hint_rvas = []
    for name in funcs:
        hint_rvas.append(base_rva + cursor)
        cursor += align_up(2 + len(name) + 1, 2)
    iat_off = align_up(cursor, 8)
    total = iat_off + (n + 1) * 8
    data = bytearray(total)

    # Import descriptor 0; descriptor 1 remains the null terminator.
    struct.pack_into(
        "<IIIII",
        data,
        desc_off,
        base_rva + ilt_off,
        0,
        0,
        base_rva + dll_off,
        base_rva + iat_off,
    )
    for i, rva in enumerate(hint_rvas):
        struct.pack_into("<Q", data, ilt_off + i * 8, rva)
    data[dll_off : dll_off + len(KERNEL32)] = KERNEL32

    cursor = hint_off
    for i, name in enumerate(funcs):
        raw = name.encode("ascii")
        struct.pack_into("<H", data, cursor, 0)
        data[cursor + 2 : cursor + 2 + len(raw)] = raw
        data[cursor + 2 + len(raw)] = 0
        cursor += align_up(2 + len(raw) + 1, 2)

    iat = {name: base_rva + iat_off + i * 8 for i, name in enumerate(funcs)}
    return bytes(data), iat, total


def build_relocs(base_rva, entries):
    """entries: list of (rva, type) for DIR64/HIGHLOW/HIGH/LOW."""
    pages = {}
    for rva, kind in entries:
        pages.setdefault(rva & ~0xFFF, []).append((rva & 0xFFF, kind))

    data = bytearray()
    for page in sorted(pages):
        items = pages[page]
        if len(items) % 2 != 0:
            items.append((0, 0))  # ABSOLUTE padding keeps SizeOfBlock 4-aligned
        block_size = 8 + len(items) * 2
        data.extend(struct.pack("<II", page, block_size))
        for off, kind in items:
            data.extend(struct.pack("<H", ((kind & 0xF) << 12) | (off & 0xFFF)))
    return bytes(data)


def build_pe(image_base, entry_rva, sections, import_dir=None, reloc_dir=None):
    """sections: list of dict(name, va, data, vsize?, chars)."""
    raw_cursor = SIZE_OF_HEADERS
    meta = []
    for sec in sections:
        data = sec["data"]
        raw_size = align_up(len(data), FILE_ALIGN) if data else 0
        if raw_size:
            raw_off = raw_cursor
            raw_cursor += raw_size
        else:
            raw_off = 0
        vsize = max(sec.get("vsize", len(data)), raw_size)
        meta.append(
            {
                "name": sec["name"],
                "va": sec["va"],
                "vsize": vsize,
                "raw_off": raw_off,
                "raw_size": raw_size,
                "data": data,
                "chars": sec["chars"],
            }
        )

    size_of_image = align_up(
        max(SIZE_OF_HEADERS, max(m["va"] + max(m["vsize"], m["raw_size"]) for m in meta)),
        SECTION_ALIGN,
    )
    if size_of_image > 0xFFFFFFFF:
        raise ValueError("image too large")

    data = bytearray(raw_cursor)

    # DOS header
    struct.pack_into("<H", data, 0x00, 0x5A4D)
    struct.pack_into("<I", data, 0x3C, 0x40)

    # PE signature + COFF header
    pe = 0x40
    data[pe : pe + 4] = b"PE\x00\x00"
    coff = pe + 4
    opt_size = 0xF0
    struct.pack_into(
        "<HHIIIHH",
        data,
        coff,
        0x8664,  # AMD64
        len(meta),
        0,
        0,
        0,
        opt_size,
        0x0022,  # EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE
    )

    opt = coff + 20
    struct.pack_into("<HBB", data, opt, 0x020B, 1, 0)
    size_of_code = sum(m["raw_size"] for m in meta if m["chars"] & 0x20)
    size_of_init = sum(
        m["raw_size"]
        for m in meta
        if not (m["chars"] & 0x20) and m["raw_size"] and m["name"] != b".bss\x00\x00\x00\x00"
    )
    struct.pack_into("<I", data, opt + 0x04, size_of_code)
    struct.pack_into("<I", data, opt + 0x08, size_of_init)
    struct.pack_into("<I", data, opt + 0x10, entry_rva)
    struct.pack_into("<I", data, opt + 0x14, 0x1000)
    struct.pack_into("<Q", data, opt + 0x18, image_base)
    struct.pack_into("<I", data, opt + 0x20, SECTION_ALIGN)
    struct.pack_into("<I", data, opt + 0x24, FILE_ALIGN)
    struct.pack_into("<HHHHHH", data, opt + 0x28, 6, 0, 0, 0, 6, 0)
    struct.pack_into("<I", data, opt + 0x38, size_of_image)
    struct.pack_into("<I", data, opt + 0x3C, SIZE_OF_HEADERS)
    struct.pack_into("<H", data, opt + 0x44, 3)  # CUI
    struct.pack_into("<H", data, opt + 0x46, 0x0100)  # NX_COMPAT
    struct.pack_into("<QQQQ", data, opt + 0x48, 0x100000, 0x1000, 0x100000, 0x1000)
    struct.pack_into("<I", data, opt + 0x6C, 16)
    if import_dir is not None:
        struct.pack_into("<II", data, opt + 0x70 + 1 * 8, import_dir[0], import_dir[1])
    if reloc_dir is not None:
        struct.pack_into("<II", data, opt + 0x70 + 5 * 8, reloc_dir[0], reloc_dir[1])

    sec_table = opt + opt_size
    for i, m in enumerate(meta):
        off = sec_table + i * 40
        name = m["name"][:8].ljust(8, b"\x00")
        struct.pack_into(
            "<8sIIIIIIHHI",
            data,
            off,
            name,
            m["vsize"],
            m["va"],
            m["raw_size"],
            m["raw_off"],
            0,
            0,
            0,
            0,
            m["chars"],
        )

    for m in meta:
        if m["data"]:
            lo = m["raw_off"]
            data[lo : lo + len(m["data"])] = m["data"]

    return bytes(data)


class Asm:
    def __init__(self, text_rva, iat):
        self.text_rva = text_rva
        self.iat = iat
        self.code = bytearray()
        self.labels = {}
        self.fixups = []
        self.fixups8 = []

    def emit(self, raw):
        self.code.extend(raw)

    def u32(self, value):
        self.code.extend(struct.pack("<I", value & 0xFFFFFFFF))

    def imm64(self, value):
        self.code.extend(struct.pack("<Q", value & 0xFFFFFFFFFFFFFFFF))

    def _rip_disp(self, target_rva):
        next_rip = self.text_rva + len(self.code) + 4
        return struct.pack("<i", target_rva - next_rip)

    def call_iat(self, name):
        self.emit(b"\xFF\x15")
        self.emit(self._rip_disp(self.iat[name]))

    def mov_rdx_ptr(self, rva):
        self.emit(b"\x48\x8B\x15")
        self.emit(self._rip_disp(rva))

    def mov_rax_ptr(self, rva):
        self.emit(b"\x48\x8B\x05")
        self.emit(self._rip_disp(rva))

    def mov_ptr_rax(self, rva):
        self.emit(b"\x48\x89\x05")
        self.emit(self._rip_disp(rva))

    def lea_rdx(self, rva):
        self.emit(b"\x48\x8D\x15")
        self.emit(self._rip_disp(rva))

    def lea_r9(self, rva):
        self.emit(b"\x4C\x8D\x0D")
        self.emit(self._rip_disp(rva))

    def mov_ecx(self, value):
        self.emit(b"\xB9" + struct.pack("<I", value & 0xFFFFFFFF))

    def mov_edx(self, value):
        self.emit(b"\xBA" + struct.pack("<I", value & 0xFFFFFFFF))

    def mov_r8d(self, value):
        self.emit(b"\x41\xB8" + struct.pack("<I", value & 0xFFFFFFFF))

    def mov_r9d(self, value):
        self.emit(b"\x41\xB9" + struct.pack("<I", value & 0xFFFFFFFF))

    def mov_rax_imm64(self, value):
        self.emit(b"\x48\xB8")
        self.imm64(value)

    def mov_rcx_imm32(self, value):
        self.emit(b"\x48\xC7\xC1" + struct.pack("<i", value))

    def store_rax(self, disp):
        self.emit(b"\x48\x89\x44\x24" + bytes([disp]))

    def load_rcx(self, disp):
        self.emit(b"\x48\x8B\x4C\x24" + bytes([disp]))

    def load_rdx(self, disp):
        self.emit(b"\x48\x8B\x54\x24" + bytes([disp]))

    def load_r8(self, disp):
        self.emit(b"\x4C\x8B\x44\x24" + bytes([disp]))

    def mov_qword_rsp20_zero(self):
        self.emit(b"\x48\xC7\x44\x24\x20\x00\x00\x00\x00")

    def jmp(self, label):
        self.emit(b"\xE9")
        off = len(self.code)
        self.u32(0)
        self.fixups.append((off, label))

    def jz(self, label):
        self.emit(b"\x0F\x84")
        off = len(self.code)
        self.u32(0)
        self.fixups.append((off, label))

    def jnz(self, label):
        self.emit(b"\x0F\x85")
        off = len(self.code)
        self.u32(0)
        self.fixups.append((off, label))

    def jnz8(self, label):
        self.emit(b"\x75")
        off = len(self.code)
        self.emit(b"\x00")
        self.fixups8.append((off, label))

    def label(self, name):
        self.labels[name] = len(self.code)

    def finish(self):
        for off, label in self.fixups:
            target = self.labels[label]
            struct.pack_into("<i", self.code, off, target - (off + 4))
        for off, label in self.fixups8:
            rel = self.labels[label] - (off + 1)
            if not -128 <= rel <= 127:
                raise ValueError(f"short jump out of range: {label}")
            self.code[off] = rel & 0xFF
        return bytes(self.code)


def emit_writefile(a, out_local, ptr_local, length, written_rva):
    a.load_rcx(out_local)
    a.load_rdx(ptr_local)
    a.mov_r8d(length)
    a.lea_r9(written_rva)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")


# ---------------------------------------------------------------------
# reloc.exe
# ---------------------------------------------------------------------
def make_reloc():
    text_rva, rdata_rva, idata_rva, reloc_rva = 0x1000, 0x2000, 0x3000, 0x4000
    preferred_base = 0x00400000
    written_rva = rdata_rva + 0x48
    message = b"reloc-ok: base relocations applied\r\n"

    idata, iat, _ = build_idata(idata_rva, ["GetStdHandle", "WriteFile", "ExitProcess"])
    rdata = bytearray(0x80)
    rdata[0 : len(message)] = message
    # Absolute pointer to the message at its preferred-base address. Only
    # the DIR64 relocation below makes it valid after loading at 4 GiB+.
    struct.pack_into("<Q", rdata, 0x40, preferred_base + rdata_rva)

    a = Asm(text_rva, iat)
    a.emit(b"\x48\x83\xEC\x28")  # sub rsp, 0x28
    a.mov_rcx_imm32(-11)
    a.call_iat("GetStdHandle")
    a.emit(b"\x48\x89\xC3")  # mov rbx, rax
    a.emit(b"\x48\x89\xD9")  # mov rcx, rbx
    a.mov_rdx_ptr(rdata_rva + 0x40)
    a.mov_r8d(len(message))
    a.lea_r9(written_rva)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    a.emit(b"\x31\xC9")  # xor ecx, ecx
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    code = a.finish()

    reloc = build_relocs(reloc_rva, [(rdata_rva + 0x40, 10)])
    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
        {"name": b".reloc", "va": reloc_rva, "data": reloc, "chars": 0x42000040},
    ]
    return build_pe(
        preferred_base,
        text_rva,
        sections,
        import_dir=(idata_rva, 40),
        reloc_dir=(reloc_rva, len(reloc)),
    )


# ---------------------------------------------------------------------
# bigbss.exe
# ---------------------------------------------------------------------
def make_bigbss():
    text_rva, rdata_rva, idata_rva = 0x1000, 0x2000, 0x3000
    bss_rva = 0x0200_0000
    bss_size = 0x0280_0000  # 40 MiB
    bss_end = bss_rva + bss_size
    slot = bss_end - 16
    written_rva = rdata_rva + 0x40
    marker = int.from_bytes(b"bss-ok\r\n", "little")

    idata, iat, _ = build_idata(idata_rva, ["GetStdHandle", "WriteFile", "ExitProcess"])
    rdata = bytearray(0x80)

    a = Asm(text_rva, iat)
    a.emit(b"\x48\x83\xEC\x28")
    a.mov_rax_ptr(bss_rva)
    a.emit(b"\x48\x85\xC0")  # test rax, rax
    a.jnz("fail")
    a.mov_rax_ptr(slot)
    a.emit(b"\x48\x85\xC0")
    a.jnz("fail")
    a.mov_rax_imm64(marker)
    a.mov_ptr_rax(slot)
    a.mov_rcx_imm32(-11)
    a.call_iat("GetStdHandle")
    a.emit(b"\x48\x89\xC1")  # mov rcx, rax
    a.lea_rdx(slot)
    a.mov_r8d(8)
    a.lea_r9(written_rva)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    a.emit(b"\x31\xC9")
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    a.label("fail")
    a.mov_ecx(1)
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    code = a.finish()

    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
        {
            "name": b".bss",
            "va": bss_rva,
            "data": b"",
            "vsize": bss_size,
            "chars": 0xC0000080,
        },
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# memapi.exe
# ---------------------------------------------------------------------
def make_memapi():
    text_rva, rdata_rva, idata_rva = 0x1000, 0x2000, 0x3000
    written_rva = rdata_rva + 0x40
    funcs = [
        "GetStdHandle",
        "WriteFile",
        "ExitProcess",
        "GetProcessHeap",
        "HeapAlloc",
        "HeapFree",
        "VirtualAlloc",
        "VirtualFree",
    ]
    idata, iat, _ = build_idata(idata_rva, funcs)
    rdata = bytearray(0x80)

    mark1 = int.from_bytes(b"heap-ok\n", "little")
    mark2 = int.from_bytes(b"heap2ok\n", "little")
    mark3 = int.from_bytes(b"valloc!\n", "little")
    mark4 = int.from_bytes(b"commit!\n", "little")
    out, heap, ptr, vptr = 0x28, 0x30, 0x38, 0x40

    a = Asm(text_rva, iat)
    a.emit(b"\x48\x83\xEC\x58")  # sub rsp, 0x58 (8 local qwords + shadow)
    a.mov_rcx_imm32(-11)
    a.call_iat("GetStdHandle")
    a.store_rax(out)

    a.call_iat("GetProcessHeap")
    a.store_rax(heap)
    a.emit(b"\x48\x85\xC0")
    a.jz("fail2")

    # HeapAlloc(heap, HEAP_ZERO_MEMORY, 64), verify zero, fill, WriteFile.
    a.load_rcx(heap)
    a.mov_edx(8)
    a.mov_r8d(64)
    a.call_iat("HeapAlloc")
    a.emit(b"\x48\x85\xC0")
    a.jz("fail2")
    a.store_rax(ptr)
    a.load_rdx(ptr)
    a.emit(b"\x48\x8B\x02")  # mov rax, [rdx]
    a.emit(b"\x48\x85\xC0")
    a.jnz("fail2")
    a.mov_rax_imm64(mark1)
    a.load_rdx(ptr)
    a.emit(b"\x48\x89\x02")  # mov [rdx], rax
    emit_writefile(a, out, ptr, 8, written_rva)
    a.load_rcx(heap)
    a.emit(b"\x31\xD2")  # xor edx, edx
    a.load_r8(ptr)
    a.call_iat("HeapFree")
    a.emit(b"\x85\xC0")
    a.jz("fail3")

    # Second HeapAlloc reuses/splits the freed block; write + print + free.
    a.load_rcx(heap)
    a.emit(b"\x31\xD2")
    a.mov_r8d(32)
    a.call_iat("HeapAlloc")
    a.emit(b"\x48\x85\xC0")
    a.jz("fail4")
    a.store_rax(ptr)
    a.mov_rax_imm64(mark2)
    a.load_rdx(ptr)
    a.emit(b"\x48\x89\x02")
    emit_writefile(a, out, ptr, 8, written_rva)
    a.load_rcx(heap)
    a.emit(b"\x31\xD2")
    a.load_r8(ptr)
    a.call_iat("HeapFree")
    a.emit(b"\x85\xC0")
    a.jz("fail4")

    # VirtualAlloc(NULL, 0x2000, MEM_RESERVE|MEM_COMMIT, PAGE_READWRITE)
    a.emit(b"\x31\xC9")  # xor ecx, ecx
    a.mov_edx(0x2000)
    a.mov_r8d(0x3000)
    a.mov_r9d(0x04)
    a.call_iat("VirtualAlloc")
    a.emit(b"\x48\x85\xC0")
    a.jz("fail5")
    a.store_rax(vptr)
    # Write a marker at offset 0x1000 (second page) and print from there.
    a.mov_rax_imm64(mark3)
    a.load_rdx(vptr)
    a.emit(b"\x48\x89\x82\x00\x10\x00\x00")  # mov [rdx+0x1000], rax
    a.emit(b"\x48\x8D\x92\x00\x10\x00\x00")  # lea rdx, [rdx+0x1000]
    a.load_rcx(out)
    a.mov_r8d(8)
    a.lea_r9(written_rva)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    a.load_rcx(vptr)
    a.emit(b"\x31\xD2")
    a.mov_r8d(0x8000)  # MEM_RELEASE
    a.call_iat("VirtualFree")
    a.emit(b"\x85\xC0")
    a.jz("fail6")

    # Reserve a page, then commit it at the returned base.
    a.emit(b"\x31\xC9")
    a.mov_edx(0x1000)
    a.mov_r8d(0x2000)  # MEM_RESERVE
    a.mov_r9d(0x01)  # PAGE_NOACCESS
    a.call_iat("VirtualAlloc")
    a.emit(b"\x48\x85\xC0")
    a.jz("fail7")
    a.store_rax(vptr)
    a.load_rcx(vptr)
    a.mov_edx(0x1000)
    a.mov_r8d(0x1000)  # MEM_COMMIT
    a.mov_r9d(0x04)  # PAGE_READWRITE
    a.call_iat("VirtualAlloc")
    a.emit(b"\x48\x85\xC0")
    a.jz("fail8")
    a.emit(b"\x48\x3B\x44\x24" + bytes([vptr]))  # cmp rax, [rsp+0x40]
    a.jnz("fail8")
    a.mov_rax_imm64(mark4)
    a.load_rdx(vptr)
    a.emit(b"\x48\x89\x02")
    emit_writefile(a, out, vptr, 8, written_rva)
    a.load_rcx(vptr)
    a.emit(b"\x31\xD2")
    a.mov_r8d(0x8000)
    a.call_iat("VirtualFree")
    a.emit(b"\x85\xC0")
    a.jz("fail9")

    # Success exit 0.
    a.emit(b"\x31\xC9")
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")

    for code, label in [
        (2, "fail2"),
        (3, "fail3"),
        (4, "fail4"),
        (5, "fail5"),
        (6, "fail6"),
        (7, "fail7"),
        (8, "fail8"),
        (9, "fail9"),
    ]:
        a.label(label)
        a.mov_ecx(code)
        a.jmp("fail_common")
    a.label("fail_common")
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    code = a.finish()

    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# crash.exe
# ---------------------------------------------------------------------
def make_crash():
    text_rva, idata_rva = 0x1000, 0x3000
    idata, iat, _ = build_idata(idata_rva, ["GetStdHandle", "WriteFile", "ExitProcess"])

    a = Asm(text_rva, iat)
    # xor eax, eax; mov [rax], rax -> #PF (write to NULL); jmp $
    a.emit(bytes.fromhex("31 C0 48 89 00 EB FE"))
    code = a.finish()

    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# spin.exe
# ---------------------------------------------------------------------
def make_spin():
    text_rva, rdata_rva, idata_rva = 0x1000, 0x2000, 0x3000
    written_rva = rdata_rva + 0x40
    start = b"spin-start\r\n"
    done = b"spin-done\r\n"

    idata, iat, _ = build_idata(idata_rva, ["GetStdHandle", "WriteFile", "ExitProcess"])
    rdata = bytearray(0x80)
    rdata[0 : len(start)] = start
    rdata[0x10 : 0x10 + len(done)] = done

    a = Asm(text_rva, iat)
    a.emit(b"\x48\x83\xEC\x28")  # sub rsp, 0x28
    a.mov_rcx_imm32(-11)
    a.call_iat("GetStdHandle")
    a.emit(b"\x48\x89\xC3")  # mov rbx, rax
    a.emit(b"\x48\x89\xD9")  # mov rcx, rbx
    a.lea_rdx(rdata_rva)
    a.mov_r8d(len(start))
    a.lea_r9(written_rva)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")

    # Busy loop: 3 outer passes of 0x04000000 inner iterations. Keeps the
    # process in ring 3 for several seconds (roughly 5 s under TCG) for the
    # timer to preempt it while kernel tasks keep ticking.
    a.emit(b"\x41\xBA" + struct.pack("<I", 3))  # mov r10d, 3
    a.label("outer")
    a.emit(b"\xB9" + struct.pack("<I", 0x04000000))  # mov ecx, 0x04000000
    a.label("inner")
    a.emit(b"\xFF\xC9")  # dec ecx
    a.jnz8("inner")
    a.emit(b"\x41\xFF\xCA")  # dec r10d
    a.jnz8("outer")

    a.emit(b"\x48\x89\xD9")  # mov rcx, rbx
    a.lea_rdx(rdata_rva + 0x10)
    a.mov_r8d(len(done))
    a.lea_r9(written_rva)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    a.emit(b"\x31\xC9")  # xor ecx, ecx
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    code = a.finish()

    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out_dir = os.path.join(root, "assets", "exe")
    os.makedirs(out_dir, exist_ok=True)
    outputs = {
        "reloc.exe": make_reloc(),
        "bigbss.exe": make_bigbss(),
        "memapi.exe": make_memapi(),
        "crash.exe": make_crash(),
        "spin.exe": make_spin(),
    }
    for name, blob in outputs.items():
        path = os.path.join(out_dir, name)
        with open(path, "wb") as f:
            f.write(blob)
        print(f"wrote {path} ({len(blob)} bytes)")


if __name__ == "__main__":
    main()
