#!/usr/bin/env bash
# Pregenerates an area of the test server's overworld while it runs (players may stay online),
# then copies its region files here as a world folder for soulgen-render and the checks.
# Pregenerate an area in one run: a second run over an Anvil world leaves the old border's
# unfinished chunks as gaps.
#
# Usage: scripts/testserver-pregen.sh <radius-blocks> <out-dir> [<x> <z>] [ssh-host]
#        ssh-host defaults to $SOULGEN_TEST_HOST.
#        <radius-blocks> 0 only fetches what the server has. Center: spawn unless <x> <z> given.
set -euo pipefail
radius=$1 out=$2
if [[ $# -ge 4 ]]; then center="center $3 $4" host=${5:-}; else center=spawn host=${3:-}; fi
host=${host:-${SOULGEN_TEST_HOST:?give the ssh host or set SOULGEN_TEST_HOST}}
here=$(cd "$(dirname "$0")" && pwd)

if [[ $radius -gt 0 ]]; then
    ssh "$host" python3 - /opt/soulshale/control.sock pregen minecraft:overworld "$center" \
        radius "$radius" < "$here/testserver/control.py"
fi

mkdir -p "$out"
# The overworld's regions sit in dimensions/minecraft/overworld/ since Minecraft 26.1.
ssh "$host" 'cd /opt/soulshale/world && r=dimensions/minecraft/overworld/region &&
    { [[ -d $r ]] || r=region; } && tar -cf - level.dat "$r"' | tar -C "$out" -xf -
echo "== $(find "$out" -name '*.mca' | wc -l) region files in $out"
