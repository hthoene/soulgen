#!/usr/bin/env bash
# The quick check before pushing: scripts/check.sh limited to the packages the change can affect
# (see there). Optional argument: the base to compare with (default origin/main).
exec "$(dirname "$0")/check.sh" --changed "$@"
