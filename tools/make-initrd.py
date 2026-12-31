#!/usr/bin/env python3
"""Pack files into a Xdos/Zeybros boot initrd (XINITRD1).

Usage:
    python tools/make-initrd.py OUTPUT [DEST=SOURCE ...]

Example:
    python tools/make-initrd.py build/zeybros.initrd \
        /bin/zeybros-smoke=target/x86_64-xdos/release/zeybros-smoke

Format (little-endian):
    header:   magic b"XINITRD1", u32 entry_count, u32 reserved(0)
    entries:  u16 path_len, u16 reserved(0), u32 data_offset, u32 data_size,
              then path_len bytes of absolute UTF-8 path (leading '/')
    payloads: raw file bytes, addressed by data_offset from archive start
"""

import argparse
import struct
import sys
from pathlib import Path

MAGIC = b"XINITRD1"
HEADER_LEN = 16
ENTRY_HEADER_LEN = 12
MAX_ENTRIES = 4096
MAX_ARCHIVE_BYTES = 64 * 1024 * 1024
MAX_PATH_LEN = 512


def parse_spec(spec: str):
    if "=" in spec:
        dest, src = spec.split("=", 1)
    else:
        src = spec
        dest = "/" + Path(src).name
    if not dest.startswith("/"):
        dest = "/" + dest
    return dest, src


def validate_dest(dest: str):
    if dest == "/" or dest.endswith("/") or "\\" in dest or "\0" in dest:
        raise ValueError(f"invalid destination path: {dest!r}")
    path_len = len(dest.encode("utf-8"))
    if path_len == 0 or path_len > MAX_PATH_LEN:
        raise ValueError(f"destination path length out of range: {dest!r}")
    if any(part in (".", "..") for part in dest.split("/")):
        raise ValueError(f"non-canonical destination path: {dest!r}")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("output", help="output .initrd file")
    ap.add_argument("files", nargs="+", metavar="DEST=SOURCE")
    args = ap.parse_args(argv)

    if len(args.files) > MAX_ENTRIES:
        ap.error(f"too many entries ({len(args.files)} > {MAX_ENTRIES})")

    entries = []
    seen = set()
    for spec in args.files:
        dest, src = parse_spec(spec)
        try:
            validate_dest(dest)
        except ValueError as e:
            ap.error(str(e))
        key = dest.lower()
        if key in seen:
            ap.error(f"duplicate destination path: {dest}")
        seen.add(key)
        try:
            data = Path(src).read_bytes()
        except OSError as e:
            ap.error(f"cannot read {src}: {e}")
        if not data:
            print(f"warning: {src} is empty", file=sys.stderr)
        entries.append((dest, data))

    directory_size = HEADER_LEN + sum(
        ENTRY_HEADER_LEN + len(dest.encode("utf-8")) for dest, _ in entries
    )
    total_size = directory_size + sum(len(data) for _, data in entries)
    if total_size > MAX_ARCHIVE_BYTES:
        ap.error(
            f"archive too large ({total_size} bytes > {MAX_ARCHIVE_BYTES} bytes)"
        )

    out = bytearray()
    out += MAGIC
    out += struct.pack("<II", len(entries), 0)

    cursor = directory_size
    payloads = bytearray()
    for dest, data in entries:
        path = dest.encode("utf-8")
        out += struct.pack("<HHII", len(path), 0, cursor, len(data))
        out += path
        payloads += data
        cursor += len(data)
    out += payloads
    assert len(out) == total_size

    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(out)
    print(
        f"initrd: {output} ({len(entries)} files, {len(out)} bytes)"
    )


if __name__ == "__main__":
    main()
