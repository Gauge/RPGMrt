#!/usr/bin/env bash
set -euo pipefail
cd -P "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu

# Setup and cleanup must refer to this checkout's test prefix, even when
# the caller is already using Wine elsewhere.
export WINEPREFIX="$PWD/target/wine-prefix"
export WINEDLLOVERRIDES='mscoree,mshtml,winemenubuilder.exe='
export WINEDEBUG="${WINEDEBUG:--all}"
unset WINEARCH
fail() {
    printf 'Windows gate: %s\n' "$*" >&2
    exit 1
}
[[ "$(realpath -m -- "$WINEPREFIX")" == "$WINEPREFIX" ]] ||
    fail "test prefix path crosses a symlink ($WINEPREFIX)"
mkdir -p "$PWD/target" "$WINEPREFIX"
exec 9>"$PWD/target/windows-gate.lock"
flock -n 9 || fail "another gate is using $WINEPREFIX"

stop_server() {
    local status=0
    timeout -k 2s 10s wineserver -k 9>&- || status=$?
    # wineserver exits with status 1 if there is no server for this prefix.
    [[ "$status" == 0 || "$status" == 1 ]] &&
        timeout -k 2s 10s wineserver -w 9>&-
}
trap 'stop_server || printf "Windows gate: could not stop the test wineserver\n" >&2' EXIT
# A timeout or Ctrl-C must still stop this prefix's wineserver: turn the
# signal into an exit so the EXIT trap runs.
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

cargo clippy --workspace --target "$target" --all-targets --features full-tests -- -D warnings 9>&-

if [[ ! -f "$WINEPREFIX/system.reg" ]]; then
    status=0
    timeout -k 5s 45s wine wineboot.exe --init 9>&- || status=$?
    case "$status" in
        0) ;;
        124|137)
            # Wine can stall installing wine.inf after writing the base prefix.
            # Stop only this prefix's server and verify setup via SCM below.
            printf 'Windows gate: wineboot timed out, checking the base prefix and NSI service\n' >&2
            stop_server || fail "could not stop wineboot for $WINEPREFIX"
            ;;
        *) fail "wineboot exited with status $status for $WINEPREFIX" ;;
    esac
fi
[[ -f "$WINEPREFIX/system.reg" && -f "$WINEPREFIX/drive_c/windows/system32/drivers/nsiproxy.sys" ]] ||
    fail "Wine did not create a usable base prefix at $WINEPREFIX"

# Keep the SCM and the driver running across separate cargo test executables.
timeout -k 2s 10s wineserver -p 9>&- || fail "could not start the test wineserver"
sc() {
    LC_ALL=C timeout -k 2s 20s wine sc.exe "$@" 9>&-
}
# Wine child services can hold stdout open after sc.exe exits. Capture the
# query in a regular file so the timeout also bounds waiting for the output.
query_log="$WINEPREFIX/nsiproxy-query.log"
status=0
sc query nsiproxy >"$query_log" 2>&1 || status=$?
state=$(<"$query_log")
case "$status" in
    0) ;;
    36)
        # Wine returns ERROR_SERVICE_DOES_NOT_EXIST (1060) modulo 256 when
        # wine.inf never reached service registration.
        sc create nsiproxy type= kernel start= demand binPath= 'C:\windows\system32\drivers\nsiproxy.sys' ||
            fail "could not register Wine's nsiproxy driver"
        ;;
    *) fail "could not query nsiproxy (status $status): $state" ;;
esac
running() {
    [[ "$1" =~ STATE[[:blank:]]*:[[:blank:]]*4[[:blank:]] ]]
}
if ! running "$state"; then
    sc start nsiproxy || fail "could not start Wine's nsiproxy driver"
    sc query nsiproxy >"$query_log" 2>&1 ||
        fail "could not verify Wine's nsiproxy driver: $(<"$query_log")"
    state=$(<"$query_log")
    running "$state" || fail "nsiproxy did not reach RUNNING: $state"
fi
printf 'Windows gate: nsiproxy is running in %s\n' "$WINEPREFIX"

# A smaller harness pool keeps the short loopback discovery deadlines
# reliable while Wine starts and schedules the test threads.
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-4}"

# Wine cannot replace a destination while a reader holds it open.
# Native Windows CI still checks Rust's FileRenameInfoEx fallback.
separator=(--)
for arg in "$@"; do
    if [[ "$arg" == -- ]]; then
        separator=()
        break
    fi
done
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --workspace --target "$target" --features full-tests \
    "$@" "${separator[@]}" --skip game_store::tests::atomic_snapshots_can_replace_a_file_held_open_for_reading 9>&-
