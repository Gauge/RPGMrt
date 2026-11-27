# Windows 11 test VM

A reproducible Windows 11 VM for smoke-testing Windows builds by hand.
It runs on the Linux desktop with plain QEMU/KVM; libvirt is not used.

| | |
|---|---|
| Image | Windows 11 Enterprise LTSC 2024 **Evaluation**, build 26100.1742, en-US. The Evaluation Center now offers only the LTSC evaluation for Windows 11 Enterprise. |
| ISO | `https://software-static.download.prss.microsoft.com/dbazure/888969d5-f34g-4e03-ac9d-1f9786c66749/26100.1742.240906-0331.ge_release_svc_refresh_CLIENT_LTSC_EVAL_x64FRE_en-us.iso` (from the Evaluation Center's en-US link `go.microsoft.com/fwlink/?linkid=2289029`) |
| ISO SHA-256 | `67cec5865eaa037a72ddc633a717a10a2bed50778862267223ddb9c60ef5da68` (5 112 850 432 bytes; pinned in `lib.sh`) |
| Hardware | q35, UEFI with Secure Boot (Fedora `OVMF_CODE_4M.secboot.qcow2`, Microsoft keys enrolled), TPM 2.0 (swtpm, TIS), 8 vCPUs, 8 GB RAM, virtio-blk 64 GB qcow2 (thin), virtio-net, std VGA at 1920×1080, no GPU |
| Account | local `tester` / `Rpgmrt-test-1`, administrator, auto-logon; no Microsoft account |
| Telemetry | `AllowTelemetry=0` (Security level, Enterprise only), DiagTrack disabled, no consumer features, no automatic updates |
| Defender, SmartScreen | defaults, untouched; signatures are the ISO's (2023-12) because the VM is offline |
| Network | host-only: QEMU user networking with `restrict=on`. The host reaches the guest's SSH at `127.0.0.1:22322` and VNC at `127.0.0.1:5951`; the guest reaches only the fake LLM at `10.0.2.100:8080` (forwarded to the host's `127.0.0.1:18081`). Internet only during `create` (install and activation) and with `start --internet`. |
| Files | under `~/vm/` (`RPGMRT_WINVM_ROOT`): the ISOs, the OpenSSH MSI and the VM folder `~/vm/rpgmrt-win11/` (`RPGMRT_WINVM_DIR`). Nothing is written to the repository or `~/.config`. |
| Licence | 90-day evaluation from activation (`slmgr /xpr` prints the date; the first build expires 2027-02-24). After that, rebuild with `create --force`. |

Only RPGMrt builds and sample games from the local sample library
(`RPGMRT_SAMPLES`) go into the VM. Never copy a personal game library into it.

## Commands

Host needs: `qemu-system-x86_64`, `qemu-img`, `swtpm`, `swtpm_setup`,
`swtpm_localca`, `genisoimage`, `socat`, `curl`, `ssh`/`scp`, Python 3, and
`edk2-ovmf`. `/dev/kvm` must be writable.

| Command | Does |
|---|---|
| `create [--force]` | Downloads and checks the inputs, installs Windows unattended (`autounattend.xml`), runs `setup.ps1` on first logon (virtio drivers, OpenSSH server with a generated key, power and logon settings, telemetry, evaluation activation), proves setup over SSH on a host-only boot, then saves the `clean` snapshot. About 8 minutes once the ISOs are downloaded; the image is about 14 GB (64 GB virtual). Only one `create` runs at a time. |
| `start [--internet] [--second-disk]` | Boots the VM, host-only by default, and waits for SSH. `--second-disk` attaches a blank 8 GB virtio disk (`disk2.qcow2` in the VM folder, created on first use) for the data folder move across volumes (item 3b); format it in the guest as `D:`. |
| `stop` | Shuts Windows down (QEMU quit after a timeout). |
| `reset-to-clean` | Stops the VM, restores the disk, UEFI variables and TPM state to `clean`, and deletes the second disk. |
| `copy-in SRC... GUEST_DIR` | `scp` into the guest, e.g. `copy-in build.zip C:/Users/tester/Downloads`. |
| `copy-out GUEST_PATH HOST_DIR` | `scp` from the guest. |
| `run 'POWERSHELL'` | Runs a command in the guest over SSH (session 0, no desktop). |
| `run --gui EXE [ARGS]` | Starts a program on tester's visible desktop through a one-shot scheduled task. |
| `screenshot FILE.png` | Saves the guest screen (QMP `screendump`). |
| `input click X Y` / `input type TEXT` / `input sendkey KEYS` | Drives mouse and keyboard in guest pixels (QMP). |
| `fake-llm.py [HOST:PORT]` | The fake OpenAI-compatible translator; run it on the host before translating. |
| `smoke/stage [--mesa] [ZIP] [GAME_DIR...]` | Stages a smoke run: the release ZIP with a web mark, Explorer extraction, the sample games (the `GAME_DIR` arguments, or the folders listed one per line in `RPGMRT_SMOKE_GAMES`; relative folders are taken inside `RPGMRT_SAMPLES`), offline Self Host files; `--mesa` adds Mesa software OpenGL for older builds that only opened on OpenGL. |
| `smoke/*.ps1` | Scripted checklist items, run in the guest (see the checklist). |
| `smoke/launcher-stub.c` | A `Game.exe` that starts `GameMain.exe` with its arguments and exits, for item 5b; build it with `x86_64-w64-mingw32-gcc -O2 -municode`. |

## Notes from building it

- **TPM:** Windows Setup hard-blocks ("This PC doesn't currently meet Windows
  11 system requirements", `TpmVersion` 0) with Fedora's 2 MB
  `OVMF_CODE.secboot.fd`: the device is in ACPI but its driver fails to
  start (Code 10, `0xC0000186`). The 4 MB build works. The TPM is
  manufactured once with `swtpm_setup` (EK and platform certificates), with
  its local CA in the VM folder, and swtpm gets its own OpenSSL config
  allowing SHA-1 signatures, which Fedora's crypto policy disables.
- **Activation:** the 2024 evaluation media report "grace time expired"
  (`0xC004F009`) right after install until activated online; `setup.ps1`
  runs `slmgr /ato` while the install network is up.
- **Fake LLM forward:** `guestfwd=…-tcp:` serves only the first guest
  connection per VM run; `-cmd:socat` starts one relay per connection.
- **Display:** egui's minimum window (1280×800) doesn't fit a 1280×800
  screen with the taskbar; the VGA device advertises 1920×1080 by EDID.
- **No OpenGL 2:** the Microsoft Basic Display Adapter offers OpenGL 1.1
  only. Current builds of `rpgmrt.exe` open on Direct3D 12 through WARP
  here. Older builds couldn't open their window;
  for them, `smoke/stage --mesa` puts Mesa's `opengl32.dll` and
  `libgallium_wgl.dll` (mesa-dist-win 26.3.1, SHA-256 in `smoke/stage`)
  beside `rpgmrt.exe` with `GALLIUM_DRIVER=softpipe`. The `llvmpipe`
  driver exits with `0x80070057` in this VM.
- **Games:** NW.js in this VM has no WebGL, so RPG Maker MZ games show
  "Failed to initialize graphics" even when started directly. MV games
  fall back to canvas and run. Use an MV sample for Play, Auto fix and
  Diagnostics items.
- **Clicks:** egui under software GL can miss a 50 ms press; `input click`
  holds for 150 ms. Dialogs re-centre as they resize, so take a fresh
  screenshot before each click.
