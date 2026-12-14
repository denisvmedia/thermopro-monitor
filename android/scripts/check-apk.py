#!/usr/bin/env python3
"""Check that the APK includes page-aligned Rust and JNA libraries for both ABIs."""

import struct
import sys
import zipfile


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
    with zipfile.ZipFile(sys.argv[1]) as apk:
        libraries = {path for path in apk.namelist() if path.startswith("lib/") and path.endswith(".so")}
        required = {f"lib/{abi}/{name}" for abi in MACHINES for name in ("libthermopro_ffi.so", "libjnidispatch.so")}
        if not required.issubset(libraries):
            sys.exit(f"Missing native libraries: {sorted(required - libraries)}")
        for library in sorted(libraries):
            abi = library.split("/")[1]
            if abi not in MACHINES:
                sys.exit(f"Unexpected ABI: {abi}")
            try:
                verify_library(apk.read(library), MACHINES[abi])
            except (ValueError, struct.error) as error:
                sys.exit(f"{library}: {error}")
            print(f"{library}: 16 KB ELF alignment verified")


if __name__ == "__main__":
    main()
