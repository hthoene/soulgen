#!/usr/bin/env bash
# Builds Soulshale at the revision SoulGen's Cargo.lock pins (so server and plugin API match),
# the distant terrain plugin (Distant Horizons) from its own repository hthoene/soulshale-distant
# and the SoulGen plugin. Outputs: $SOULSHALE_SRC/target/release-fast/soulshale,
# $DISTANT_SRC/target/release-fast/libsoulshale_distant.so and target/release/libsoulgen_plugin.so.
#
# Usage: scripts/build-soulshale.sh
# SOULSHALE_SRC: clean Soulshale checkout to build in (default target/soulshale-src, cloned once);
# the script checks out the pinned revision there.
# DISTANT_SRC: clean soulshale-distant checkout to build in (default target/soulshale-distant-src,
# cloned once). DISTANT_REV: its revision to build (default origin/main, the latest). The plugin
# pins its own Soulshale revision; the host loads it as long as its plugin API is not newer.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
src=${SOULSHALE_SRC:-$root/target/soulshale-src}
distant_src=${DISTANT_SRC:-$root/target/soulshale-distant-src}
distant_rev=${DISTANT_REV:-origin/main}

# Clones $1 into $2 once, then checks out revision $3 there (detached).
checkout() {
    [[ -d $2 ]] || git clone -q "$1" "$2"
    if [[ -n "$(git -C "$2" status --porcelain)" ]]; then
        echo "$2 has uncommitted changes" >&2
        exit 1
    fi
    git -C "$2" fetch -q origin
    git -C "$2" checkout -q --detach "$3"
}

rev=$(sed -n '/^name = "soulshale-plugin"$/,/^source/s/^source = "git+.*#\([0-9a-f]*\)"$/\1/p' \
    "$root/Cargo.lock")
if [[ -z "$rev" ]]; then
    echo "soulshale-plugin is not pinned to a Soulshale git revision in Cargo.lock" >&2
    exit 1
fi
checkout https://github.com/hthoene/soulshale.git "$src" "$rev"
echo "== Soulshale $(git -C "$src" log --oneline -1)"
checkout https://github.com/hthoene/soulshale-distant.git "$distant_src" "$distant_rev"
echo "== soulshale-distant $(git -C "$distant_src" log --oneline -1)"

(cd "$src" && cargo build --locked --profile release-fast -p soulshale)
(cd "$distant_src" && cargo build --locked --profile release-fast)
(cd "$root" && cargo build --locked --release -p soulgen-plugin)
