#!/usr/bin/env python3
"""Writes the open source components of an app, with their licenses, as
JSON for its About window. The list is what cargo links into the app's core,
so it cannot get out of date. rust.sh runs it on every build.

Usage: licenses.py OUT.json [TARGET...]   (default: the Mac's targets)
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
TARGETS = sys.argv[2:] or ["aarch64-apple-darwin", "x86_64-apple-darwin"]
FILES = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense)", re.I)
# The terms alone, without whose they are.
MIT = "Permission is" + (ROOT / "LICENSE").read_text().split("Permission is", 1)[1].rstrip()
# Parts that are not crates of their own.
EXTRA = [
    {
        "name": "SQLite",
        "version": "",
        "license": "Public domain",
        "url": "https://sqlite.org",
        "text": "The author disclaims copyright to this source code. SQLite is in the public domain.",
    }
]


def cargo(*args):
    return subprocess.run(
        ["cargo", *args, "--locked"], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout


def linked():
    """Name and version of every crate in the app, without build tools."""
    found = set()
    for target in TARGETS:
        tree = cargo("tree", "-p", "thermopro-ffi", "-e", "normal,no-proc-macro",
                     "--target", target, "--prefix", "none", "-f", "{p}")
        for line in tree.splitlines():
            m = re.match(r"(\S+) v(\S+)", line)
            if m and not m[1].startswith("thermopro"):
                found.add((m[1], m[2]))
    return found


def texts(folder, license):
    """The license files to show: one is enough where the license is a choice."""
    files = sorted(f for f in folder.iterdir() if f.is_file() and FILES.match(f.name))
    notices = [f for f in files if f.name.lower().startswith(("notice", "copyright"))]
    files = [f for f in files if f not in notices]
    if "AND" not in license and re.search(r"OR|/", license):
        mit = [f for f in files if "mit" in f.name.lower()]
        files = mit[:1] or files
    return "\n\n".join(f.read_text(errors="replace").strip() for f in files + notices)


def main():
    crates = linked()
    meta = json.loads(cargo("metadata", "--format-version", "1"))
    parts, missing = [], []
    for p in meta["packages"]:
        if (p["name"], p["version"]) not in crates:
            continue
        license = p["license"] or "See the license text"
        text = texts(pathlib.Path(p["manifest_path"]).parent, license)
        if not text:
            # Some crates ship without the file: say whose they are.
            missing.append(p["name"])
            authors = ", ".join(a.split(" <")[0] for a in p["authors"]) or f"the {p['name']} authors"
            text = f"Copyright (c) {authors}\n\n"
            if "MIT" in license:
                text += MIT
            else:
                # MPL-2.0 asks for the terms and the place of the source.
                text += f"Licensed under {license}, https://spdx.org/licenses/{license}.html\nSource code: {p['repository']}"
        parts.append({
            "name": p["name"],
            "version": p["version"],
            "license": license.replace("/", " OR "),
            "url": p["repository"] or p["homepage"] or f"https://crates.io/crates/{p['name']}",
            "text": text,
        })
    if len(parts) != len(crates):
        sys.exit(f"licenses.py: {len(crates)} crates in the app, {len(parts)} with data")
    parts = sorted(parts + EXTRA, key=lambda p: (p["name"].lower(), p["version"]))
    # Most texts repeat: each is kept once.
    unique = []
    for p in parts:
        if p["text"] not in unique:
            unique.append(p["text"])
        p["text"] = unique.index(p["text"])
    out = {"app": (ROOT / "LICENSE").read_text().strip(), "components": parts, "texts": unique}
    data = json.dumps(out, ensure_ascii=False, indent=1)
    path = pathlib.Path(sys.argv[1])
    if not path.exists() or path.read_text() != data:
        path.write_text(data)
    if missing and "-v" in sys.argv:
        print("without a license file:", ", ".join(missing))


main()
