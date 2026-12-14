#!/usr/bin/env python3
"""Check the payload permissions and quarantine attributes in a Mac App Store installer."""

import stat
import subprocess
import sys
import tempfile
from pathlib import Path


def main(package: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="heatplan-package-") as directory:
        expanded = Path(directory) / "expanded"
        subprocess.run(["pkgutil", "--expand-full", str(package.resolve()), str(expanded)], check=True)
        manifests = list(expanded.rglob("Bom"))
        if not manifests:
            raise SystemExit("The installer has no payload manifest")

        rejected = []
        quarantined = []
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

            payload = manifest.parent / "Payload"
            attributes = subprocess.check_output(["xattr", "-rs", str(payload)], text=True)
            for attribute in attributes.splitlines():
                if attribute.endswith(": com.apple.quarantine"):
                    path, _ = attribute.rsplit(": ", 1)
                    quarantined.append(str(Path(path).relative_to(payload)))

        problems = []
        if rejected:
            problems.append("Installer entries inaccessible to non-root users:\n" + "\n".join(rejected))
        if quarantined:
            problems.append("Installer entries with com.apple.quarantine:\n" + "\n".join(quarantined))
        if problems:
            raise SystemExit("\n".join(problems))
        if not entries:
            raise SystemExit("The installer has no payload entries")
        print(f"Verified permissions and quarantine attributes for {entries} installer payload entries.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: check-app-store-package.py package.pkg")
    main(Path(sys.argv[1]))
