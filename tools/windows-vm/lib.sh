# Shared settings for the Windows 11 test VM scripts. Source, don't run.
# shellcheck shell=bash
set -euo pipefail

TOOLS_DIR=$(cd -P "$(dirname "${BASH_SOURCE[0]}")" && pwd)
VM_ROOT=${RPGMRT_WINVM_ROOT:-$HOME/vm}
VM_DIR=${RPGMRT_WINVM_DIR:-$VM_ROOT/rpgmrt-win11}

# Inputs (downloaded into $VM_ROOT, never into the repo).
WIN_ISO_URL='https://software-static.download.prss.microsoft.com/dbazure/888969d5-f34g-4e03-ac9d-1f9786c66749/26100.1742.240906-0331.ge_release_svc_refresh_CLIENT_LTSC_EVAL_x64FRE_en-us.iso'
WIN_ISO_PAGE='https://www.microsoft.com/en-us/evalcenter/download-windows-11-enterprise'
WIN_ISO=$VM_ROOT/win11-eval.iso
WIN_ISO_SHA256=${RPGMRT_WINVM_ISO_SHA256:-67cec5865eaa037a72ddc633a717a10a2bed50778862267223ddb9c60ef5da68}
VIRTIO_URL='https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/stable-virtio/virtio-win.iso'
VIRTIO_ISO=$VM_ROOT/virtio-win.iso
SSH_MSI_URL='https://github.com/PowerShell/Win32-OpenSSH/releases/download/10.0.0.0p2-Preview/OpenSSH-Win64-v10.0.0.0.msi'
SSH_MSI=$VM_ROOT/OpenSSH-Win64-v10.0.0.0.msi
SSH_MSI_SHA256=ddec9c53864280759cf9f74791cefd387100e3946aa849a1c138a4ed1b96b7d9

# Hardware.
VM_RAM=${RPGMRT_WINVM_RAM:-8G}
VM_CPUS=${RPGMRT_WINVM_CPUS:-8}
VM_DISK_SIZE=64G
OVMF_CODE=/usr/share/edk2/ovmf/OVMF_CODE_4M.secboot.qcow2
OVMF_VARS_TEMPLATE=/usr/share/edk2/ovmf/OVMF_VARS_4M.secboot.qcow2

# Guest account (local, test-only VM on a host-only network).
# THROWAWAY PASSWORD: it only guards a disposable test VM whose SSH and VNC
# listen on 127.0.0.1. It is also set in autounattend.xml and setup.ps1.
# Never reuse it, and never give this VM a bridged network.
VM_USER=tester
VM_PASSWORD='Rpgmrt-test-1'

# Host-side ports, all bound to 127.0.0.1.
SSH_PORT=${RPGMRT_WINVM_SSH_PORT:-22322}
VNC_DISPLAY=${RPGMRT_WINVM_VNC:-51}   # 127.0.0.1:5951
# The guest reaches host services only through these guestfwd addresses.
FAKE_LLM_GUEST=10.0.2.100:8080
FAKE_LLM_HOST=${RPGMRT_WINVM_FAKE_LLM:-127.0.0.1:18081}

DISK=$VM_DIR/disk.qcow2
DISK2=$VM_DIR/disk2.qcow2   # optional second volume (start --second-disk)
VARS=$VM_DIR/OVMF_VARS.qcow2
TPM_DIR=$VM_DIR/tpm
CLEAN_DIR=$VM_DIR/clean      # vars + TPM state saved with the 'clean' snapshot
QMP_SOCK=$VM_DIR/qmp.sock
TPM_SOCK=$VM_DIR/swtpm.sock
PIDFILE=$VM_DIR/qemu.pid
TPM_PIDFILE=$VM_DIR/swtpm.pid
SSH_KEY=$VM_DIR/id_ed25519
SERIAL_LOG=$VM_DIR/serial.log

die() { printf 'windows-vm: %s\n' "$*" >&2; exit 1; }
note() { printf 'windows-vm: %s\n' "$*" >&2; }

vm_running() {
    [[ -f $PIDFILE ]] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null
}

qmp() { python3 -I "$TOOLS_DIR/qmp.py" "$QMP_SOCK" "$@"; }

ssh_common=(-i "$SSH_KEY" -o StrictHostKeyChecking=no
    -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5
    -o BatchMode=yes -o ServerAliveInterval=15)
ssh_opts=("${ssh_common[@]}" -p "$SSH_PORT")
scp_opts=("${ssh_common[@]}" -P "$SSH_PORT")

vm_ssh() { ssh "${ssh_opts[@]}" "$VM_USER@127.0.0.1" "$@"; }

wait_ssh() {
    local deadline=$((SECONDS + ${1:-600}))
    while ((SECONDS < deadline)); do
        vm_running || die "the VM exited while waiting for SSH"
        if vm_ssh 'echo ok' 2>/dev/null | grep -q ok; then return 0; fi
        sleep 5
    done
    die "SSH did not come up in time"
}

# Manufacture the TPM once (EK and platform certificates, like libvirt does).
# Without them Windows Setup hard-blocks on TpmVersion. The local CA lives
# in the VM folder so nothing is written to the user's ~/.config.
# Fedora's crypto policy disables SHA-1 signatures, and the Windows TPM
# driver then fails to start (Code 10, 0xC0000186) and Setup sees no TPM.
# swtpm gets a minimal OpenSSL config of its own instead of the system one.
swtpm_env() {
    printf '%s\n' 'openssl_conf = openssl_init' '[openssl_init]' 'alg_section = evp_properties' \
        '[evp_properties]' 'rh-allow-sha1-signatures = yes' >"$VM_DIR/swtpm-openssl.cnf"
    env OPENSSL_CONF="$VM_DIR/swtpm-openssl.cnf" "$@"
}

provision_tpm() {
    local ca=$VM_DIR/swtpm-localca
    [[ -f $TPM_DIR/tpm2-00.permall ]] && return
    mkdir -p "$TPM_DIR" "$ca"
    cat >"$VM_DIR/swtpm_setup.conf" <<CONF
create_certs_tool = /usr/bin/swtpm_localca
create_certs_tool_config = $VM_DIR/swtpm-localca.conf
create_certs_tool_options = $VM_DIR/swtpm-localca.options
active_pcr_banks = sha256
CONF
    cat >"$VM_DIR/swtpm-localca.conf" <<CONF
statedir = $ca
signingkey = $ca/signkey.pem
issuercert = $ca/issuercert.pem
certserial = $ca/certserial
CONF
    printf -- '--platform-manufacturer RPGMrt\n--platform-version 2.1\n--platform-model QEMU\n' \
        >"$VM_DIR/swtpm-localca.options"
    swtpm_env swtpm_setup --tpm2 --tpmstate "$TPM_DIR" --config "$VM_DIR/swtpm_setup.conf" \
        --create-ek-cert --create-platform-cert --lock-nvram --overwrite \
        --logfile "$VM_DIR/swtpm_setup.log" >/dev/null || die "swtpm_setup failed (see $VM_DIR/swtpm_setup.log)"
}

start_tpm() {
    provision_tpm
    if [[ -f $TPM_PIDFILE ]] && kill -0 "$(cat "$TPM_PIDFILE")" 2>/dev/null; then return; fi
    rm -f "$TPM_SOCK"
    swtpm_env swtpm socket --tpm2 --tpmstate dir="$TPM_DIR" \
        --ctrl type=unixio,path="$TPM_SOCK" --pid file="$TPM_PIDFILE" \
        --log file="$VM_DIR/swtpm.log" --terminate --daemon 8>&-
    for _ in $(seq 50); do [[ -S $TPM_SOCK ]] && return; sleep 0.1; done
    die "swtpm did not start"
}

# start_qemu NETMODE [extra qemu args...]
#   NETMODE: hostonly (restrict=on, SSH + fake LLM forwards only) or internet
start_qemu() {
    local netmode=$1; shift
    local net="user,id=n0,hostfwd=tcp:127.0.0.1:$SSH_PORT-:22"
    if [[ $netmode == hostonly ]]; then
        # guestfwd "cmd:" starts one relay per guest connection; "tcp:" would
        # serve only the first connection for the whole VM run.
        net+=",restrict=on,guestfwd=tcp:$FAKE_LLM_GUEST-cmd:socat - TCP:$FAKE_LLM_HOST"
    fi
    start_tpm
    rm -f "$QMP_SOCK"
    qemu-system-x86_64 \
        -name rpgmrt-win11 -enable-kvm \
        -machine q35,smm=on,hpet=off -global driver=cfi.pflash01,property=secure,value=on \
        -cpu host,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff,hv_time,hv_vpindex,hv_synic,hv_stimer \
        -smp "$VM_CPUS" -m "$VM_RAM" \
        -drive if=pflash,format=qcow2,unit=0,readonly=on,file="$OVMF_CODE" \
        -drive if=pflash,format=qcow2,unit=1,file="$VARS" \
        -chardev socket,id=chrtpm,path="$TPM_SOCK" \
        -tpmdev emulator,id=tpm0,chardev=chrtpm -device tpm-tis,tpmdev=tpm0 \
        -drive if=none,id=d0,file="$DISK",format=qcow2,cache=writeback,discard=unmap,detect-zeroes=unmap \
        -device virtio-blk-pci,drive=d0,bootindex=1 \
        -netdev "$net" -device virtio-net-pci,netdev=n0 \
        -device qemu-xhci -device usb-tablet -device usb-kbd \
        -vga none -device VGA,edid=on,xres=1920,yres=1080 -display none -vnc "127.0.0.1:$VNC_DISPLAY" \
        -rtc base=localtime \
        -qmp unix:"$QMP_SOCK",server=on,wait=off \
        -serial file:"$SERIAL_LOG" \
        -pidfile "$PIDFILE" -daemonize \
        "$@" 8>&-   # keep create's lock out of the daemon
}

stop_vm() {
    local timeout=${1:-180}
    vm_running || { rm -f "$PIDFILE"; return 0; }
    vm_ssh 'shutdown /s /t 0 /f' >/dev/null 2>&1 || qmp powerdown || true
    local deadline=$((SECONDS + timeout))
    while vm_running && ((SECONDS < deadline)); do sleep 2; done
    if vm_running; then
        note "guest did not power off in ${timeout}s, stopping QEMU"
        qmp quit || kill "$(cat "$PIDFILE")" || true
        sleep 2
    fi
    rm -f "$PIDFILE"
}
