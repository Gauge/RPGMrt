# Install guide

RPGMrt checks this PC for the software it uses when it starts, and again when
you press **Check again** (Settings → System check). This guide explains how
to install each item. Translating needs none of them: everything here is for
playing games, running diagnostics and running local models.

RPGMrt shows this guide itself, so it works offline. The same file is
`install-guide.md` in the release download, next to the program.

- Linux: [Proton](#proton), [Gamescope](#gamescope), [Bubblewrap](#bubblewrap), [Display](#display)
- Windows: [Extracting the zip](#extracting-the-zip), [SmartScreen](#smartscreen), [Smart App Control](#smart-app-control), [Visual C++ runtime](#visual-c-runtime), [GPU drivers](#gpu-drivers), [Defender](#defender)
- Both: [Disk space](#disk-space)

## Proton

Linux only. Proton runs Windows builds of games. Without it, RPGMrt can still
translate them but can't play them or run diagnostics. Games with a native
Linux build (an executable `nw` and `Game.desktop`) don't need Proton.

Proton comes with Steam. RPGMrt finds it automatically in
`~/.steam/steam`, `~/.local/share/Steam` and Flatpak Steam, including every
Steam library folder and `compatibilitytools.d` (where GE-Proton goes).

### Steam from your distribution

**Fedora**

1. Enable RPM Fusion (free and nonfree):
   `sudo dnf install https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm`
2. Install Steam: `sudo dnf install steam`
3. Continue with [Install Proton in Steam](#install-proton-in-steam).

**Ubuntu**

1. Enable the multiverse component: `sudo add-apt-repository multiverse`
2. Install Steam: `sudo apt update && sudo apt install steam-installer`
3. Start **Steam** from the menu once so it finishes installing.
4. Continue with [Install Proton in Steam](#install-proton-in-steam).

**Debian**

1. Add `contrib non-free` to your `deb` lines in `/etc/apt/sources.list`
   (Debian 12 and later also keep `non-free-firmware`).
2. Enable 32-bit packages: `sudo dpkg --add-architecture i386`
3. Install Steam: `sudo apt update && sudo apt install steam-installer`
4. Continue with [Install Proton in Steam](#install-proton-in-steam).

**Arch Linux**

1. Enable the `[multilib]` section in `/etc/pacman.conf` (remove the `#`
   in front of `[multilib]` and the `Include` line under it).
2. Install Steam: `sudo pacman -Syu steam`
3. Continue with [Install Proton in Steam](#install-proton-in-steam).

### Flatpak Steam

Works on any distribution with Flatpak and Flathub:

1. `flatpak install flathub com.valvesoftware.Steam`
2. Start Steam: `flatpak run com.valvesoftware.Steam`
3. Continue with [Install Proton in Steam](#install-proton-in-steam).

### Install Proton in Steam

1. Start Steam and sign in.
2. Open **Library**. In the filter next to the search box, tick **Tools**.
3. Search for **Proton**, choose the newest numbered version (for example
   **Proton 10.0**) and press **Install**.
4. In RPGMrt, press **Check again**.

### GE-Proton (ProtonUp-Qt)

GE-Proton is a community build of Proton. RPGMrt uses it like Valve's, and it
also works for diagnostics with an older Bubblewrap.

1. Install Steam (native or Flatpak) as above and start it once.
2. Install ProtonUp-Qt: `flatpak install flathub net.davidotek.pupgui2`
3. Start **ProtonUp-Qt**, choose your Steam install at the top, press
   **Add version**, choose **GE-Proton** and the newest version, then
   **Install**.
4. In RPGMrt, press **Check again**. **Settings → Playing games → Proton**
   lists it; **Newest installed** picks the newest stable build.

## Gamescope

Linux only, and optional. Gamescope is needed only if you turn on
**Settings → Playing games → Gamescope**, and for diagnostics that run without
a window. Without it, games open in a normal window and diagnostics open a
visible game window (they need an [X11 display](#display) for that).

RPGMrt looks for `gamescope` on your `PATH`, so install your distribution's
package (a Flatpak gamescope is not on `PATH`):

- **Fedora:** `sudo dnf install gamescope`
- **Ubuntu 24.04 or newer:** `sudo apt install gamescope`
- **Debian 13 or newer:** `sudo apt install gamescope`
- **Arch Linux:** `sudo pacman -S gamescope`

Check it with `gamescope --version`, then press **Check again**.

## Bubblewrap

Linux only. Run Diagnostics starts the game inside Bubblewrap (`bwrap`) so it
can't touch your files or the network. Without it, Run Diagnostics is
unavailable; playing and translating still work.

- **Fedora:** `sudo dnf install bubblewrap`
- **Ubuntu / Debian:** `sudo apt install bubblewrap`
- **Arch Linux:** `sudo pacman -S bubblewrap`

Check the version with `bwrap --version`. Version 0.9 or newer is needed to
run diagnostics with Valve's Proton, which RPGMrt keeps read-only with an
overlay. With an older Bubblewrap (for example Debian 12 ships 0.8), use a
[GE-Proton](#ge-proton-protonup-qt) build for diagnostics instead, or update
your distribution.

## Display

Linux only. Diagnostics without [Gamescope](#gamescope) open a visible game
window, which needs an X11 display: either an X11 session or a Wayland
session with Xwayland. GNOME and KDE Plasma run Xwayland by default.

To fix "No X11 display":

1. Install [Gamescope](#gamescope), which runs diagnostics without a window, or
2. Sign in to an X11 session (choose it on the login screen), or enable
   Xwayland in your Wayland compositor's settings.

Press **Check again** afterwards.

## Extracting the zip

Windows only.

1. Right-click the downloaded `.zip` and choose **Extract All…**.
2. Pick a folder you can write to, for example `Documents\RPGMrt`. Avoid
   `Program Files`.
3. Open the extracted folder and start `rpgmrt.exe`. Don't run it from inside
   the zip: Windows then starts it from a temporary folder.
4. For the command line, open a terminal in that folder and type `rpgmrt`
   (`.\rpgmrt` in PowerShell). That runs `rpgmrt.com`, the console launcher
   beside `rpgmrt.exe`: it waits for the command and returns its exit code.

Keep `rpgmrt-ct2.exe` beside `rpgmrt.exe` to use the quickmt Japanese → English
CPU model. The app downloads the model from the Translator page after you accept
its licence.

RPGMrt keeps its data (translations, working copies, models) in
`%LOCALAPPDATA%\RPGMrt`, not in the folder you extracted (see
[Platforms](platforms.md#data-folder)).

## SmartScreen

Windows only. RPGMrt isn't signed with a paid certificate, so the first start
may show **"Windows protected your PC"**.

1. Click **More info**.
2. Check that the app is `rpgmrt.exe`, then click **Run anyway**.

Windows remembers the choice for this copy of the program.

## Smart App Control

Windows 11 only. RPGMrt isn't signed with a paid certificate, so if Smart App
Control is on, starting `rpgmrt.exe` may show **"Smart App Control blocked an
app that may be unsafe"** with no **Run anyway** option.

Microsoft's [Smart App Control FAQ](https://support.microsoft.com/en-us/topic/what-is-smart-app-control-285ea03d-fa88-4d56-882e-6698afdb7003)
says you can't allow a single app through. To run a blocked app, you have to
turn Smart App Control off:

1. Open **Windows Security → App & browser control → Smart App Control settings**.
2. Set **Smart App Control** to **Off**.

This lowers protection for every app on the PC, so you may prefer to leave it
on. With recent Windows updates you can turn it back on in the same place. On
some PCs that still means resetting or reinstalling Windows.

## Visual C++ runtime

Windows only. Self Host runs local models with llama.cpp, which needs the
Microsoft Visual C++ runtime (`vcruntime140.dll`, `vcruntime140_1.dll` and
`msvcp140.dll`). RPGMrt installs these three files beside llama.cpp when it
sets up Self Host, so normally there is nothing to do. This section is the
fallback for when that doesn't work: the PC has no internet, the download
failed or didn't match its checksum, or antivirus removed the files. If
Windows already has the runtime, Self Host uses that copy. Otherwise RPGMrt
says "The model server needs the Microsoft Visual C++ Redistributable (x64)."
Local and External connections still work.

1. Download the **x64** installer from Microsoft:
   `https://aka.ms/vc14/vc_redist.x64.exe`
   (Microsoft's permalink for the latest supported x64 version, listed on its
   "Latest supported Visual C++ Redistributable downloads" page). RPGMrt's
   **Download it from Microsoft** button opens the same link.
   Or, in a terminal: `winget install Microsoft.VCRedist.2015+.x64`
2. Run it and click **Install**. Windows asks for administrator approval.
3. In RPGMrt, press **Check again**. Self Host setup carries on.

### Offline: install the Microsoft Visual C++ Redistributable

For a PC without internet:

1. On another PC, download `https://aka.ms/vc14/vc_redist.x64.exe`.
   The file is named `vc_redist.x64.exe`.
2. Copy it to this PC (a USB stick works).
3. Run it here and click **Install**. It installs without internet, and needs
   administrator approval.
4. In RPGMrt, press **Check again**.

## GPU drivers

Windows. Self Host uses the graphics card through CUDA (NVIDIA) or Vulkan
(NVIDIA, AMD, Intel). If neither is found, it translates on the CPU, which
works but is slower. Install the current driver from your GPU maker:

- **NVIDIA:** the NVIDIA app or the GeForce / Studio driver from nvidia.com.
- **AMD:** AMD Software: Adrenalin Edition from amd.com.
- **Intel:** the Intel Arc & Iris Xe Graphics driver from intel.com.

Vulkan comes with these drivers. Restart RPGMrt afterwards; **Translator →
Self Host** shows the device it will use.

## Defender

Windows only. The first time Self Host starts a model, two things may appear:

- **Windows Defender Firewall** may ask whether `llama-server.exe` may
  communicate. The server only listens on this PC (127.0.0.1); choose
  **Allow** for private networks.
- **Microsoft Defender Antivirus** occasionally flags new llama.cpp builds.
  If Self Host reports that the runtime is missing after a download, open
  **Windows Security → Virus & threat protection → Protection history**,
  select the `llama-server.exe` entry, and choose **Actions → Allow on
  device**. Then start the model again.

## Disk space

Both platforms. RPGMrt warns when the drive that holds its data folder has
less than 5 GB free. A model download can be several GB, and so can a working
copy of a large game, so either may fail when space runs out.

- The data folder is `~/.rpg-translator` on Linux and `%LOCALAPPDATA%\RPGMrt` on
  Windows (**Settings → RPGMrt data → Open** shows it and its size).
- Free space on that drive, or remove models you no longer use
  (**Translator → Self Host**).
- Press **Check again** afterwards.
