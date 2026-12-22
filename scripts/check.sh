#!/usr/bin/env bash
# The local check of SoulGen (no CI): formatting, file length, clippy with every warning as an
# error, and the tests. Runs in under a minute on a warm build folder. The tests run in parallel
# with cargo-nextest when it is installed (`cargo install --locked cargo-nextest`; it runs no doc
# tests, so those run in their own step), else with `cargo test`.
#
# `--changed [BASE]` (scripts/quick-check.sh) limits clippy and the tests to the packages a change
# can affect: those whose files changed since the merge base with BASE (default origin/main),
# committed or not, and every workspace package depending on them. A change to the workspace's
# build files (Cargo.toml, Cargo.lock, clippy.toml, rust-toolchain.toml, .cargo/) checks every
# package; a file outside the packages (docs, data) checks the packages whose sources name it.
# Formatting and file length always cover the whole tree. Without `--changed` everything is
# checked: the full check before landing.
set -euo pipefail
cd "$(dirname "$0")/.."

status=0
step() {
    echo "== $*"
    "$@" || status=1
}

# Prints the packages a change since the merge base with $1 can affect, one per line, `--workspace`
# for all of them; then the libraries among them (their doc tests) after a line `--doc`.
affected_packages() {
    local base files
    if ! base=$(git merge-base HEAD "$1"); then
        echo --workspace
        return
    fi
    files=$( (git diff --name-only "$base"; git ls-files --others --exclude-standard) | sort -u)
    cargo metadata --no-deps --format-version 1 --locked --offline | python3 -c '
import json, os, subprocess, sys

meta = json.load(sys.stdin)
root = meta["workspace_root"]
packages = {p["name"]: p for p in meta["packages"]}
dirs = {os.path.relpath(os.path.dirname(p["manifest_path"]), root): n for n, p in packages.items()}
build_files = {"Cargo.toml", "Cargo.lock", "clippy.toml", "rust-toolchain.toml"}

def naming(needle):
    found = subprocess.run(["git", "grep", "-l", "-F", "-e", needle, "--", *dirs],
                           capture_output=True, text=True, check=False).stdout.split()
    return {n for f in found for d, n in dirs.items() if f.startswith(d + "/")}

hit = set()
for f in sys.argv[1].split():
    if f in build_files or f.startswith(".cargo/"):
        print("--workspace")
        hit = set(packages)
        break
    owner = [n for d, n in dirs.items() if f.startswith(d + "/")]
    if owner:
        hit.update(owner)
    elif not f.startswith("scripts/"):
        hit |= naming(os.path.basename(f))
        if "/" in os.path.dirname(f):
            hit |= naming(os.path.dirname(f))
else:
    # Every workspace package depending on a hit one, also through dev-dependencies.
    while True:
        more = {n for n, p in packages.items() if n not in hit
                and any(d.get("path") and d["name"] in hit for d in p["dependencies"])}
        if not more:
            break
        hit |= more
    for n in sorted(hit):
        print(n)
print("--doc")
for n in sorted(hit):
    if any("lib" in t["kind"] for t in packages[n]["targets"]):
        print(n)
' "$files"
}

scope=(--workspace)
doc_scope=(--workspace)
if [[ ${1:-} == --changed ]]; then
    list=$(affected_packages "${2:-origin/main}")
    mapfile -t affected <<<"$list"
    scope=() doc_scope=() in_doc=0
    for p in "${affected[@]}"; do
        if [[ $p == --doc ]]; then
            in_doc=1
        elif [[ $p == --workspace ]]; then
            scope=(--workspace) doc_scope=(--workspace)
        elif ((in_doc)); then
            [[ ${doc_scope[0]:-} == --workspace ]] || doc_scope+=(-p "$p")
        else
            [[ ${scope[0]:-} == --workspace ]] || scope+=(-p "$p")
        fi
    done
    echo "== packages the change can affect: ${scope[*]:-none}"
fi

step cargo fmt --all --check

# Small units (docs/CODE_GUIDELINES.md): no source file over 1000 lines.
long=$(git ls-files '*.rs' | xargs -r wc -l | awk '$2 != "total" && $1 > 1000 { print }')
if [[ -n "$long" ]]; then
    echo "== files over 1000 lines:"
    echo "$long"
    status=1
fi

if ((${#scope[@]})); then
    step cargo clippy "${scope[@]}" --all-targets --locked -- -D warnings
    if cargo nextest --version >/dev/null 2>&1; then
        step cargo nextest run "${scope[@]}" --locked --no-fail-fast --cargo-quiet --status-level fail \
            --final-status-level slow
        if ((${#doc_scope[@]})); then
            step cargo test "${doc_scope[@]}" --doc --locked --quiet
        fi
    else
        step cargo test "${scope[@]}" --locked --quiet
    fi
fi

exit "$status"
