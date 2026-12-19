#!/usr/bin/env bash
# The local check of SoulGen (no CI): formatting, file length, clippy with every warning as an
# error, and the tests. Runs in a minute or two on a warm build folder.
set -euo pipefail
cd "$(dirname "$0")/.."

status=0
step() {
    echo "== $*"
    "$@" || status=1
}

step cargo fmt --all --check

# Small units (docs/CODE_GUIDELINES.md): no source file over 1000 lines.
long=$(git ls-files '*.rs' | xargs -r wc -l | awk '$2 != "total" && $1 > 1000 { print }')
if [[ -n "$long" ]]; then
    echo "== files over 1000 lines:"
    echo "$long"
    status=1
fi

step cargo clippy --workspace --all-targets --locked -- -D warnings
step cargo test --workspace --locked --quiet

exit "$status"
