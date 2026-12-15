#!/usr/bin/env python3
"""Verify the release manifest after decoding it with bundletool."""

import sys
import xml.etree.ElementTree as ET


ANDROID = "{http://schemas.android.com/apk/res/android}"


def main():
    expected_name, expected_code = sys.argv[1:]
    manifest = ET.parse(sys.stdin).getroot()
    app = manifest.find("application")
    sdk = manifest.find("uses-sdk")

    checks = [
        (manifest.get("package") == "uk.vojt.denis.thermopro.monitor", "application ID"),
        (manifest.get(ANDROID + "versionName") == expected_name, "version name"),
        (manifest.get(ANDROID + "versionCode") == str(int(expected_code)), "version code"),
        (sdk is not None and sdk.get(ANDROID + "minSdkVersion") == "26", "minimum SDK"),
        (sdk is not None and int(sdk.get(ANDROID + "targetSdkVersion", "0")) >= 36, "target SDK"),
        (app is not None and app.get(ANDROID + "debuggable", "false") == "false", "release debuggable flag"),
        (app is not None and app.get(ANDROID + "testOnly", "false") == "false", "release test-only flag"),
    ]
    for passed, check in checks:
        if not passed:
            sys.exit(f"Unexpected {check} in the release manifest.")
    print(f"Release manifest verified for version {expected_name} ({expected_code}).")


if __name__ == "__main__":
    main()
