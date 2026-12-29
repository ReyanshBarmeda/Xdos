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

    def _jcc(self, opcode, label):
        self.emit(b"\x0F" + bytes([opcode]))
        off = len(self.code)
        self.u32(0)
        self.fixups.append((off, label))

    def jz(self, label):
        self._jcc(0x84, label)

    def jnz(self, label):
        self._jcc(0x85, label)

    def jb(self, label):
        self._jcc(0x82, label)

    def jae(self, label):
        self._jcc(0x83, label)

    def jbe(self, label):
        self._jcc(0x86, label)

    def ja(self, label):
        self._jcc(0x87, label)

    def label(self, name):
        self.labels[name] = len(self.code)

    def sub_rsp(self, n):
        if n <= 127:
            self.emit(b"\x48\x83\xEC" + bytes([n]))
        else:
            self.emit(b"\x48\x81\xEC" + struct.pack("<I", n))

    def _rip(self, prefix, rva):
        self.emit(prefix)
        self.emit(self._rip_disp(rva))

    _LEA_PREFIX = {
        "rax": b"\x48\x8D\x05",
        "rcx": b"\x48\x8D\x0D",
        "rdx": b"\x48\x8D\x15",
        "rbx": b"\x48\x8D\x1D",
        "r8": b"\x4C\x8D\x05",
        "r9": b"\x4C\x8D\x0D",
    }
    _LOAD_PREFIX = {
        "rax": b"\x48\x8B\x05",
        "rcx": b"\x48\x8B\x0D",
        "rdx": b"\x48\x8B\x15",
        "rbx": b"\x48\x8B\x1D",
        "r8": b"\x4C\x8B\x05",
        "r9": b"\x4C\x8B\x0D",
    }
    _STORE_PREFIX = {
        "rax": b"\x48\x89\x05",
        "rcx": b"\x48\x89\x0D",
        "rdx": b"\x48\x89\x15",
        "rbx": b"\x48\x89\x1D",
        "r8": b"\x4C\x89\x05",
        "r9": b"\x4C\x89\x0D",
    }

    def lea(self, reg, rva):
        """lea reg, [rip + rva]"""
        self._rip(self._LEA_PREFIX[reg], rva)

    def load_reg(self, reg, rva):
        """mov reg, qword ptr [rip + rva]"""
        self._rip(self._LOAD_PREFIX[reg], rva)

    def store_reg(self, reg, rva):
        """mov qword ptr [rip + rva], reg"""
        self._rip(self._STORE_PREFIX[reg], rva)

    def load_eax_mem(self, rva):
        self._rip(b"\x8B\x05", rva)

    def load_ecx_mem(self, rva):
        self._rip(b"\x8B\x0D", rva)

    def load_edx_mem(self, rva):
        self._rip(b"\x8B\x15", rva)

    def store_eax_mem(self, rva):
        self._rip(b"\x89\x05", rva)

    def store_ecx_mem(self, rva):
        self._rip(b"\x89\x0D", rva)

    def store_edx_mem(self, rva):
        self._rip(b"\x89\x15", rva)

    def load_eax_byte_mem(self, rva):
        self._rip(b"\x0F\xB6\x05", rva)

    def load_eax_word_mem(self, rva):
        self._rip(b"\x0F\xB7\x05", rva)

    def cmp_rax_mem(self, rva):
        """cmp rax, qword ptr [rip + rva]"""
        self._rip(b"\x48\x3B\x05", rva)

    def store_rsp_imm32(self, disp, value):
        """mov qword ptr [rsp + disp8], sign-extended imm32"""
        self.emit(b"\x48\xC7\x44\x24" + bytes([disp]) + struct.pack("<i", value))

    def mov_reg_imm64(self, reg, value):
        prefix = {
            "rax": b"\x48\xB8",
            "rcx": b"\x48\xB9",
            "rdx": b"\x48\xBA",
            "rbx": b"\x48\xBB",
            "r8": b"\x49\xB8",
            "r9": b"\x49\xB9",
        }[reg]
        self.emit(prefix)
        self.imm64(value)

    def cmp_eax_imm(self, value):
        self.emit(b"\x3D" + struct.pack("<I", value & 0xFFFFFFFF))

    def cmp_eax_ecx(self):
        self.emit(b"\x39\xC8")

    def cmp_rax_rcx(self):
        self.emit(b"\x48\x39\xC8")

    def add_eax_imm8(self, value):
        self.emit(b"\x83\xC0" + bytes([value & 0xFF]))

    def sub_rax_rcx(self):
        self.emit(b"\x48\x29\xC8")

    def sub_eax_ecx(self):
        self.emit(b"\x29\xC8")

    def test_rax(self):
        self.emit(b"\x48\x85\xC0")

    def test_eax(self):
        self.emit(b"\x85\xC0")

    def test_ecx(self):
        self.emit(b"\x85\xC9")

    def xor_eax(self):
        self.emit(b"\x31\xC0")

    def xor_ecx(self):
        self.emit(b"\x31\xC9")

    def xor_edx(self):
        self.emit(b"\x31\xD2")

    def xor_r8d(self):
        self.emit(b"\x45\x31\xC0")

    def xor_r9d(self):
        self.emit(b"\x45\x31\xC9")

    def mov_rcx_rax(self):
        self.emit(b"\x48\x89\xC1")

    def mov_rdx_rax(self):
        self.emit(b"\x48\x89\xC2")

    def mov_rbx_rax(self):
        self.emit(b"\x48\x89\xC3")

    def mov_rax_rbx(self):
        self.emit(b"\x48\x89\xD8")

    def mov_rdx_rbx(self):
        self.emit(b"\x48\x89\xDA")

    def mov_ecx_eax(self):
        self.emit(b"\x89\xC1")

    def mov_r8d_eax(self):
        self.emit(b"\x41\x89\xC0")

    def mov_r8d_edx(self):
        self.emit(b"\x41\x89\xD0")

    def mov_edx_eax(self):
        self.emit(b"\x89\xC2")

    def mov_eax_imm32(self, value):
        self.emit(b"\xB8" + struct.pack("<I", value & 0xFFFFFFFF))

    def mov_r8_rcx(self):
        self.emit(b"\x49\x89\xC8")

    def load_r8d_mem(self, rva):
        self._rip(b"\x44\x8B\x05", rva)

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


class Checks:
    """Collect conditional failure branches and emit one exit block each."""

    def __init__(self, a):
        self.a = a
        self.labels = []
        self.codes = set()

    def fail(self, code):
        lbl = "fail_%d" % code
        if code not in self.codes:
            self.codes.add(code)
            self.labels.append((code, lbl))
        return lbl

    def rax_nz(self, code):
        self.a.test_rax()
        self.a.jz(self.fail(code))

    def eax_nz(self, code):
        self.a.test_eax()
        self.a.jz(self.fail(code))

    def eax_z(self, code):
        self.a.test_eax()
        self.a.jnz(self.fail(code))

    def eax_eq(self, code, value):
        self.a.cmp_eax_imm(value)
        self.a.jnz(self.fail(code))

    def eax_ne(self, code, value):
        self.a.cmp_eax_imm(value)
        self.a.jz(self.fail(code))

    def eax_not_invalid(self, code):
        self.a.cmp_eax_imm(0xFFFFFFFF)
        self.a.jz(self.fail(code))

    def eax_ge(self, code, value):
        self.a.cmp_eax_imm(value)
        self.a.jb(self.fail(code))

    def eax_le(self, code, value):
        self.a.cmp_eax_imm(value)
        self.a.ja(self.fail(code))

    def eax_range(self, code_lo, code_hi, lo, hi):
        self.a.cmp_eax_imm(lo)
        self.a.jb(self.fail(code_lo))
        self.a.cmp_eax_imm(hi)
        self.a.ja(self.fail(code_hi))

    def finish(self):
        for code, lbl in self.labels:
            self.a.label(lbl)
            self.a.mov_ecx(code)
            self.a.call_iat("ExitProcess")
            self.a.emit(b"\xEB\xFE")


def write_lit(a, out_slot, msg_rva, length, written_slot):
    """WriteFile(out, literal in .rdata, length, &written)."""
    a.load_reg("rcx", out_slot)
    a.lea("rdx", msg_rva)
    a.mov_r8d(length)
    a.lea("r9", written_slot)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")


def emit_create(a, wide, name_rva, access, disposition, out_slot):
    """CreateFileA/W with share=0, security=NULL, flags=0x80."""
    a.lea("rcx", name_rva)
    a.mov_edx(access)
    a.xor_r8d()
    a.xor_r9d()
    a.store_rsp_imm32(0x20, disposition)
    a.store_rsp_imm32(0x28, 0x80)
    a.call_iat("CreateFileW" if wide else "CreateFileA")
    a.store_reg("rax", out_slot)


def emit_stdout_setup(a, checks, out_slot, fail_code):
    a.sub_rsp(0x58)
    a.mov_rcx_imm32(-11)
    a.call_iat("GetStdHandle")
    a.store_reg("rax", out_slot)
    checks.eax_not_invalid(fail_code)
    checks.eax_nz(fail_code + 1)


def code_seq(start):
    """Return a closure yielding sequential unique exit codes."""
    n = [start]

    def nxt():
        v = n[0]
        n[0] += 1
        return v

    return nxt


class Blob:
    """Append NUL-terminated ANSI / UTF-16LE literals to an .rdata blob."""

    def __init__(self, base_rva, size):
        self.base = base_rva
        self.data = bytearray(size)

    def ansi(self, s):
        if isinstance(s, str):
            s = s.encode("ascii")
        while len(self.data) % 4:
            self.data.append(0)
        off = len(self.data)
        self.data.extend(s)
        self.data.append(0)
        return self.base + off

    def wide(self, s):
        if isinstance(s, str):
            s = s.encode("utf-16le")
        while len(self.data) % 2:
            self.data.append(0)
        off = len(self.data)
        self.data.extend(s)
        self.data.extend(b"\x00\x00")
        return self.base + off


def emit_strlen_ansi(a, tag):
    """rbx = NUL-terminated bytes; leaves the length in rcx."""
    a.xor_ecx()
    a.label(tag + "_sloop")
    a.emit(b"\x80\x3C\x0B\x00")  # cmp byte ptr [rbx+rcx], 0
    a.jz(tag + "_sdone")
    a.emit(b"\x48\xFF\xC1")  # inc rcx
    a.jmp(tag + "_sloop")
    a.label(tag + "_sdone")


def emit_strlen_wide(a, tag):
    """rbx = NUL-terminated UTF-16LE; leaves the code-unit length in rcx."""
    a.xor_ecx()
    a.label(tag + "_wloop")
    a.emit(b"\x66\x83\x3C\x4B\x00")  # cmp word ptr [rbx+rcx*2], 0
    a.jz(tag + "_wdone")
    a.emit(b"\x48\xFF\xC1")  # inc rcx
    a.jmp(tag + "_wloop")
    a.label(tag + "_wdone")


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


# ---------------------------------------------------------------------
# console.exe (v0.4.1): console API subset
# ---------------------------------------------------------------------
def make_console():
    text_rva, rdata_rva, data_rva, idata_rva = 0x1000, 0x2000, 0x3000, 0x4000
    funcs = [
        "GetStdHandle",
        "WriteConsoleA",
        "WriteConsoleW",
        "WriteFile",
        "GetConsoleMode",
        "SetConsoleMode",
        "GetConsoleScreenBufferInfo",
        "SetConsoleTextAttribute",
        "GetStartupInfoA",
        "GetStartupInfoW",
        "GetCurrentProcessId",
        "GetCurrentThreadId",
        "GetLastError",
        "ExitProcess",
    ]
    idata, iat, _ = build_idata(idata_rva, funcs)

    rdata = bytearray(0x100)
    OK = rdata_rva + 0x00
    ok = b"console-ok\r\n"
    rdata[0x00 : len(ok)] = ok
    WF = rdata_rva + 0x20
    wf = b"w41-a\r\n"
    rdata[0x20 : 0x20 + len(wf)] = wf
    WIDE = rdata_rva + 0x40
    wide = "wide-ok\r\n".encode("utf-16le")
    rdata[0x40 : 0x40 + len(wide)] = wide
    GREEN = rdata_rva + 0x60
    green = b"attr-green\r\n"
    rdata[0x60 : 0x60 + len(green)] = green

    OUT, WRITTEN, MODE, CSBI, SI, PID, TID = (
        data_rva + 0x00,
        data_rva + 0x08,
        data_rva + 0x10,
        data_rva + 0x18,
        data_rva + 0x40,
        data_rva + 0xA8,
        data_rva + 0xAC,
    )

    a = Asm(text_rva, iat)
    c = Checks(a)
    emit_stdout_setup(a, c, OUT, 10)

    # WriteConsoleA returns TRUE and stores the character count.
    a.load_reg("rcx", OUT)
    a.lea("rdx", OK)
    a.mov_r8d(len(ok))
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteConsoleA")
    c.eax_eq(12, 1)
    a.load_eax_mem(WRITTEN)
    c.eax_eq(13, len(ok))

    # WriteFile also returns a BOOL (1), not the byte count, and stores 7.
    a.load_reg("rcx", OUT)
    a.lea("rdx", WF)
    a.mov_r8d(len(wf))
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    c.eax_eq(14, 1)
    a.load_eax_mem(WRITTEN)
    c.eax_eq(15, len(wf))

    # WriteConsoleW decodes UTF-16LE and reports the code-unit count.
    a.load_reg("rcx", OUT)
    a.lea("rdx", WIDE)
    a.mov_r8d(9)
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteConsoleW")
    c.eax_eq(16, 1)
    a.load_eax_mem(WRITTEN)
    c.eax_eq(17, 9)

    # Console modes: output default 3, accept 7, restore 3.
    a.load_reg("rcx", OUT)
    a.lea("rdx", MODE)
    a.call_iat("GetConsoleMode")
    c.eax_eq(18, 1)
    a.load_eax_mem(MODE)
    c.eax_eq(19, 3)
    a.load_reg("rcx", OUT)
    a.mov_edx(7)
    a.call_iat("SetConsoleMode")
    c.eax_eq(20, 1)
    a.load_reg("rcx", OUT)
    a.lea("rdx", MODE)
    a.call_iat("GetConsoleMode")
    c.eax_eq(21, 1)
    a.load_eax_mem(MODE)
    c.eax_eq(22, 7)
    a.load_reg("rcx", OUT)
    a.mov_edx(3)
    a.call_iat("SetConsoleMode")
    c.eax_eq(23, 1)

    # Bad handle: FALSE + ERROR_INVALID_HANDLE (6).
    a.mov_ecx(0x77)
    a.lea("rdx", MODE)
    a.call_iat("GetConsoleMode")
    c.eax_z(24)
    a.call_iat("GetLastError")
    c.eax_eq(25, 6)

    # Input mode default 7, accept 0x1F, restore 7.
    a.xor_ecx()
    a.lea("rdx", MODE)
    a.call_iat("GetConsoleMode")
    c.eax_eq(26, 1)
    a.load_eax_mem(MODE)
    c.eax_eq(27, 7)
    a.xor_ecx()
    a.mov_edx(0x1F)
    a.call_iat("SetConsoleMode")
    c.eax_eq(28, 1)
    a.xor_ecx()
    a.lea("rdx", MODE)
    a.call_iat("GetConsoleMode")
    c.eax_eq(29, 1)
    a.load_eax_mem(MODE)
    c.eax_eq(30, 0x1F)
    a.xor_ecx()
    a.mov_edx(7)
    a.call_iat("SetConsoleMode")
    c.eax_eq(31, 1)

    # CONSOLE_SCREEN_BUFFER_INFO: 80x25 window, cursor 0,0, attr 0x07.
    a.load_reg("rcx", OUT)
    a.lea("rdx", CSBI)
    a.call_iat("GetConsoleScreenBufferInfo")
    c.eax_eq(32, 1)
    a.load_eax_mem(CSBI + 0)
    c.eax_eq(33, 0x00190050)
    a.load_eax_mem(CSBI + 4)
    c.eax_eq(34, 0)
    a.load_eax_mem(CSBI + 8)
    c.eax_eq(35, 0x07)
    a.load_eax_mem(CSBI + 14)
    c.eax_eq(36, 0x0018004F)
    a.load_eax_mem(CSBI + 18)
    c.eax_eq(37, 0x00190050)

    # SetConsoleTextAttribute(0x0A) updates the attribute; print a green line.
    a.load_reg("rcx", OUT)
    a.mov_edx(0x0A)
    a.call_iat("SetConsoleTextAttribute")
    c.eax_eq(38, 1)
    a.load_reg("rcx", OUT)
    a.lea("rdx", CSBI)
    a.call_iat("GetConsoleScreenBufferInfo")
    c.eax_eq(39, 1)
    a.load_eax_mem(CSBI + 8)
    c.eax_eq(40, 0x0A)
    a.load_reg("rcx", OUT)
    a.lea("rdx", GREEN)
    a.mov_r8d(len(green))
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteConsoleA")
    c.eax_eq(41, 1)

    # Bad handle: FALSE + error 6.
    a.mov_ecx(0x77)
    a.mov_edx(0x0C)
    a.call_iat("SetConsoleTextAttribute")
    c.eax_z(42)
    a.call_iat("GetLastError")
    c.eax_eq(43, 6)

    # Restore 0x07 and confirm.
    a.load_reg("rcx", OUT)
    a.mov_edx(0x07)
    a.call_iat("SetConsoleTextAttribute")
    c.eax_eq(44, 1)
    a.load_reg("rcx", OUT)
    a.lea("rdx", CSBI)
    a.call_iat("GetConsoleScreenBufferInfo")
    c.eax_eq(45, 1)
    a.load_eax_mem(CSBI + 8)
    c.eax_eq(46, 0x07)

    # STARTUPINFO A/W: cb == 104 and the buffer is zeroed.
    a.lea("rcx", SI)
    a.call_iat("GetStartupInfoA")
    a.load_eax_mem(SI)
    c.eax_eq(47, 104)
    a.load_eax_mem(SI + 4)
    c.eax_z(48)
    a.emit(b"\xB8" + struct.pack("<I", 0xFFFFFFFF))  # mov eax, -1
    a.store_eax_mem(SI + 4)  # poison before the W call
    a.lea("rcx", SI)
    a.call_iat("GetStartupInfoW")
    a.load_eax_mem(SI)
    c.eax_eq(49, 104)
    a.load_eax_mem(SI + 4)
    c.eax_z(50)

    # Process/thread ids are nonzero.
    a.call_iat("GetCurrentProcessId")
    a.store_eax_mem(PID)
    c.eax_nz(51)
    a.call_iat("GetCurrentThreadId")
    a.store_eax_mem(TID)
    c.eax_nz(52)

    # Final marker through WriteConsoleA.
    a.load_reg("rcx", OUT)
    a.lea("rdx", OK)
    a.mov_r8d(len(ok))
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteConsoleA")
    c.eax_eq(53, 1)

    a.xor_ecx()
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    c.finish()
    code = a.finish()

    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".data", "va": data_rva, "data": bytes(0x100), "chars": 0xC0000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# stdin.exe (v0.4.1): redirected and live Terminal stdin via ReadFile
# and ReadConsoleA
# ---------------------------------------------------------------------
def make_stdin():
    text_rva, rdata_rva, data_rva, idata_rva = 0x1000, 0x2000, 0x3000, 0x4000
    funcs = ["GetStdHandle", "ReadFile", "ReadConsoleA", "WriteFile", "ExitProcess"]
    idata, iat, _ = build_idata(idata_rva, funcs)

    A_TXT = "stdin-a:"
    B_TXT = "\r\nstdin-b:"
    E_TXT = "\r\n"
    r = Blob(rdata_rva, 0x100)
    L_A = r.ansi(A_TXT)
    L_B = r.ansi(B_TXT)
    L_E = r.ansi(E_TXT)
    rdata = r.data

    OUT, NR1, NR2, W = data_rva + 0x00, data_rva + 0x10, data_rva + 0x18, data_rva + 0x20
    BUF1, BUF2 = data_rva + 0x40, data_rva + 0x80

    a = Asm(text_rva, iat)
    c = Checks(a)
    K = code_seq(10)
    setup = K()
    K()
    emit_stdout_setup(a, c, OUT, setup)

    # GetStdHandle(STD_INPUT_HANDLE = -12) maps to console handle 0.
    a.mov_rcx_imm32(-12)
    a.call_iat("GetStdHandle")
    c.eax_z(K())

    write_lit(a, OUT, L_A, len(A_TXT), W)
    c.eax_eq(K(), 1)
    a.xor_ecx()
    a.lea("rdx", BUF1)
    a.mov_r8d(64)
    a.lea("r9", NR1)
    a.mov_qword_rsp20_zero()
    a.call_iat("ReadFile")
    c.eax_eq(K(), 1)
    a.load_reg("rcx", OUT)
    a.lea("rdx", BUF1)
    a.load_reg("r8", NR1)
    a.lea("r9", W)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    c.eax_eq(K(), 1)

    write_lit(a, OUT, L_B, len(B_TXT), W)
    c.eax_eq(K(), 1)
    a.xor_ecx()
    a.lea("rdx", BUF2)
    a.mov_r8d(64)
    a.lea("r9", NR2)
    a.mov_qword_rsp20_zero()
    a.call_iat("ReadConsoleA")
    c.eax_eq(K(), 1)
    a.load_reg("rcx", OUT)
    a.lea("rdx", BUF2)
    a.load_reg("r8", NR2)
    a.lea("r9", W)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    c.eax_eq(K(), 1)
    write_lit(a, OUT, L_E, len(E_TXT), W)
    c.eax_eq(K(), 1)

    a.xor_ecx()
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    c.finish()
    code = a.finish()
    assert len(code) <= rdata_rva - text_rva, len(code)
    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".data", "va": data_rva, "data": bytes(0x200), "chars": 0xC0000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# envcwd.exe (v0.4.1): command line, environment, cwd, module filename
# ---------------------------------------------------------------------
def make_envcwd():
    text_rva, rdata_rva, data_rva, idata_rva = 0x1000, 0x8000, 0x9000, 0xA000
    funcs = [
        "GetStdHandle",
        "WriteFile",
        "WriteConsoleW",
        "GetCommandLineA",
        "GetCommandLineW",
        "GetEnvironmentVariableA",
        "GetEnvironmentVariableW",
        "SetEnvironmentVariableA",
        "SetEnvironmentVariableW",
        "GetCurrentDirectoryA",
        "GetCurrentDirectoryW",
        "SetCurrentDirectoryA",
        "SetCurrentDirectoryW",
        "GetModuleFileNameA",
        "GetLastError",
        "ExitProcess",
    ]
    idata, iat, _ = build_idata(idata_rva, funcs)

    r = Blob(rdata_rva, 0x400)
    L_CMDA = r.ansi("cmda:")
    L_CMDW = r.ansi("cmdw:")
    L_ENVA = r.ansi("envA:")
    L_ENVW = r.ansi("envW:")
    L_CWDA = r.ansi("cwdA:")
    L_MOD = r.ansi("mod:")
    L_CRLF = r.ansi("\r\n")
    L_NA_XDOS_A = r.ansi("XDOS_A")
    L_NA_LOW = r.ansi("xdos_a")
    L_NA_MISSING = r.ansi("XDOS_MISSING")
    L_NA_BAD = r.ansi("BAD=NAME")
    L_EMPTY = r.ansi("")
    L_VA_HELLO = r.ansi("hello-env")
    L_NW_XDOS_W = r.wide("XDOS_W")
    L_NW_MISSING = r.wide("XDOS_WMISSING")
    L_VW_WIDE = r.wide("wide-env")
    L_NA_PATH = r.ansi("PATH")
    L_NA_USER = r.ansi("USER")
    L_P_TMP = r.ansi("/tmp")
    L_P_HOME = r.ansi("/home/admin")
    L_P_ROOT = r.ansi("/")
    L_P_NOSUCH = r.ansi("/no/such/dir")
    L_P_MOTD = r.ansi("/etc/motd")
    L_P_DOCSW = r.wide("/home/admin/Documents")
    OK_TXT = "envcwd-ok\r\n"
    L_OK = r.ansi(OK_TXT)
    rdata = r.data

    OUT, WRITTEN, LEN1, LEN2 = (
        data_rva + 0x00,
        data_rva + 0x08,
        data_rva + 0x10,
        data_rva + 0x18,
    )
    CL_A, CL_W = data_rva + 0x20, data_rva + 0x28
    BUF, WBUF, SBUF = data_rva + 0x40, data_rva + 0x140, data_rva + 0x240

    a = Asm(text_rva, iat)
    c = Checks(a)
    K = code_seq(10)
    setup = K()
    K()
    emit_stdout_setup(a, c, OUT, setup)

    def lit_out(msg_rva, length):
        write_lit(a, OUT, msg_rva, length, WRITTEN)
        c.eax_eq(K(), 1)

    def buf_out(buf_rva, length):
        a.load_reg("rcx", OUT)
        a.lea("rdx", buf_rva)
        a.mov_r8d(length)
        a.lea("r9", WRITTEN)
        a.mov_qword_rsp20_zero()
        a.call_iat("WriteFile")
        c.eax_eq(K(), 1)

    def wide_slot_out(ptr_slot, len_slot):
        a.load_reg("rcx", OUT)
        a.load_reg("rdx", ptr_slot)
        a.load_reg("r8", len_slot)
        a.lea("r9", WRITTEN)
        a.mov_qword_rsp20_zero()
        a.call_iat("WriteConsoleW")
        c.eax_eq(K(), 1)

    def wide_buf_out(buf_rva, length):
        a.load_reg("rcx", OUT)
        a.lea("rdx", buf_rva)
        a.mov_r8d(length)
        a.lea("r9", WRITTEN)
        a.mov_qword_rsp20_zero()
        a.call_iat("WriteConsoleW")
        c.eax_eq(K(), 1)

    def last_error(expect):
        a.call_iat("GetLastError")
        c.eax_eq(K(), expect)

    def getenv_a(name, buf, size, expect_ret, expect_value=None, expect_err=None):
        a.lea("rcx", name)
        if buf:
            a.lea("rdx", buf)
        else:
            a.xor_edx()
        if size:
            a.mov_r8d(size)
        else:
            a.xor_r8d()
        a.call_iat("GetEnvironmentVariableA")
        if expect_ret == 0:
            c.eax_z(K())
        else:
            c.eax_eq(K(), expect_ret)
        if expect_err is not None:
            last_error(expect_err)
        if expect_value is not None:
            a.load_eax_mem(buf)
            c.eax_eq(K(), expect_value)

    def getenv_w(name, buf, size, expect_ret, expect_value=None, expect_err=None):
        a.lea("rcx", name)
        if buf:
            a.lea("rdx", buf)
        else:
            a.xor_edx()
        if size:
            a.mov_r8d(size)
        else:
            a.xor_r8d()
        a.call_iat("GetEnvironmentVariableW")
        if expect_ret == 0:
            c.eax_z(K())
        else:
            c.eax_eq(K(), expect_ret)
        if expect_err is not None:
            last_error(expect_err)
        if expect_value is not None:
            a.load_eax_mem(buf)
            c.eax_eq(K(), expect_value)

    # --- command line -------------------------------------------------
    a.call_iat("GetCommandLineA")
    a.store_reg("rax", CL_A)
    c.rax_nz(K())
    a.mov_rbx_rax()
    emit_strlen_ansi(a, "cma")
    a.store_reg("rcx", LEN1)
    lit_out(L_CMDA, 5)
    a.load_reg("rcx", OUT)
    a.load_reg("rdx", CL_A)
    a.load_reg("r8", LEN1)
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    c.eax_eq(K(), 1)
    lit_out(L_CRLF, 2)

    a.call_iat("GetCommandLineW")
    a.store_reg("rax", CL_W)
    c.rax_nz(K())
    a.mov_rbx_rax()
    emit_strlen_wide(a, "cmw")
    a.store_reg("rcx", LEN2)
    lit_out(L_CMDW, 5)
    wide_slot_out(CL_W, LEN2)
    lit_out(L_CRLF, 2)

    # --- environment A ------------------------------------------------
    a.lea("rcx", L_NA_XDOS_A)
    a.lea("rdx", L_VA_HELLO)
    a.call_iat("SetEnvironmentVariableA")
    c.eax_eq(K(), 1)
    # Case-insensitive lookup; 9 bytes "hello-env" + NUL fits.
    getenv_a(L_NA_LOW, BUF, 64, 9, expect_value=0x6C6C6568)  # "hell"
    lit_out(L_ENVA, 5)
    buf_out(BUF, 9)
    lit_out(L_CRLF, 2)
    # Size probe with NULL/0 returns required size including NUL.
    getenv_a(L_NA_XDOS_A, 0, 0, 10)
    # Too small: truncates to 3 chars + NUL, error 122, returns needed.
    getenv_a(L_NA_XDOS_A, SBUF, 4, 10, expect_value=0x006C6568, expect_err=122)
    # Missing variable: 0 + ERROR_ENVVAR_NOT_FOUND (203).
    getenv_a(L_NA_MISSING, BUF, 64, 0, expect_err=203)
    # NULL value deletes.
    a.lea("rcx", L_NA_XDOS_A)
    a.xor_edx()
    a.call_iat("SetEnvironmentVariableA")
    c.eax_eq(K(), 1)
    getenv_a(L_NA_XDOS_A, BUF, 64, 0, expect_err=203)
    # Invalid names (empty, containing '=') fail with 87.
    a.lea("rcx", L_NA_BAD)
    a.lea("rdx", L_VA_HELLO)
    a.call_iat("SetEnvironmentVariableA")
    c.eax_z(K())
    last_error(87)
    a.lea("rcx", L_EMPTY)
    a.lea("rdx", L_VA_HELLO)
    a.call_iat("SetEnvironmentVariableA")
    c.eax_z(K())
    last_error(87)

    # --- environment W ------------------------------------------------
    a.lea("rcx", L_NW_XDOS_W)
    a.lea("rdx", L_VW_WIDE)
    a.call_iat("SetEnvironmentVariableW")
    c.eax_eq(K(), 1)
    getenv_w(L_NW_XDOS_W, WBUF, 64, 8, expect_value=0x00690077)  # "wi"
    lit_out(L_ENVW, 5)
    wide_buf_out(WBUF, 8)
    lit_out(L_CRLF, 2)
    getenv_w(L_NW_XDOS_W, 0, 0, 9)
    getenv_w(L_NW_MISSING, WBUF, 64, 0, expect_err=203)

    # Inherited shell environment (PATH, USER=admin).
    a.lea("rcx", L_NA_PATH)
    a.lea("rdx", BUF)
    a.mov_r8d(256)
    a.call_iat("GetEnvironmentVariableA")
    c.eax_nz(K())
    getenv_a(L_NA_USER, BUF, 64, 5, expect_value=0x696D6461)  # "admi"

    # --- current directory ---------------------------------------------
    a.mov_ecx(128)
    a.lea("rdx", BUF)
    a.call_iat("GetCurrentDirectoryA")
    c.eax_eq(K(), 11)
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6D6F682F)  # "/hom"
    lit_out(L_CWDA, 5)
    buf_out(BUF, 11)
    lit_out(L_CRLF, 2)
    # Sizing query.
    a.xor_ecx()
    a.xor_edx()
    a.call_iat("GetCurrentDirectoryA")
    c.eax_eq(K(), 12)
    # Too small: truncated "/ho\0", error 122, still returns needed size.
    a.mov_ecx(4)
    a.lea("rdx", SBUF)
    a.call_iat("GetCurrentDirectoryA")
    c.eax_eq(K(), 12)
    last_error(122)
    a.load_eax_mem(SBUF)
    c.eax_eq(K(), 0x006F682F)

    a.mov_ecx(64)
    a.lea("rdx", WBUF)
    a.call_iat("GetCurrentDirectoryW")
    c.eax_eq(K(), 11)
    a.load_eax_mem(WBUF)
    c.eax_eq(K(), 0x0068002F)  # "/h" (UTF-16LE)
    a.xor_ecx()
    a.xor_edx()
    a.call_iat("GetCurrentDirectoryW")
    c.eax_eq(K(), 12)

    a.lea("rcx", L_P_TMP)
    a.call_iat("SetCurrentDirectoryA")
    c.eax_eq(K(), 1)
    a.mov_ecx(128)
    a.lea("rdx", BUF)
    a.call_iat("GetCurrentDirectoryA")
    c.eax_eq(K(), 4)
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x706D742F)  # "/tmp"

    a.lea("rcx", L_P_DOCSW)
    a.call_iat("SetCurrentDirectoryW")
    c.eax_eq(K(), 1)
    a.mov_ecx(128)
    a.lea("rdx", WBUF)
    a.call_iat("GetCurrentDirectoryW")
    c.eax_eq(K(), 21)
    a.load_eax_mem(WBUF)
    c.eax_eq(K(), 0x0068002F)  # "/h" (UTF-16LE)

    a.lea("rcx", L_P_ROOT)
    a.call_iat("SetCurrentDirectoryA")
    c.eax_eq(K(), 1)
    a.mov_ecx(128)
    a.lea("rdx", BUF)
    a.call_iat("GetCurrentDirectoryA")
    c.eax_eq(K(), 1)
    a.load_eax_word_mem(BUF)
    c.eax_eq(K(), 0x2F)  # "/"

    a.lea("rcx", L_P_NOSUCH)
    a.call_iat("SetCurrentDirectoryA")
    c.eax_z(K())
    last_error(3)  # ERROR_PATH_NOT_FOUND
    a.lea("rcx", L_P_MOTD)
    a.call_iat("SetCurrentDirectoryA")
    c.eax_z(K())
    last_error(267)  # ERROR_DIRECTORY
    a.lea("rcx", L_P_HOME)
    a.call_iat("SetCurrentDirectoryA")
    c.eax_eq(K(), 1)

    # --- module filename ---------------------------------------------
    a.xor_ecx()
    a.lea("rdx", BUF)
    a.mov_r8d(260)
    a.call_iat("GetModuleFileNameA")
    c.eax_eq(K(), 22)
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6D6F682F)
    lit_out(L_MOD, 4)
    buf_out(BUF, 22)
    lit_out(L_CRLF, 2)
    # Too small (6): returns 6, error 122, writes "/home\0".
    a.xor_ecx()
    a.lea("rdx", BUF)
    a.mov_r8d(6)
    a.call_iat("GetModuleFileNameA")
    c.eax_eq(K(), 6)
    last_error(122)
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6D6F682F)
    a.load_eax_byte_mem(BUF + 5)
    c.eax_z(K())
    # Zero buffer size fails with 122.
    a.xor_ecx()
    a.lea("rdx", BUF)
    a.xor_r8d()
    a.call_iat("GetModuleFileNameA")
    c.eax_z(K())
    last_error(122)

    lit_out(L_OK, len(OK_TXT))
    a.xor_ecx()
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    c.finish()
    code = a.finish()
    assert len(code) <= rdata_rva - text_rva, len(code)
    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".data", "va": data_rva, "data": bytes(0x300), "chars": 0xC0000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# fileapi.exe (v0.4.1): CreateFile/ReadFile/WriteFile/SetFilePointer/
# GetFileSize/CloseHandle/GetFileAttributes/DeleteFile/CreateDirectory
# ---------------------------------------------------------------------
def make_fileapi():
    text_rva, rdata_rva, data_rva, idata_rva = 0x1000, 0x8000, 0x9000, 0xA000
    funcs = [
        "GetStdHandle",
        "WriteFile",
        "CreateFileA",
        "CreateFileW",
        "ReadFile",
        "SetFilePointer",
        "GetFileSize",
        "CloseHandle",
        "GetFileAttributesA",
        "DeleteFileA",
        "CreateDirectoryA",
        "GetLastError",
        "ExitProcess",
    ]
    idata, iat, _ = build_idata(idata_rva, funcs)

    S_HELLO = "hello-v041"
    S_TRUNC = "trunc"
    S_OA = "openalways"
    S_WIDE = "wide-file"
    S_INNER = "inner"
    r = Blob(rdata_rva, 0x300)
    N_F41 = r.ansi("f41.txt")
    N_F41W = r.wide("f41w.txt")
    N_F41B = r.ansi("f41b.txt")
    N_MISSING = r.ansi("missing-file.txt")
    N_DIR = r.ansi("v41dir")
    N_DIRCHILD = r.ansi("v41dir/inner.txt")
    N_DIRBAD = r.ansi("no-parent/dir")
    N_DOT = r.ansi(".")
    D_HELLO = r.ansi(S_HELLO)
    D_X = r.ansi("X")
    D_TRUNC = r.ansi(S_TRUNC)
    D_OA = r.ansi(S_OA)
    D_WIDE = r.ansi(S_WIDE)
    D_INNER = r.ansi(S_INNER)
    L_FILE = r.ansi("file:")
    L_CRLF = r.ansi("\r\n")
    OK_TXT = "fileapi-ok\r\n"
    L_OK = r.ansi(OK_TXT)
    rdata = r.data

    OUT, WRITTEN, NR, HIGH = data_rva + 0x00, data_rva + 0x08, data_rva + 0x10, data_rva + 0x20
    H1, H2, H3, H4, H5, H6 = (
        data_rva + 0x28,
        data_rva + 0x30,
        data_rva + 0x38,
        data_rva + 0x40,
        data_rva + 0x48,
        data_rva + 0x50,
    )
    BUF = data_rva + 0x80

    a = Asm(text_rva, iat)
    c = Checks(a)
    K = code_seq(10)
    setup = K()
    K()
    emit_stdout_setup(a, c, OUT, setup)

    def wf(handle_slot, data_rva_ptr, length, count_written=True):
        a.load_reg("rcx", handle_slot)
        a.lea("rdx", data_rva_ptr)
        a.mov_r8d(length)
        a.lea("r9", WRITTEN)
        a.mov_qword_rsp20_zero()
        a.call_iat("WriteFile")
        c.eax_eq(K(), 1)
        if count_written:
            a.load_eax_mem(WRITTEN)
            c.eax_eq(K(), length)

    def gfs(handle_slot, high_rva, expect):
        a.load_reg("rcx", handle_slot)
        if high_rva:
            a.lea("rdx", high_rva)
        else:
            a.xor_edx()
        a.call_iat("GetFileSize")
        c.eax_eq(K(), expect)

    def seek(handle_slot, low, high_rva, method, expect):
        a.load_reg("rcx", handle_slot)
        a.mov_edx(low)
        if high_rva:
            a.lea("r8", high_rva)
        else:
            a.xor_r8d()
        a.mov_r9d(method)
        a.call_iat("SetFilePointer")
        c.eax_eq(K(), expect)

    def readf(handle_slot, buf_rva, length, expect_n):
        a.load_reg("rcx", handle_slot)
        a.lea("rdx", buf_rva)
        a.mov_r8d(length)
        a.lea("r9", NR)
        a.mov_qword_rsp20_zero()
        a.call_iat("ReadFile")
        c.eax_eq(K(), 1)
        a.load_eax_mem(NR)
        c.eax_eq(K(), expect_n)

    def closef(handle_slot):
        a.load_reg("rcx", handle_slot)
        a.call_iat("CloseHandle")
        c.eax_eq(K(), 1)

    def last_error(expect):
        a.call_iat("GetLastError")
        c.eax_eq(K(), expect)

    def attrs(name_rva, expect):
        a.lea("rcx", name_rva)
        a.call_iat("GetFileAttributesA")
        c.eax_eq(K(), expect)

    def create_new(wide, name_rva, access, disposition, out_slot):
        emit_create(a, wide, name_rva, access, disposition, out_slot)
        c.eax_not_invalid(K())

    # --- create, write, size, seek, overwrite -------------------------
    create_new(False, N_F41, 0xC0000000, 1, H1)  # CREATE_NEW
    wf(H1, D_HELLO, len(S_HELLO))
    gfs(H1, HIGH, len(S_HELLO))
    a.load_eax_mem(HIGH)
    c.eax_z(K())
    gfs(H1, 0, len(S_HELLO))

    seek(H1, 0, 0, 0, 0)  # FILE_BEGIN
    readf(H1, BUF, 5, 5)
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6C6C6568)  # "hell"
    seek(H1, 6, 0, 0, 6)
    readf(H1, BUF, 4, 4)
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x31343076)  # "v041"
    seek(H1, 0xFFFFFFFC, 0, 1, 6)  # -4 from FILE_CURRENT (10 -> 6)
    readf(H1, BUF, 2, 2)
    a.load_eax_word_mem(BUF)
    c.eax_eq(K(), 0x3076)  # "v0"
    seek(H1, 0, 0, 2, len(S_HELLO))  # FILE_END
    seek(H1, 1, 0, 0, 1)
    wf(H1, D_X, 1)
    gfs(H1, 0, len(S_HELLO))
    seek(H1, 0, 0, 0, 0)
    readf(H1, BUF, len(S_HELLO), len(S_HELLO))
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6C6C5868)  # "hXll"
    write_lit(a, OUT, L_FILE, 5, WRITTEN)
    c.eax_eq(K(), 1)
    a.load_reg("rcx", OUT)
    a.lea("rdx", BUF)
    a.mov_r8d(len(S_HELLO))
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    c.eax_eq(K(), 1)
    write_lit(a, OUT, L_CRLF, 2, WRITTEN)
    c.eax_eq(K(), 1)
    closef(H1)

    # --- reopen read-only, read back, reject WriteFile ----------------
    create_new(False, N_F41, 0x80000000, 3, H2)  # OPEN_EXISTING
    gfs(H2, 0, len(S_HELLO))
    readf(H2, BUF, len(S_HELLO), len(S_HELLO))
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6C6C5868)
    a.load_reg("rcx", H2)
    a.lea("rdx", D_X)
    a.mov_r8d(1)
    a.lea("r9", WRITTEN)
    a.mov_qword_rsp20_zero()
    a.call_iat("WriteFile")
    c.eax_z(K())
    last_error(5)  # ERROR_ACCESS_DENIED
    closef(H2)

    # --- invalid handles and create/open errors -----------------------
    a.mov_ecx(0xDEAD)
    a.call_iat("CloseHandle")
    c.eax_z(K())
    last_error(6)
    a.mov_ecx(1)
    a.call_iat("CloseHandle")
    c.eax_eq(K(), 1)  # console handles close as a no-op success

    emit_create(a, False, N_F41, 0xC0000000, 1, H3)  # CREATE_NEW exists
    c.eax_eq(K(), 0xFFFFFFFF)
    last_error(80)  # ERROR_FILE_EXISTS
    emit_create(a, False, N_MISSING, 0x80000000, 3, H3)  # OPEN_EXISTING
    c.eax_eq(K(), 0xFFFFFFFF)
    last_error(2)  # ERROR_FILE_NOT_FOUND
    emit_create(a, False, N_MISSING, 0xC0000000, 5, H3)  # TRUNCATE_EXISTING
    c.eax_eq(K(), 0xFFFFFFFF)
    last_error(2)

    # --- TRUNCATE_EXISTING then rewrite -------------------------------
    create_new(False, N_F41, 0xC0000000, 5, H3)
    gfs(H3, 0, 0)
    wf(H3, D_TRUNC, len(S_TRUNC))
    gfs(H3, 0, len(S_TRUNC))
    closef(H3)
    create_new(False, N_F41, 0x80000000, 3, H4)
    readf(H4, BUF, len(S_TRUNC), len(S_TRUNC))
    a.load_eax_mem(BUF)
    c.eax_eq(K(), 0x6E757274)  # "trun"
    closef(H4)

    # --- OPEN_ALWAYS on existing and new -----------------------------
    create_new(False, N_F41, 0x80000000, 4, H5)
    gfs(H5, 0, len(S_TRUNC))
    closef(H5)
    create_new(False, N_F41B, 0xC0000000, 4, H5)
    gfs(H5, 0, 0)
    wf(H5, D_OA, len(S_OA))
    gfs(H5, 0, len(S_OA))
    closef(H5)

    # --- CreateFileW CREATE_ALWAYS -----------------------------------
    create_new(True, N_F41W, 0xC0000000, 2, H6)
    wf(H6, D_WIDE, len(S_WIDE))
    gfs(H6, 0, len(S_WIDE))
    closef(H6)

    # --- attributes ---------------------------------------------------
    attrs(N_F41, 0x20)  # FILE_ATTRIBUTE_ARCHIVE
    attrs(N_DOT, 0x10)  # FILE_ATTRIBUTE_DIRECTORY
    attrs(N_MISSING, 0xFFFFFFFF)
    last_error(2)

    # --- delete -------------------------------------------------------
    a.lea("rcx", N_F41B)
    a.call_iat("DeleteFileA")
    c.eax_eq(K(), 1)
    a.lea("rcx", N_F41B)
    a.call_iat("DeleteFileA")
    c.eax_z(K())
    last_error(2)
    attrs(N_F41B, 0xFFFFFFFF)

    # --- directories --------------------------------------------------
    a.lea("rcx", N_DIR)
    a.xor_edx()
    a.call_iat("CreateDirectoryA")
    c.eax_eq(K(), 1)
    a.lea("rcx", N_DIR)
    a.xor_edx()
    a.call_iat("CreateDirectoryA")
    c.eax_z(K())
    last_error(183)  # ERROR_ALREADY_EXISTS
    attrs(N_DIR, 0x10)
    a.lea("rcx", N_DIRBAD)
    a.xor_edx()
    a.call_iat("CreateDirectoryA")
    c.eax_z(K())
    last_error(3)
    a.lea("rcx", N_DIR)
    a.call_iat("DeleteFileA")
    c.eax_z(K())
    last_error(5)
    create_new(False, N_DIRCHILD, 0x40000000, 1, H1)
    wf(H1, D_INNER, len(S_INNER))
    closef(H1)

    # --- invalid-handle file APIs ------------------------------------
    a.mov_ecx(0xDEAD)
    a.lea("rdx", BUF)
    a.mov_r8d(4)
    a.lea("r9", NR)
    a.mov_qword_rsp20_zero()
    a.call_iat("ReadFile")
    c.eax_z(K())
    last_error(6)
    a.mov_ecx(0xDEAD)
    a.xor_edx()
    a.call_iat("GetFileSize")
    c.eax_eq(K(), 0xFFFFFFFF)
    a.mov_ecx(0xDEAD)
    a.xor_edx()
    a.xor_r8d()
    a.xor_r9d()
    a.call_iat("SetFilePointer")
    c.eax_eq(K(), 0xFFFFFFFF)

    write_lit(a, OUT, L_OK, len(OK_TXT), WRITTEN)
    c.eax_eq(K(), 1)
    a.xor_ecx()
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    c.finish()
    code = a.finish()
    assert len(code) <= rdata_rva - text_rva, len(code)
    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".data", "va": data_rva, "data": bytes(0x200), "chars": 0xC0000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# find.exe (v0.4.1): FindFirstFileA / FindNextFileA / FindClose
# ---------------------------------------------------------------------
def make_find():
    text_rva, rdata_rva, data_rva, idata_rva = 0x1000, 0x8000, 0x9000, 0xA000
    funcs = [
        "GetStdHandle",
        "WriteFile",
        "FindFirstFileA",
        "FindNextFileA",
        "FindClose",
        "GetLastError",
        "ExitProcess",
    ]
    idata, iat, _ = build_idata(idata_rva, funcs)

    r = Blob(rdata_rva, 0x200)
    L_PAT_TXT = r.ansi("*.txt")
    L_PAT_Q = r.ansi("readme.tx?")
    L_PAT_DOCS = r.ansi("Documents/*.txt")
    L_PAT_DIR = r.ansi("Documents")
    L_PAT_NONE = r.ansi("no-such-*.xyz")
    L_PAT_NODIR = r.ansi("no-such-dir/*.txt")
    L_CRLF = r.ansi("\r\n")
    OK_TXT = "find-ok\r\n"
    L_OK = r.ansi(OK_TXT)
    rdata = r.data

    OUT, WRITTEN, HANDLE, COUNT, NAMELEN = (
        data_rva + 0x00,
        data_rva + 0x08,
        data_rva + 0x10,
        data_rva + 0x18,
        data_rva + 0x20,
    )
    DATA = data_rva + 0x80  # 320-byte WIN32_FIND_DATAA

    a = Asm(text_rva, iat)
    c = Checks(a)
    K = code_seq(10)
    setup = K()
    K()
    emit_stdout_setup(a, c, OUT, setup)
    tags = [0]

    def print_name():
        tags[0] += 1
        a.lea("rax", DATA + 44)
        a.mov_rbx_rax()
        emit_strlen_ansi(a, "find%d" % tags[0])
        a.store_reg("rcx", NAMELEN)
        a.load_reg("rcx", OUT)
        a.lea("rdx", DATA + 44)
        a.load_reg("r8", NAMELEN)
        a.lea("r9", WRITTEN)
        a.mov_qword_rsp20_zero()
        a.call_iat("WriteFile")
        c.eax_eq(K(), 1)
        write_lit(a, OUT, L_CRLF, 2, WRITTEN)
        c.eax_eq(K(), 1)

    def last_error(expect):
        a.call_iat("GetLastError")
        c.eax_eq(K(), expect)

    # --- *.txt enumeration -------------------------------------------
    a.lea("rcx", L_PAT_TXT)
    a.lea("rdx", DATA)
    a.call_iat("FindFirstFileA")
    a.store_reg("rax", HANDLE)
    c.eax_not_invalid(K())
    a.load_eax_mem(DATA)
    c.eax_eq(K(), 0x20)  # FILE_ATTRIBUTE_ARCHIVE
    print_name()
    a.mov_eax_imm32(1)
    a.store_eax_mem(COUNT)
    a.label("txt_loop")
    a.load_reg("rcx", HANDLE)
    a.lea("rdx", DATA)
    a.call_iat("FindNextFileA")
    a.test_eax()
    a.jz("txt_done")
    print_name()
    a.load_eax_mem(COUNT)
    a.add_eax_imm8(1)
    a.store_eax_mem(COUNT)
    a.jmp("txt_loop")
    a.label("txt_done")
    last_error(18)  # ERROR_NO_MORE_FILES
    a.load_eax_mem(COUNT)
    c.eax_ge(K(), 2)
    a.load_reg("rcx", HANDLE)
    a.call_iat("FindClose")
    c.eax_eq(K(), 1)

    # --- single '?' wildcard match -----------------------------------
    a.lea("rcx", L_PAT_Q)
    a.lea("rdx", DATA)
    a.call_iat("FindFirstFileA")
    a.store_reg("rax", HANDLE)
    c.eax_not_invalid(K())
    a.load_eax_mem(DATA + 44)
    c.eax_eq(K(), 0x64616572)  # "read"
    print_name()
    a.load_reg("rcx", HANDLE)
    a.lea("rdx", DATA)
    a.call_iat("FindNextFileA")
    c.eax_z(K())
    last_error(18)
    a.load_reg("rcx", HANDLE)
    a.call_iat("FindClose")
    c.eax_eq(K(), 1)

    # --- subdirectory pattern ----------------------------------------
    a.lea("rcx", L_PAT_DOCS)
    a.lea("rdx", DATA)
    a.call_iat("FindFirstFileA")
    a.store_reg("rax", HANDLE)
    c.eax_not_invalid(K())
    a.load_eax_mem(DATA + 44)
    c.eax_eq(K(), 0x636C6577)  # "welc"
    print_name()
    a.load_reg("rcx", HANDLE)
    a.lea("rdx", DATA)
    a.call_iat("FindNextFileA")
    c.eax_z(K())
    last_error(18)
    a.load_reg("rcx", HANDLE)
    a.call_iat("FindClose")
    c.eax_eq(K(), 1)

    # --- directory entry attributes ----------------------------------
    a.lea("rcx", L_PAT_DIR)
    a.lea("rdx", DATA)
    a.call_iat("FindFirstFileA")
    a.store_reg("rax", HANDLE)
    c.eax_not_invalid(K())
    a.load_eax_mem(DATA)
    c.eax_eq(K(), 0x10)  # FILE_ATTRIBUTE_DIRECTORY
    print_name()
    a.load_reg("rcx", HANDLE)
    a.call_iat("FindClose")
    c.eax_eq(K(), 1)

    # --- no matches / errors -----------------------------------------
    a.lea("rcx", L_PAT_NONE)
    a.lea("rdx", DATA)
    a.call_iat("FindFirstFileA")
    c.eax_eq(K(), 0xFFFFFFFF)
    last_error(2)
    a.lea("rcx", L_PAT_NODIR)
    a.lea("rdx", DATA)
    a.call_iat("FindFirstFileA")
    c.eax_eq(K(), 0xFFFFFFFF)
    last_error(3)
    a.mov_ecx(0xDEAD)
    a.lea("rdx", DATA)
    a.call_iat("FindNextFileA")
    c.eax_z(K())
    last_error(6)
    a.mov_ecx(0xDEAD)
    a.call_iat("FindClose")
    c.eax_z(K())
    last_error(6)

    write_lit(a, OUT, L_OK, len(OK_TXT), WRITTEN)
    c.eax_eq(K(), 1)
    a.xor_ecx()
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    c.finish()
    code = a.finish()
    assert len(code) <= rdata_rva - text_rva, len(code)
    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".data", "va": data_rva, "data": bytes(0x300), "chars": 0xC0000040},
        {"name": b".idata", "va": idata_rva, "data": idata, "chars": 0xC0000040},
    ]
    return build_pe(DEFAULT_BASE, text_rva, sections, import_dir=(idata_rva, 40))


# ---------------------------------------------------------------------
# clock.exe (v0.4.1): tick counts, QPC, Sleep, system/local time,
# last-error state
# ---------------------------------------------------------------------
def make_clock():
    text_rva, rdata_rva, data_rva, idata_rva = 0x1000, 0x2000, 0x3000, 0x4000
    funcs = [
        "GetStdHandle",
        "WriteFile",
        "ExitProcess",
        "GetTickCount",
        "GetTickCount64",
        "Sleep",
        "QueryPerformanceCounter",
        "GetSystemTime",
        "GetLocalTime",
        "GetLastError",
        "SetLastError",
    ]
    idata, iat, _ = build_idata(idata_rva, funcs)

    OK_TXT = "clock-ok\r\n"
    r = Blob(rdata_rva, 0x40)
    L_OK = r.ansi(OK_TXT)
    rdata = r.data

    OUT, WRITTEN, T0, T1, T64_0, T64_1, QPC1, QPC2, TMP = (
        data_rva + 0x00,
        data_rva + 0x08,
        data_rva + 0x10,
        data_rva + 0x18,
        data_rva + 0x20,
        data_rva + 0x28,
        data_rva + 0x30,
        data_rva + 0x38,
        data_rva + 0x40,
    )
    ST, LT = data_rva + 0x48, data_rva + 0x58

    a = Asm(text_rva, iat)
    c = Checks(a)
    K = code_seq(10)
    setup = K()
    K()
    emit_stdout_setup(a, c, OUT, setup)

    # GetTickCount advances across Sleep(60).
    a.call_iat("GetTickCount")
    a.store_eax_mem(T0)
    a.mov_ecx(60)
    a.call_iat("Sleep")
    c.eax_z(K())
    a.call_iat("GetTickCount")
    a.store_eax_mem(T1)
    a.load_eax_mem(T1)
    a.load_ecx_mem(T0)
    a.sub_eax_ecx()
    c.eax_ge(K(), 40)
    c.eax_le(K(), 5000)

    a.xor_ecx()
    a.call_iat("Sleep")
    c.eax_z(K())

    # GetTickCount64 advances across Sleep(30).
    a.call_iat("GetTickCount64")
    a.store_reg("rax", T64_0)
    a.mov_ecx(30)
    a.call_iat("Sleep")
    c.eax_z(K())
    a.call_iat("GetTickCount64")
    a.store_reg("rax", T64_1)
    a.load_reg("rax", T64_1)
    a.load_reg("rcx", T64_0)
    a.sub_rax_rcx()
    a.store_reg("rax", TMP)
    a.load_eax_mem(TMP)
    c.eax_ge(K(), 20)

    # QueryPerformanceCounter: nonzero monotonically increasing TSC.
    a.lea("rcx", QPC1)
    a.call_iat("QueryPerformanceCounter")
    c.eax_eq(K(), 1)
    a.mov_ecx(5)
    a.call_iat("Sleep")
    c.eax_z(K())
    a.lea("rcx", QPC2)
    a.call_iat("QueryPerformanceCounter")
    c.eax_eq(K(), 1)
    a.load_reg("rax", QPC2)
    a.load_reg("rcx", QPC1)
    a.sub_rax_rcx()
    c.rax_nz(K())
    # NULL output pointer fails with 87.
    a.xor_ecx()
    a.call_iat("QueryPerformanceCounter")
    c.eax_z(K())
    a.call_iat("GetLastError")
    c.eax_eq(K(), 87)

    # --- GetSystemTime -----------------------------------------------
    a.mov_eax_imm32(0xFFFF)
    a.store_eax_mem(ST + 14)  # poison wMilliseconds
    a.lea("rcx", ST)
    a.call_iat("GetSystemTime")
    a.load_eax_word_mem(ST)
    c.eax_ge(K(), 2024)
    c.eax_le(K(), 2200)
    a.load_eax_word_mem(ST + 2)
    c.eax_range(K(), K(), 1, 12)
    a.load_eax_word_mem(ST + 4)
    c.eax_le(K(), 6)
    a.load_eax_word_mem(ST + 6)
    c.eax_range(K(), K(), 1, 31)
    a.load_eax_word_mem(ST + 8)
    c.eax_le(K(), 23)
    a.load_eax_word_mem(ST + 10)
    c.eax_le(K(), 59)
    a.load_eax_word_mem(ST + 12)
    c.eax_le(K(), 59)
    a.load_eax_word_mem(ST + 14)
    c.eax_z(K())

    # --- GetLocalTime ------------------------------------------------
    a.mov_eax_imm32(0xFFFF)
    a.store_eax_mem(LT + 14)
    a.lea("rcx", LT)
    a.call_iat("GetLocalTime")
    a.load_eax_word_mem(LT)
    c.eax_ge(K(), 2024)
    c.eax_le(K(), 2200)
    a.load_eax_word_mem(LT + 2)
    c.eax_range(K(), K(), 1, 12)
    a.load_eax_word_mem(LT + 8)
    c.eax_le(K(), 23)
    a.load_eax_word_mem(LT + 14)
    c.eax_z(K())
    a.load_eax_word_mem(ST)
    a.store_eax_mem(TMP)
    a.load_eax_word_mem(LT)  # year
    a.load_ecx_mem(TMP)
    a.sub_eax_ecx()
    c.eax_z(K())

    # Last-error state is per-process and round-trips.
    a.mov_ecx(0x1234)
    a.call_iat("SetLastError")
    a.call_iat("GetLastError")
    c.eax_eq(K(), 0x1234)
    a.xor_ecx()
    a.call_iat("SetLastError")
    a.call_iat("GetLastError")
    c.eax_z(K())

    write_lit(a, OUT, L_OK, len(OK_TXT), WRITTEN)
    c.eax_eq(K(), 1)
    a.xor_ecx()
    a.call_iat("ExitProcess")
    a.emit(b"\xEB\xFE")
    c.finish()
    code = a.finish()
    assert len(code) <= rdata_rva - text_rva, len(code)
    sections = [
        {"name": b".text", "va": text_rva, "data": code, "chars": 0x60000020},
        {"name": b".rdata", "va": rdata_rva, "data": bytes(rdata), "chars": 0x40000040},
        {"name": b".data", "va": data_rva, "data": bytes(0x100), "chars": 0xC0000040},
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
        "console.exe": make_console(),
        "stdin.exe": make_stdin(),
        "envcwd.exe": make_envcwd(),
        "fileapi.exe": make_fileapi(),
        "find.exe": make_find(),
        "clock.exe": make_clock(),
    }
    for name, blob in outputs.items():
        path = os.path.join(out_dir, name)
        with open(path, "wb") as f:
            f.write(blob)
        print(f"wrote {path} ({len(blob)} bytes)")


if __name__ == "__main__":
    main()
