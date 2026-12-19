#!/usr/bin/env bash
# Rebuilds Soulshale's `soulgen-integration` branch: `dev` plus every open Soulshale PR branch
# SoulGen needs. SoulGen builds against it (root `Cargo.toml`) so it never waits for a merge.
# The branch is only ever extended with merges, so commits pinned in `Cargo.lock` stay
# reachable; `--reset` starts again from `dev` (needed after a PR branch was rebased) and keeps
# the previous head as an `ours` parent, so it stays reachable too and no force push is needed.
#
# Usage: scripts/soulshale-integration.sh [--reset] <soulshale checkout>
# Afterwards: `cargo update -p soulshale-plugin` here, and drop merged branches from BRANCHES.
set -euo pipefail

# The open PR branches, in merge order. A merged PR's branch is removed from this list; when
# none is left, the dependency goes back to crates.io.
BRANCHES=(
    generator-spawn
    plugin-populate-dense-chunks
    generator-regional-feature-rules
    populate-batches-apart
    populate-groups-keep-targets
)
TARGET=soulgen-integration

reset=0
if [[ "${1:-}" == "--reset" ]]; then
    reset=1
    shift
fi
repo=${1:?usage: $0 [--reset] <soulshale checkout>}
cd "$repo"

if [[ -n "$(git status --porcelain)" ]]; then
    echo "$repo has uncommitted changes" >&2
    exit 1
fi
git fetch -q origin
if [[ $reset -eq 0 ]] && git rev-parse -q --verify "origin/$TARGET" >/dev/null; then
    git checkout -q -B "$TARGET" "origin/$TARGET"
else
    git checkout -q -B "$TARGET" origin/dev
fi
for branch in dev "${BRANCHES[@]}"; do
    git merge -q --no-ff --no-edit -m "Merge $branch into $TARGET" "origin/$branch"
done
if [[ $reset -eq 1 ]] && git rev-parse -q --verify "origin/$TARGET" >/dev/null; then
    git merge -q -s ours --no-edit -m "Keep the previous $TARGET head reachable" "origin/$TARGET"
fi
git push -q origin "$TARGET"
git log --oneline -1
