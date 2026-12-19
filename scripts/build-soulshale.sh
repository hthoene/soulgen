#!/usr/bin/env bash
# Builds Soulshale at the revision SoulGen's Cargo.lock pins (so server and plugin API match),
# its distant terrain plugin (Distant Horizons) and the SoulGen plugin. Outputs:
# $SOULSHALE_SRC/target/release-fast/{soulshale,libsoulshale_distant.so} and
# target/release/libsoulgen_plugin.so.
#
# Usage: scripts/build-soulshale.sh
# SOULSHALE_SRC: clean Soulshale checkout to build in (default target/soulshale-src, cloned once);
# the script checks out the pinned revision there.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
src=${SOULSHALE_SRC:-$root/target/soulshale-src}

rev=$(sed -n '/^name = "soulshale-plugin"$/,/^source/s/^source = "git+.*#\([0-9a-f]*\)"$/\1/p' \
    "$root/Cargo.lock")
if [[ -z "$rev" ]]; then
    echo "soulshale-plugin is not pinned to a Soulshale git revision in Cargo.lock" >&2
    exit 1
fi
[[ -d $src ]] || git clone -q https://github.com/hthoene/soulshale.git "$src"
if [[ -n "$(git -C "$src" status --porcelain)" ]]; then
    echo "$src has uncommitted changes" >&2
    exit 1
fi
git -C "$src" fetch -q origin
git -C "$src" checkout -q --detach "$rev"
echo "== Soulshale $(git -C "$src" log --oneline -1)"

(cd "$src" && cargo build --locked --profile release-fast -p soulshale -p soulshale-distant)
(cd "$root" && cargo build --locked --release -p soulgen-plugin)
