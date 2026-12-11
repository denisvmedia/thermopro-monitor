#!/bin/sh
# Tests the chart's model (ChartModel.swift) without the app: compiles it
# with Tests/Chart and runs it. It waits for the animation, so it takes
# some seconds.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
swiftc -swift-version 6 -o "$work/chart-test" \
  "$here/Tests/Chart/main.swift" "$here/../apple/Shared/ChartModel.swift" "$here/../apple/Shared/Degrees.swift"
"$work/chart-test"
