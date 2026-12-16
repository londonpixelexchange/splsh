#!/bin/sh
# Quick checks that a built splsh binary works.
set -eu
binary=$1
test "$("$binary" --version)" = "splsh $VERSION"
"$binary" --help | grep -F -- --no-status >/dev/null
# without a terminal it must say so and stop, not hang
set +e
message=$("$binary" </dev/null 2>&1)
status=$?
set -e
test "$status" -eq 1
test "$message" = "splsh needs a terminal"
echo "smoke test passed: $("$binary" --version)"
