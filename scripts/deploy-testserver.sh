#!/usr/bin/env bash
# Builds Soulshale, the distant terrain plugin and the SoulGen plugin for x86_64 Linux
# (scripts/build-soulshale.sh), copies them to the test server and restarts its service
# (scripts/testserver/install.sh; the first run also sets the server up). Needs root SSH access
# to the host.
#
# Usage: scripts/deploy-testserver.sh [ssh-host]      (default: $SOULGEN_TEST_HOST)
# SOULSHALE_SRC, DISTANT_SRC, DISTANT_REV: as for scripts/build-soulshale.sh.
set -euo pipefail
host=${1:-${SOULGEN_TEST_HOST:?give the ssh host or set SOULGEN_TEST_HOST}}
root=$(cd "$(dirname "$0")/.." && pwd)
src=${SOULSHALE_SRC:-$root/target/soulshale-src}
distant_src=${DISTANT_SRC:-$root/target/soulshale-distant-src}

"$root/scripts/build-soulshale.sh"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/plugins/soulshale-distant" "$stage/plugins/soulgen"
cp "$src/target/release-fast/soulshale" "$stage/"
cp "$distant_src/plugin.toml" \
    "$distant_src/target/release-fast/libsoulshale_distant.so" "$stage/plugins/soulshale-distant/"
# The settings the plugin ships, so install.sh can bring the server's config.toml up to date.
cp "$distant_src/config.toml" "$stage/plugins/soulshale-distant/config.shipped.toml"
cp "$root/crates/soulgen-plugin/plugin.toml" \
    "$root/target/release/libsoulgen_plugin.so" "$stage/plugins/soulgen/"
cp "$root"/scripts/testserver/{install.sh,control.py,soulshale.service} "$stage/"

echo "== deploying to $host"
tar -C "$stage" -czf - . | ssh "$host" \
    'set -e; d=$(mktemp -d); trap "rm -rf $d" EXIT; tar -C "$d" -xzf -; bash "$d/install.sh"'
