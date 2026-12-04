#!/usr/bin/env bash
# Clean-system check: run RPGMrt's system check and a CLI launch in a
# container that has no Steam, Proton, gamescope, Bubblewrap or display, then
# in one whose home holds a Flatpak Steam layout with a recording Proton.
#
#   tools/clean-system-check.sh [--binary PATH] [--image IMAGE]
#
# Needs podman. The default image is Fedora minimal; the binary is the debug
# build from this checkout (built if missing). Nothing on the host is touched
# outside a temporary folder; the containers have no network.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
binary="$root/target/debug/rpgmrt"
image="registry.fedoraproject.org/fedora-minimal:latest"
while [[ $# -gt 0 ]]; do
    case $1 in
        --binary) binary=$2; shift 2 ;;
        --image) image=$2; shift 2 ;;
        *) echo "unknown option $1" >&2; exit 2 ;;
    esac
done
command -v podman >/dev/null || { echo "podman is required" >&2; exit 2; }
if [[ ! -x $binary ]]; then
    (cd "$root" && cargo build --bin rpgmrt)
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/rpgmrt-clean-system.XXXXXX")
trap 'rm -rf "$work"' EXIT
install -m 755 "$binary" "$work/rpgmrt"

# A synthetic Windows-build MZ game (G5: no real game content).
game="$work/game/Fixture"
mkdir -p "$game/js" "$game/data"
echo '// core' >"$game/js/rmmz_core.js"
echo '{}' >"$game/data/System.json"
echo 'MZ stub' >"$game/Game.exe"

run() { # name, home setup script
    local name=$1 setup=$2
    echo "== $name"
    podman run --rm --network none --userns keep-id \
        -e HOME=/home/tester -e RPGMRT_HOME=/home/tester/rpgmrt \
        -e PATH=/usr/local/bin:/usr/bin -e DISPLAY= -e WAYLAND_DISPLAY= \
        -v "$work/rpgmrt:/usr/local/bin/rpgmrt:ro,z" \
        -v "$work/game:/games:ro,z" \
        --tmpfs /home/tester:rw,exec,mode=1777 \
        "$image" sh -c "
            set -u
            mkdir -p \$RPGMRT_HOME
            echo '{\"source_language\":\"Japanese\",\"target_language\":\"English\",\"gamescope\":true}' >\$RPGMRT_HOME/config.json
            $setup
            echo '-- rpgmrt system-check'
            rpgmrt system-check
            echo '-- rpgmrt inject'
            rpgmrt inject /games/Fixture --target English >/dev/null || exit 3
            echo '-- rpgmrt launch'
            rpgmrt launch /games/Fixture; echo \"exit \$?\"
            if [ -f /home/tester/proton-record ]; then echo '-- proton was called with:'; cat /home/tester/proton-record; fi
        " 2>&1 | tee "$work/$name.log"
}

fail=0
expect() { # log, pattern, description
    if grep -qF -- "$2" "$work/$1.log"; then
        echo "PASS $1: $3"
    else
        echo "FAIL $1: $3 (no '$2')"
        fail=1
    fi
}
refuse() {
    if grep -qF -- "$2" "$work/$1.log"; then
        echo "FAIL $1: $3 ('$2' present)"
        fail=1
    else
        echo "PASS $1: $3"
    fi
}

run bare ":"
expect bare "[missing] Proton isn't installed" "Proton reported missing"
expect bare "[missing] Gamescope isn't installed" "gamescope reported missing"
expect bare "[missing] Bubblewrap isn't installed" "Bubblewrap reported missing"
expect bare "[missing] No X11 display" "display reported missing"
expect bare "Install guide: docs/install-guide.md#proton" "guide link"
expect bare "Proton isn't installed. Install Steam with Proton, or GE-Proton" "launch gives the plain reason"
refuse bare "--proton" "no CLI-style Proton advice"
refuse bare "gamescope is required" "gamescope setting does not fail the launch"

# Flatpak Steam's data folder with a Proton whose `proton` script records
# its arguments instead of running Wine. A real Flatpak Steam needs flatpak,
# network and a Steam sign-in to fetch Proton, so the layout is simulated.
flatpak_setup='
    proton="$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Proton 10.0"
    mkdir -p "$proton"
    printf "#!/bin/sh\necho \"\$@\" >\$HOME/proton-record\n" >"$proton/proton"
    chmod +x "$proton/proton"
'
run flatpak "$flatpak_setup"
expect flatpak "[ok] Proton 10.0" "Flatpak Steam Proton found"
expect flatpak "Started without Gamescope" "gamescope setting falls back with a notice"
expect flatpak "-- proton was called with:" "launch reached Proton"
expect flatpak "Game.exe" "Proton ran the game"

exit $fail
