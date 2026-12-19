#!/usr/bin/env bash
# Checks SoulGen's hard rules on a pregenerated world and writes one pass/fail report:
# every Vanilla biome (share, distance from spawn), every natural block per biome and every ore
# (soulgen-coverage scan against data/vanilla/), diamonds at most --diamond-max × Vanilla, and
# every Vanilla structure found by /locate from spawn (against data/vanilla/structures.toml).
#
# Usage: scripts/guarantee-check.sh [--host <ssh-host> | --server <soulshale-binary>]
#            [--pregen <radius>] [--seed <seed>] [--dimension overworld] [--diamond-max 0.5]
#            [--out <report.md>] <world-dir> [<more world folders>...]
#   --host    the test server: --pregen pregenerates its world first (scripts/testserver-pregen.sh,
#             radius 0 or no --pregen and an empty <world-dir>: fetch only); /locate runs there.
#   --server  a local server in <world-dir> (a server folder, its world in <world-dir>/world):
#             --pregen makes the world first (scripts/pregen-world.sh, --seed), then the server is
#             started on it for /locate and stopped.
#   neither   <world-dir> is a world folder; the structure check is not run.
# More world folders (other seeds) are scanned together with the first: one Vanilla seed of a
# few thousand blocks lacks biomes and rare blocks; data/vanilla/baseline.toml holds four.
# Exit 0 when every check passes, 2 when one fails. Report: target/guarantee/<time>.md.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
host= server= radius= seed=soulgen dimension=overworld diamond_max=0.5 out=
usage() { sed -n '2,/^set /p' "$0" | sed '$d'; exit 1; }
while [[ $# -gt 0 && $1 == --* ]]; do
    case $1 in
        --host) host=$2 ;;
        --server) server=$(realpath "$2") ;;
        --pregen) radius=$2 ;;
        --seed) seed=$2 ;;
        --dimension) dimension=$2 ;;
        --diamond-max) diamond_max=$2 ;;
        --out) out=$2 ;;
        *) usage ;;
    esac
    shift 2
done
[[ $# -ge 1 ]] || usage
dir=$(realpath -m "$1")
shift
more=("$@")
# The Vanilla data each dimension is checked against; Nether and End are added here later.
case $dimension in
    overworld) inventory=$root/data/vanilla/inventory.toml baseline=$root/data/vanilla/baseline.toml
        structures_baseline=$root/data/vanilla/structures.toml ;;
    *) echo "dimension $dimension: no Vanilla data yet" >&2; exit 1 ;;
esac
id=minecraft:$dimension
out=${out:-$root/target/guarantee/$(date +%Y%m%d-%H%M%S).md}
mkdir -p "$(dirname "$out")"
out=$(realpath -m "$out")
timings=
now() { date +%s.%N; }
took() { timings+="$1=$(awk "BEGIN { print $(now) - $2 }"),"; }

# 1. The world.
world=$dir
t=$(now)
if [[ -n $host ]]; then
    if [[ -n $radius || -z $(find "$dir" -name '*.mca' -print -quit 2>/dev/null) ]]; then
        "$here/testserver-pregen.sh" "${radius:-0}" "$dir" "$host"
        took pregen "$t"
    fi
elif [[ -n $server ]]; then
    world=$dir/world
    if [[ -n $radius ]]; then
        "$here/pregen-world.sh" "$server" "$dir" "$radius" "$seed"
        took pregen "$t"
    fi
fi

# 2. Biomes, blocks, ores.
t=$(now)
coverage=$root/target/release/soulgen-coverage
(cd "$root" && cargo build --quiet --release --locked -p soulgen-coverage)
# Exit 2 (a check failed) is a result; the report says which.
"$coverage" scan "$world" "${more[@]}" --inventory "$inventory" --baseline "$baseline" \
    --diamond-max "$diamond_max" --report "$out.coverage.md" || [[ $? -eq 2 ]]
took scan "$t"

# 3. Structures: every one any biome of the dimension has.
t=$(now)
mapfile -t ids < <(grep '^structures = ' "$inventory" | grep -o '"[a-z0-9_/]*"' | tr -d '"' |
    sort -u | sed 's/^/minecraft:/')
located=$out.structures.jsonl
if [[ -n $host ]]; then
    # control.py's code goes ahead of locate.py, as the server's copy may be older.
    { sed '/^if __name__/,$d' "$here/testserver/control.py"; cat "$here/guarantee/locate.py"; } |
        ssh "$host" python3 - /opt/soulshale/control.sock --dimension "$id" "${ids[@]}" > "$located"
elif [[ -n $server ]]; then
    (
        cd "$dir"
        [[ -f server.properties ]] || printf 'level-seed=%s\nserver-port=%s\nonline-mode=false\n' \
            "$seed" "$((30000 + RANDOM % 20000))" > server.properties
        SOULSHALE_EULA=true SOULSHALE_STORAGE__WORLD_FORMAT=anvil \
            SOULSHALE_ADMIN__CONTROL_SOCKET=guarantee.sock "$server" < /dev/null > guarantee.log 2>&1 &
        pid=$!
        trap 'kill $pid 2>/dev/null || true' EXIT
        python3 -B "$here/testserver/control.py" guarantee.sock ready 300 > /dev/null
        python3 -B "$here/guarantee/locate.py" guarantee.sock --dimension "$id" --stop "${ids[@]}" \
            > "$located"
        wait "$pid"
        trap - EXIT
    )
else
    located=-
fi
[[ $located == - ]] || took locate "$t"

python3 -B "$here/guarantee/report.py" render --coverage "$out.coverage.md" \
    --structures "$located" --baseline "$structures_baseline" --world "$(echo "$world" "${more[@]}")" \
    --dimension "$id" --timings "${timings%,}" --out "$out"
