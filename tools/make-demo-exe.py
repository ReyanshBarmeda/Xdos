#!/usr/bin/env python3
"""Build assets/exe/hello.exe, a tiny PE32+ x86_64 console executable
for Xdos's minimal PE loader.

It imports only three KERNEL32.DLL functions (GetStdHandle, WriteFile,
ExitProcess). No CRT, no relocations, linked at the normal x64 base
0x140000000. Run from the repository root:

    python tools/make-demo-exe.py
"""

import os
import struct

IMAGE_BASE = 0x140000000
SECTION_ALIGN = 0x1000
FILE_ALIGN = 0x200
SIZE_OF_IMAGE = 0x4000
SIZE_OF_HEADERS = 0x400

TEXT_RVA, TEXT_RAW = 0x1000, 0x400
RDATA_RVA, RDATA_RAW = 0x2000, 0x600
IDATA_RVA, IDATA_RAW = 0x3000, 0x800

IMPORT_RVA = IDATA_RVA + 0x000
ILT_RVA = IDATA_RVA + 0x040
DLLNAME_RVA = IDATA_RVA + 0x060
IAT_RVA = IDATA_RVA + 0x080
HINT_GETSTD = IDATA_RVA + 0x0A0
HINT_WRITEFILE = IDATA_RVA + 0x0B0
HINT_EXITPROCESS = IDATA_RVA + 0x0C0

MESSAGE = b"Hello from a PE32+ Windows executable running on Xdos!\r\n"


def build_code() -> bytes:
    """Build the .text bytes with RIP-relative fixups for the IAT and
    .rdata addresses."""
    code = bytearray()
    fixups = []  # (offset_of_disp32, next_rip_rva, target_rva)

    def emit(data: bytes) -> None:
        code.extend(data)

    def emit_disp32(target_rva: int) -> None:
        # The displacement field starts at len(code); RIP after the
        # instruction is TEXT_RVA + len(code) + 4.
        next_rip_rva = TEXT_RVA + len(code) + 4
        fixups.append((len(code), next_rip_rva, target_rva))
        emit(b"\x00\x00\x00\x00")

    # sub rsp, 0x28            ; shadow space (32) + 8 for 5th arg
    emit(bytes.fromhex("48 83 EC 28"))
    # mov rcx, -11             ; STD_OUTPUT_HANDLE (HANDLE is 64-bit)
    emit(bytes.fromhex("48 C7 C1 F5 FF FF FF"))
    # call qword ptr [rip+IAT.GetStdHandle]
    emit(bytes.fromhex("FF 15"))
    emit_disp32(IAT_RVA + 0)
    # mov rcx, rax             ; hFile
    emit(bytes.fromhex("48 89 C1"))
    # lea rdx, [rip+message]   ; lpBuffer
    emit(bytes.fromhex("48 8D 15"))
    emit_disp32(RDATA_RVA)
    # mov r8d, len(message)    ; nNumberOfBytesToWrite
    emit(b"\x41\xB8" + struct.pack("<I", len(MESSAGE)))
    # lea r9, [rip+written]    ; lpNumberOfBytesWritten (RDATA+0x40)
    emit(bytes.fromhex("4C 8D 0D"))
    emit_disp32(RDATA_RVA + 0x40)
    # mov qword ptr [rsp+0x20], 0 ; lpOverlapped = NULL
    emit(bytes.fromhex("48 C7 44 24 20 00 00 00 00"))
    # call qword ptr [rip+IAT.WriteFile]
    emit(bytes.fromhex("FF 15"))
    emit_disp32(IAT_RVA + 8)
    # xor ecx, ecx             ; uExitCode = 0
    emit(bytes.fromhex("31 C9"))
    # call qword ptr [rip+IAT.ExitProcess]
    emit(bytes.fromhex("FF 15"))
    emit_disp32(IAT_RVA + 16)
    # jmp $
    emit(bytes.fromhex("EB FE"))

    for off, next_rip, target in fixups:
        disp = target - next_rip
        struct.pack_into("<i", code, off, disp)
    return bytes(code)


def build_pe() -> bytes:
    data = bytearray(0xA00)

    # --- DOS header ---
    struct.pack_into("<H", data, 0x00, 0x5A4D)  # MZ
    struct.pack_into("<I", data, 0x3C, 0x40)    # e_lfanew

    # --- PE signature + COFF header at 0x40 ---
    pe = 0x40
    data[pe : pe + 4] = b"PE\x00\x00"
    coff = pe + 4
    struct.pack_into("<HHIIIHH", data, coff,
                     0x8664,   # Machine: AMD64
                     3,        # NumberOfSections
                     0,        # TimeDateStamp
                     0,        # PointerToSymbolTable
                     0,        # NumberOfSymbols
                     0xF0,     # SizeOfOptionalHeader (PE32+ standard)
                     0x0022)   # EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE

    # --- Optional header (PE32+) at 0x58, size 0xF0 ---
    opt = coff + 20
    struct.pack_into("<HBB", data, opt + 0x00, 0x020B, 1, 0)
    struct.pack_into("<I", data, opt + 0x04, 0x200)          # SizeOfCode
    struct.pack_into("<I", data, opt + 0x08, 0x400)          # SizeOfInitializedData
    struct.pack_into("<I", data, opt + 0x10, TEXT_RVA)       # AddressOfEntryPoint
    struct.pack_into("<I", data, opt + 0x14, TEXT_RVA)       # BaseOfCode
    struct.pack_into("<Q", data, opt + 0x18, IMAGE_BASE)     # ImageBase
    struct.pack_into("<I", data, opt + 0x20, SECTION_ALIGN)  # SectionAlignment
    struct.pack_into("<I", data, opt + 0x24, FILE_ALIGN)     # FileAlignment
    struct.pack_into("<HHHHHH", data, opt + 0x28, 6, 0, 0, 0, 6, 0)
    struct.pack_into("<I", data, opt + 0x38, SIZE_OF_IMAGE)  # SizeOfImage
    struct.pack_into("<I", data, opt + 0x3C, SIZE_OF_HEADERS)  # SizeOfHeaders
    struct.pack_into("<H", data, opt + 0x44, 3)              # Subsystem: CUI
    struct.pack_into("<H", data, opt + 0x46, 0x0100)         # NX_COMPAT
    struct.pack_into("<QQQQ", data, opt + 0x48,
                     0x100000, 0x1000, 0x100000, 0x1000)
    struct.pack_into("<I", data, opt + 0x6C, 16)             # NumberOfRvaAndSizes
    # DataDirectory[1] = Import table
    struct.pack_into("<II", data, opt + 0x70 + 8, IMPORT_RVA, 0x28)

    # --- Section headers at 0x148 ---
    sections = [
        (b".text\x00\x00\x00", len(build_code()), TEXT_RVA, 0x200, TEXT_RAW,
         0x60000020),
        (b".rdata\x00\x00", 0x44, RDATA_RVA, 0x200, RDATA_RAW, 0x40000040),
        (b".idata\x00\x00", 0xD0, IDATA_RVA, 0x200, IDATA_RAW, 0xC0000040),
    ]
    sec = opt + 0xF0
    for name, vsize, va, raw_size, raw_off, chars in sections:
        struct.pack_into("<8sIIIIIIHHI", data, sec,
                         name, vsize, va, raw_size, raw_off, 0, 0, 0, 0, chars)
        sec += 40

    # --- .text ---
    code = build_code()
    data[TEXT_RAW : TEXT_RAW + len(code)] = code

    # --- .rdata: message + DWORD written at +0x40 ---
    data[RDATA_RAW : RDATA_RAW + len(MESSAGE)] = MESSAGE

    # --- .idata ---
    # Import descriptor: OriginalFirstThunk, TimeDateStamp, ForwarderChain,
    # Name RVA, FirstThunk (IAT RVA). Second descriptor stays zero.
    struct.pack_into("<IIIII", data, IDATA_RAW + 0x00,
                     ILT_RVA, 0, 0, DLLNAME_RVA, IAT_RVA)
    # ILT: three hint/name RVAs + null terminator.
    struct.pack_into("<QQQQ", data, IDATA_RAW + 0x40,
                     HINT_GETSTD, HINT_WRITEFILE, HINT_EXITPROCESS, 0)
    # IAT starts zeroed; the loader patches the entries.
    # DLL name.
    dll = b"KERNEL32.DLL\x00"
    data[IDATA_RAW + 0x60 : IDATA_RAW + 0x60 + len(dll)] = dll

    def hint_name(rva: int, name: bytes) -> None:
        off = IDATA_RAW + (rva - IDATA_RVA)
        struct.pack_into("<H", data, off, 0)
        data[off + 2 : off + 2 + len(name) + 1] = name + b"\x00"

    hint_name(HINT_GETSTD, b"GetStdHandle")
    hint_name(HINT_WRITEFILE, b"WriteFile")
    hint_name(HINT_EXITPROCESS, b"ExitProcess")

    return bytes(data)


if __name__ == "__main__":
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out_dir = os.path.join(root, "assets", "exe")
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "hello.exe")
    blob = build_pe()
    with open(out_path, "wb") as f:
        f.write(blob)
    print(f"wrote {out_path} ({len(blob)} bytes)")
