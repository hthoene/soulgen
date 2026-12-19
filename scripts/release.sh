#!/usr/bin/env bash
# Builds the release package of the SoulGen plugin: `soulgen-<version>.soul`, a Soulshale plugin
# package (zip) with `plugin.toml`, LICENSE, NOTICE, THIRD-PARTY-LICENSES, the Soulshale SDK
# revision it was built against (SOULSHALE-COMMIT) and one library per platform in
# `native/<target>/`, the platforms Soulshale's own plugin packages ship. Writes it with its
# SHA256SUMS to <out-dir> (default target/dist). The version is the workspace's (Cargo.toml).
#
#   scripts/release.sh [<out-dir>]
#   TARGETS="x86_64-unknown-linux-gnu" scripts/release.sh     (a subset, for trying it out)
#
# Cross-builds from Linux: cargo-zigbuild and zig for Linux (glibc 2.28, as Soulshale's
# packages) and macOS, cargo-xwin for Windows (MSVC, static CRT), cargo-about for the licences.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "${1:-$root/target/dist}"
out=$(cd "${1:-$root/target/dist}" && pwd)
targets=${TARGETS:-x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-msvc
    aarch64-apple-darwin x86_64-apple-darwin}
cd "$root"

version=$(cargo metadata --format-version 1 --no-deps --locked |
    python3 -c 'import json, sys
print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "soulgen-plugin"))')
manifest_version=$(sed -n 's/^version = "\(.*\)"$/\1/p' crates/soulgen-plugin/plugin.toml)
if [[ $manifest_version != "$version" ]]; then
    echo "crates/soulgen-plugin/plugin.toml has version $manifest_version, Cargo.toml $version" >&2
    exit 1
fi
sdk=$(sed -n 's|^source = "git+https://github.com/hthoene/soulshale.git?.*#\([0-9a-f]\{40\}\)"$|\1|p' \
    Cargo.lock | sort -u)
if [[ ! $sdk =~ ^[0-9a-f]{40}$ ]]; then
    echo "Cargo.lock: expected one Soulshale revision, found: ${sdk:-none}" >&2
    exit 1
fi

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
about=()
for target in $targets; do
    echo "== $target"
    about+=(--target "$target")
    case $target in
        *-linux-gnu) cargo zigbuild --release --locked -p soulgen-plugin --target "$target.2.28" ;;
        *-apple-darwin) cargo zigbuild --release --locked -p soulgen-plugin --target "$target" ;;
        *-windows-msvc)
            CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
                cargo xwin build --release --locked -p soulgen-plugin --target "$target" ;;
        *) echo "unsupported target $target" >&2; exit 1 ;;
    esac
    case $target in
        *-windows-*) lib=soulgen_plugin.dll ;;
        *-apple-darwin) lib=libsoulgen_plugin.dylib ;;
        *) lib=libsoulgen_plugin.so ;;
    esac
    mkdir -p "$stage/native/$target"
    cp "target/$target/release/$lib" "$stage/native/$target/"
done

cp crates/soulgen-plugin/plugin.toml LICENSE NOTICE "$stage/"
echo "$sdk" > "$stage/SOULSHALE-COMMIT"
scripts/release/third-party-licenses.py "${about[@]}" \
    --output "$stage/THIRD-PARTY-LICENSES"

name=soulgen-$version.soul
rm -f "$out/$name" "$out/SHA256SUMS"
(cd "$stage" && zip -q -X -r -9 "$out/$name" .)
unzip -tq "$out/$name"
(cd "$out" && sha256sum "$name" > SHA256SUMS)
echo "== $out/$name"
cat "$out/SHA256SUMS"
