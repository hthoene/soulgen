#!/usr/bin/env bash
# Rebuilds Soulshale's `soulgen-integration` branch: `dev` plus every open Soulshale PR branch
# SoulGen needs. SoulGen builds against it (root `Cargo.toml`) so it never waits for a merge.
# The branch is only ever extended with merges, so commits pinned in `Cargo.lock` stay
# reachable; `--reset` starts again from `dev` (needed after a PR branch was rebased).
#
# Usage: scripts/soulshale-integration.sh [--reset] <soulshale checkout>
# Afterwards: `cargo update -p soulshale-plugin` here, and drop merged branches from BRANCHES.
set -euo pipefail

# The open PR branches, in merge order. A merged PR's branch is removed from this list; when
# none is left, the dependency goes back to crates.io.
BRANCHES=(
    generator-post-processing-marks
    plugin-density-functions
    generator-feature-rules
    generator-spawn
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
if [[ $reset -eq 1 ]]; then
    git push -q --force-with-lease origin "$TARGET"
else
    git push -q origin "$TARGET"
fi
git log --oneline -1
