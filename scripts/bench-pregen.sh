#!/usr/bin/env bash
# The end-to-end benchmark (docs/ROADMAP.md T2): pregen chunk rate, CPU time per chunk and RSS
# of Soulshale with SoulGen against Soulshale's Vanilla generator, same seed and area, fresh
# worlds (scripts/bench/pregen.py), plus the chunk rate of one cave-heavy square on its own
# (pregen.py --cave-square). Writes target/bench/<time>-<where>.{jsonl,md} and prints the report.
#
# Locally it builds the pinned Soulshale and the plugin (scripts/build-soulshale.sh) and limits
# the server to the test server's budget (6 cores, 3072 MiB). On the test server it measures the
# deployed programs (scripts/deploy-testserver.sh first for a new build) in a folder of its own,
# as the server's user, next to the running test server, which keeps its world and players.
#
# Usage: scripts/bench-pregen.sh [--host <ssh-host>] [pregen.py options, e.g. --runs 3]
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
root=$(cd "$(dirname "$0")/.." && pwd)
host=
if [[ ${1:-} == --host ]]; then host=$2; shift 2; fi
out=$root/target/bench
mkdir -p "$out"
name=$out/$(date +%Y%m%d-%H%M%S)-${host:-local}

if [[ -z $host ]]; then
    src=${SOULSHALE_SRC:-$root/target/soulshale-src}
    "$root/scripts/build-soulshale.sh"
    plugin=$out/plugin/soulgen
    mkdir -p "$plugin"
    cp "$root/crates/soulgen-plugin/plugin.toml" "$root/target/release/libsoulgen_plugin.so" \
        "$plugin/"
    python3 "$root/scripts/bench/pregen.py" --server "$src/target/release-fast/soulshale" \
        --plugin "$plugin" --work "$out/work" "$@" | tee "$name.jsonl"
    where="local ($(nproc) cores)"
else
    tar -C "$root/scripts" -cf - bench/pregen.py testserver/control.py | ssh "$host" "
        set -e; d=\$(mktemp -d /var/tmp/soulgen-bench.XXXXXX); trap 'rm -rf \$d' EXIT
        tar -C \$d -xf -; chown -R soulshale \$d
        runuser -u soulshale -- python3 \$d/bench/pregen.py --server /opt/soulshale/soulshale \
            --plugin /opt/soulshale/plugins/soulgen --work \$d/work ${*:+$(printf "%q " "$@")}" |
        tee "$name.jsonl"
    where="test server $host"
fi
python3 "$root/scripts/bench/report.py" "$where" "$name.jsonl" | tee "$name.md"
