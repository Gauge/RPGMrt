#!/usr/bin/env bash
# Fails if a file of a release contains a test tool. release.sh runs it on what it packs.
#   check-package.sh <file or folder>...
set -euo pipefail
status=0
found=$(grep -rla RPGTExplorer -- "$@") || status=$?
if ((status > 1)); then
    exit "$status"
elif [[ -n "$found" ]]; then
    printf 'A test tool must not be released:\n%s\n' "$found" >&2
    exit 1
fi
