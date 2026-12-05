#!/usr/bin/env bash
# The test gate, in two tiers.
#
#   tools/gate.sh fast   fmt + clippy + the fast test tier (unit tests and the
#                        quick integration suites): the loop while you work.
#   tools/gate.sh full   fmt + clippy + every test, including the long
#                        end-to-end suites and the Node.js fixtures. CI runs
#                        this on Linux and Windows; run it before a pull request.
#
# Arguments after the mode go to `cargo test`, for example
#   tools/gate.sh fast -- --skip text_fit_runtime_fixtures
# Clippy always checks every target, including the full-tier suites.
set -euo pipefail

mode="${1:-}"
case "$mode" in
  fast) tier=() ;;
  full) tier=(--features full-tests) ;;
  *)
    echo "usage: tools/gate.sh fast|full [cargo test arguments]" >&2
    exit 2
    ;;
esac
shift

cd "$(dirname "$0")/.."

if [ "$mode" = full ]; then
  # The full tier runs the Node.js fixtures, and on Linux the Python tool tests:
  # fail early with a clear message instead of in the middle of the run.
  command -v node >/dev/null || { echo "gate: the full tier needs Node.js 22 (node) on PATH" >&2; exit 1; }
  if [ "$(uname -s)" = Linux ]; then
    command -v python3 >/dev/null || { echo "gate: the full tier needs python3 on Linux" >&2; exit 1; }
  fi
fi

step() {
  echo "gate($mode): $*" >&2
  "$@"
}

step cargo fmt --all --check
step cargo clippy --workspace --all-targets --features full-tests -- -D warnings
step cargo test --workspace --no-fail-fast "${tier[@]}" "$@"
