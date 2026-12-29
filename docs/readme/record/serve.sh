#!/bin/sh
# Starts the made-up home on port 18110 and one server for each weather of
# demo.py on the ports 18111 to 18118, until it is stopped.
#
# Usage: serve.sh [BINARY]   (default target/debug/thermopro-monitor)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bin=${1:-$here/../../../target/debug/thermopro-monitor}
work=$(mktemp -d)
trap 'kill $pids 2>/dev/null || true; rm -rf "$work"' EXIT INT TERM

python3 "$here/demo.py" serve &
pids=$!
"$bin" --database-url "sqlite://$work/home.db" --config "$here/home.json" --scanner http://127.0.0.1:19502 \
  --aircon-url http://127.0.0.1:19502 --listen 0.0.0.0:18110 >"$work/home.log" 2>&1 &
pids="$pids $!"
for i in 1 2 3 4 5 6 7 8; do
  sed "s/59\.91/$i/" "$here/home.json" >"$work/$i.json"
  "$bin" --database-url none --config "$work/$i.json" --scanner none --listen "0.0.0.0:1811$i" >"$work/$i.log" 2>&1 &
  pids="$pids $!"
done
sleep 3
python3 "$here/demo.py" seed "$work/home.db"
echo "ready: http://127.0.0.1:18110"
wait
