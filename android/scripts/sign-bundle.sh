#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 ]]; then
    printf 'Usage: %s <unsigned.aab> <signed.aab>\n' "$0" >&2
    exit 2
fi

: "${PLAY_UPLOAD_KEYSTORE_BASE64:?Missing upload keystore}"
: "${PLAY_UPLOAD_KEYSTORE_PASSWORD:?Missing upload keystore password}"
: "${PLAY_UPLOAD_KEY_ALIAS:?Missing upload key alias}"
: "${PLAY_UPLOAD_CERT_SHA256:?Missing upload certificate SHA-256}"

umask 077
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

python3 - "$1" "$scratch/upload.p12" <<'PY'
import base64
import os
from pathlib import Path
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as bundle:
    names = {path.upper() for path in bundle.namelist()}
    if not {"BUNDLECONFIG.PB", "BASE/MANIFEST/ANDROIDMANIFEST.XML"} <= names:
        sys.exit("The input is not an Android App Bundle.")
    if any(path.startswith("META-INF/") and path.endswith((".SF", ".RSA", ".DSA", ".EC")) for path in names):
        sys.exit("Use an unsigned Android App Bundle.")

Path(sys.argv[2]).write_bytes(base64.b64decode(os.environ["PLAY_UPLOAD_KEYSTORE_BASE64"], validate=True))
PY
unset PLAY_UPLOAD_KEYSTORE_BASE64

keytool -exportcert -storetype PKCS12 -keystore "$scratch/upload.p12" \
    -storepass:env PLAY_UPLOAD_KEYSTORE_PASSWORD -alias "$PLAY_UPLOAD_KEY_ALIAS" -file "$scratch/upload.der"

expected=$(printf '%s' "$PLAY_UPLOAD_CERT_SHA256" | tr -d '[:space:]:' | tr '[:upper:]' '[:lower:]')
actual=$(python3 - "$scratch/upload.der" <<'PY'
import hashlib
from pathlib import Path
import sys

print(hashlib.sha256(Path(sys.argv[1]).read_bytes()).hexdigest())
PY
)
if [[ "$expected" != "$actual" ]]; then
    printf 'The keystore certificate does not match the configured Play upload certificate.\n' >&2
    exit 1
fi

jarsigner -storetype PKCS12 -keystore "$scratch/upload.p12" -storepass:env PLAY_UPLOAD_KEYSTORE_PASSWORD \
    -signedjar "$scratch/signed.aab" "$1" "$PLAY_UPLOAD_KEY_ALIAS"
unset PLAY_UPLOAD_KEYSTORE_PASSWORD

# Trust only the expected public certificate when verifying the signed entries.
keytool -importcert -noprompt -storetype PKCS12 -keystore "$scratch/verify.p12" \
    -storepass verification -alias "$PLAY_UPLOAD_KEY_ALIAS" -file "$scratch/upload.der"
jarsigner -verify -strict -storetype PKCS12 -keystore "$scratch/verify.p12" -storepass verification \
    "$scratch/signed.aab" "$PLAY_UPLOAD_KEY_ALIAS"

cp "$scratch/signed.aab" "$2"
