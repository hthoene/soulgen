#!/usr/bin/env bash
# Prepares Vanilla's data for the tools that read it (`soulgen-coverage inventory`) in <dir>:
# `data/` and `version.json` of the pinned server jar and the reports of Mojang's data generator
# (`reports/`). Mojang's data stays on this machine: it is never committed. Needs curl, unzip and
# a JDK 25 (`JAVA_HOME`, `SOULSHALE_JAVA_HOME` or `java` on PATH).
#
#   scripts/vanilla-data.sh .scratch/vanilla
set -euo pipefail

# The release Soulshale targets (its data/vanilla/version.toml).
VERSION=26.4.1
JAR_URL=https://piston-data.mojang.com/v1/objects/20079a472e74225dc17f924ae69eb7710b372f58/server.jar
JAR_SHA1=20079a472e74225dc17f924ae69eb7710b372f58

dir=${1:?usage: scripts/vanilla-data.sh <dir>}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
if [[ -f "$dir/.complete-$JAR_SHA1" ]]; then
    echo "Vanilla $VERSION data already in $dir"
    exit 0
fi

java=java
for home in "${SOULSHALE_JAVA_HOME:-}" "${JAVA_HOME:-}"; do
    if [[ -n "$home" && -x "$home/bin/java" ]]; then
        java="$home/bin/java"
        break
    fi
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -sSfL -o "$work/server.jar" "$JAR_URL"
echo "$JAR_SHA1  $work/server.jar" | sha1sum -c --quiet
unzip -q -o "$work/server.jar" "META-INF/versions/$VERSION/server-$VERSION.jar" -d "$work"
rm -rf "$dir/data" "$dir/reports"
unzip -q -o "$work/META-INF/versions/$VERSION/server-$VERSION.jar" 'data/*' version.json -d "$dir"
# The data generator writes into its working directory's logs/; keep that out of the caller's.
(cd "$work" && "$java" -DbundlerMainClass=net.minecraft.data.Main -jar server.jar --reports \
    --output "$work/generated" >"$work/generator.log" 2>&1) || {
    tail -20 "$work/generator.log"
    exit 1
}
mv "$work/generated/reports" "$dir/reports"
touch "$dir/.complete-$JAR_SHA1"
echo "Vanilla $VERSION data in $dir"
