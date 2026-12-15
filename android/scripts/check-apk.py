#!/usr/bin/env python3
"""Check the app license, required native libraries, and ELF alignment in an APK or AAB."""

import struct
import sys
import zipfile
from pathlib import Path


PAGE = 16 * 1024
MACHINES = {"arm64-v8a": 183, "x86_64": 62}


def verify_library(data, machine):
    if data[:6] != b"\x7fELF\x02\x01":
        raise ValueError("expected a 64-bit little-endian ELF library")
    if struct.unpack_from("<H", data, 18)[0] != machine:
        raise ValueError("ELF machine type does not match the ABI")
    phoff = struct.unpack_from("<Q", data, 32)[0]
    entry_size, count = struct.unpack_from("<HH", data, 54)
    loads = 0
    for i in range(count):
        kind, _, file_offset, address, _, _, _, alignment = struct.unpack_from(
            "<IIQQQQQQ", data, phoff + i * entry_size
        )
        if kind == 1:  # PT_LOAD
            loads += 1
            if alignment < PAGE or (file_offset - address) % PAGE:
                raise ValueError("a loadable ELF segment is not 16 KB aligned")
    if not loads:
        raise ValueError("expected a loadable ELF segment")


def main():
    filename = sys.argv[1]
    prefix = "base/" if filename.endswith(".aab") else ""
    root = f"{prefix}lib/"
    with zipfile.ZipFile(filename) as archive:
        license_asset = f"{prefix}assets/heatplan-license.txt"
        license_text = (Path(__file__).resolve().parents[1] / "LICENSE").read_bytes()
        if license_asset not in archive.namelist() or archive.read(license_asset) != license_text:
            sys.exit(f"{license_asset}: expected the exact text of android/LICENSE")
        print(f"{license_asset}: PolyForm Strict license verified")
        libraries = {path for path in archive.namelist() if path.startswith(root) and path.endswith(".so")}
        required = {f"{root}{abi}/{name}" for abi in MACHINES for name in ("libthermopro_ffi.so", "libjnidispatch.so")}
        if not required.issubset(libraries):
            sys.exit(f"Missing native libraries: {sorted(required - libraries)}")
        for library in sorted(libraries):
            abi = library.removeprefix(root).split("/")[0]
            if abi not in MACHINES:
                sys.exit(f"Unexpected ABI: {abi}")
            try:
                verify_library(archive.read(library), MACHINES[abi])
            except (ValueError, struct.error) as error:
                sys.exit(f"{library}: {error}")
            print(f"{library}: 16 KB ELF alignment verified")


if __name__ == "__main__":
    main()
