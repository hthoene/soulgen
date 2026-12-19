#!/usr/bin/env bash
# Generates an Anvil test world with a Soulshale server binary: starts the server in <dir>,
# pregenerates a square of <radius> blocks around spawn in one run (a second run over an
# existing Anvil world skips the unfinished chunks at the old border), then stops it.
# Usage: scripts/pregen-world.sh <soulshale-binary> <server-dir> <radius-blocks> [seed]
set -euo pipefail
bin=$(realpath "$1"); dir=$2; radius=$3; seed=${4:-soulgen}
mkdir -p "$dir"; cd "$dir"
echo "eula=true" > eula.txt
[ -f server.properties ] || printf 'level-seed=%s\nserver-port=%s\nonline-mode=false\n' \
  "$seed" "$((30000 + RANDOM % 20000))" > server.properties
export SOULSHALE_STORAGE__WORLD_FORMAT=anvil
fifo=$(mktemp -u); mkfifo "$fifo"
"$bin" < "$fifo" > server.log 2>&1 &
pid=$!
exec 3> "$fifo"; rm "$fifo"
wait_for() { until grep -q "$1" server.log; do kill -0 "$pid" || { tail -20 server.log; exit 1; }; sleep 2; done; }
wait_for 'Done ('
echo "soulshale pregen start minecraft:overworld spawn radius $radius" >&3
sleep 2
echo "soulshale pregen confirm" >&3
wait_for 'Pregeneration of .* finished'
echo "stop" >&3
wait "$pid"
grep -m1 'Pregeneration of .* finished' server.log
