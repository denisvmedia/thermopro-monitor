#!/usr/bin/env python3
"""Check the permissions recorded in a Mac App Store installer's payload."""

import stat
import subprocess
import sys
import tempfile
from pathlib import Path


def main(package: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="heatplan-package-") as directory:
        expanded = Path(directory) / "expanded"
        subprocess.run(["pkgutil", "--expand", str(package.resolve()), str(expanded)], check=True)
        manifests = list(expanded.rglob("Bom"))
        if not manifests:
            raise SystemExit("The installer has no payload manifest")

        rejected = []
        entries = 0
        for manifest in manifests:
            listing = subprocess.check_output(["lsbom", "-p", "fm", str(manifest)], text=True)
            for entry in listing.splitlines():
                path, mode_text = entry.rsplit("\t", 1)
                mode = int(mode_text, 8)
                if path == "." or stat.S_ISLNK(mode):
                    continue
                entries += 1
                required = 0o055 if stat.S_ISDIR(mode) or mode & 0o100 else 0o044
                if mode & required != required:
                    rejected.append(f"{mode & 0o777:o} {path}")

        if rejected:
            raise SystemExit("Installer entries inaccessible to non-root users:\n" + "\n".join(rejected))
        if not entries:
            raise SystemExit("The installer has no payload entries")
        print(f"Verified read and execute permissions on {entries} installer payload entries.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: check-package-permissions.py package.pkg")
    main(Path(sys.argv[1]))
