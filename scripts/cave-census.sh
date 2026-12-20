#!/usr/bin/env bash
# The cave census tuning trusts (docs/design/caves.md, "How the census counts"): pregenerates
# the 18 areas of the representative set (tools/soulgen-render/data/representative-areas.txt)
# at seed soulgen in a fresh SoulGen world and in a Vanilla world (kept per Soulshale binary),
# then runs `soulgen-render caves --set representative` on both. Writes
# target/caves/<time>/caves-set.md and prints it.
#
# Usage: scripts/cave-census.sh [--server <soulshale binary>] [soulgen-render options, e.g.
#        --preset calm (the plugin then needs the same preset; default: its defaults)]
# Without --server it builds the pinned Soulshale (scripts/build-soulshale.sh).
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
root=$(cd "$(dirname "$0")/.." && pwd)
server=
if [[ ${1:-} == --server ]]; then server=$(realpath "$2"); shift 2; fi
if [[ -z $server ]]; then
    "$root/scripts/build-soulshale.sh"
    server=${SOULSHALE_SRC:-$root/target/soulshale-src}/target/release-fast/soulshale
fi
(cd "$root" && cargo build --locked --release -q -p soulgen-plugin -p soulgen-render)
out=$root/target/caves
areas=$root/tools/soulgen-render/data/representative-areas.txt
plugin=$out/plugin/soulgen
mkdir -p "$plugin"
cp "$root/crates/soulgen-plugin/plugin.toml" "$root/target/release/libsoulgen_plugin.so" "$plugin/"

vanilla=$out/worlds/vanilla-$(sha1sum "$server" | cut -c1-12)-$(sha1sum "$areas" | cut -c1-8)
if [[ ! -f $vanilla/done ]]; then
    rm -rf "$out"/worlds/vanilla-*
    python3 "$root/scripts/caves/pregen.py" --server "$server" --folder "$vanilla" \
        --areas "$areas" --generator vanilla
    touch "$vanilla/done"
fi
python3 "$root/scripts/caves/pregen.py" --server "$server" --folder "$out/worlds/soulgen" \
    --areas "$areas" --generator soulgen --plugin "$plugin"

report=$out/$(date +%Y%m%d-%H%M%S)
"$root/target/release/soulgen-render" caves "soulgen=$out/worlds/soulgen/world" \
    "vanilla=$vanilla/world" --set representative --out "$report" "$@"
