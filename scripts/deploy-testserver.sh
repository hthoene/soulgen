#!/usr/bin/env bash
# Builds Soulshale (the revision SoulGen's Cargo.lock pins, so server and plugin API match), its
# distant terrain plugin (Distant Horizons) and the SoulGen plugin for x86_64 Linux, copies them
# to the test server and restarts its service (scripts/testserver/install.sh; the first run also
# sets the server up). Needs root SSH access to the host.
#
# Usage: scripts/deploy-testserver.sh [ssh-host]      (default: soulgen-test)
# SOULSHALE_SRC: clean Soulshale checkout to build in (default target/soulshale-src, cloned once);
# the script checks out the pinned revision there.
set -euo pipefail
host=${1:-soulgen-test}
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

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/plugins/soulshale-distant" "$stage/plugins/soulgen"
cp "$src/target/release-fast/soulshale" "$stage/"
cp "$src/plugins/soulshale-distant/plugin.toml" \
    "$src/target/release-fast/libsoulshale_distant.so" "$stage/plugins/soulshale-distant/"
cp "$root/crates/soulgen-plugin/plugin.toml" \
    "$root/target/release/libsoulgen_plugin.so" "$stage/plugins/soulgen/"
cp "$root"/scripts/testserver/{install.sh,control.py,soulshale.service} "$stage/"

echo "== deploying to $host"
tar -C "$stage" -czf - . | ssh "$host" \
    'set -e; d=$(mktemp -d); trap "rm -rf $d" EXIT; tar -C "$d" -xzf -; bash "$d/install.sh"'
