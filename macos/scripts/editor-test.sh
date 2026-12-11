#!/bin/sh
# Tests the plan editor's model (PlanDoc.swift, PlanEditorModel.swift)
# without the app: compiles it with Tests/PlanEditor and runs it against
# examples/config.json.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
swiftc -swift-version 6 -o "$work/editor-test" \
  "$here/Tests/PlanEditor/main.swift" "$here/Tests/PlanEditor/Stub.swift" \
  "$here/ThermoProMonitor/PlanDoc.swift" "$here/ThermoProMonitor/PlanEditorModel.swift"
"$work/editor-test" "$here/../examples/config.json"
