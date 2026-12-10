#!/bin/sh
# Tests the plan editor's model (PlanDoc.swift, PlanEditorModel.swift)
# without the app: compiles it with Tests/PlanEditor and runs it against
# examples/config.json, in the standalone and in the full build.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for flags in "-D STANDALONE" ""; do
  # shellcheck disable=SC2086 # empty, or one flag with its value
  swiftc -swift-version 6 $flags -o "$work/editor-test" \
    "$here/Tests/PlanEditor/main.swift" "$here/Tests/PlanEditor/Stub.swift" \
    "$here/ThermoProMonitor/PlanDoc.swift" "$here/ThermoProMonitor/PlanEditorModel.swift"
  "$work/editor-test" "$here/../examples/config.json"
done
