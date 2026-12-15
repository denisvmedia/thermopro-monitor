#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 3 ]]; then
    printf 'Usage: %s <input.apk> <test-key.p12> <output.apk>\n' "$0" >&2
    exit 2
fi

: "${ANDROID_HOME:?Missing Android SDK path}"
: "${TEST_APK_KEYSTORE_PASSWORD:?Missing test keystore password}"
: "${TEST_APK_KEY_ALIAS:?Missing test key alias}"
: "${TEST_APK_CERT_SHA256:?Missing test certificate SHA-256}"

build_tools="$ANDROID_HOME/build-tools/36.0.0"
expected=$(printf '%s' "$TEST_APK_CERT_SHA256" | tr -d '[:space:]:' | tr '[:upper:]' '[:lower:]')
if [[ ! "$expected" =~ ^[0-9a-f]{64}$ ]]; then
    printf 'TEST_APK_CERT_SHA256 must contain a SHA-256 certificate fingerprint.\n' >&2
    exit 2
fi

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

# Gradle already aligned the input. Verify that signing preserves the alignment.
"$build_tools/apksigner" sign --ks "$2" --ks-type PKCS12 --ks-key-alias "$TEST_APK_KEY_ALIAS" \
    --ks-pass env:TEST_APK_KEYSTORE_PASSWORD --key-pass env:TEST_APK_KEYSTORE_PASSWORD \
    --v4-signing-enabled false --out "$scratch/signed.apk" "$1"

verification=$("$build_tools/apksigner" verify --print-certs "$scratch/signed.apk")
actual=$(sed -n 's/^Signer #[0-9][0-9]* certificate SHA-256 digest: //p' <<< "$verification")
if [[ "$actual" != "$expected" ]]; then
    printf 'The APK signer does not match the configured test certificate.\n' >&2
    exit 1
fi
"$build_tools/zipalign" -c -P 16 4 "$scratch/signed.apk"
cp "$scratch/signed.apk" "$3"
