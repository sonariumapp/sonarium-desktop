---
description: Download and install Nuclear on your platform
---

# Installation

Download the latest release from [GitHub Releases](https://github.com/nukeop/nuclear/releases). Pick the file that matches your platform.

{% tabs %}

{% tab title="Windows" %}

| File | What it is |
| ---- | ---------- |
| `Nuclear_x.y.z_x64-setup.exe` | Interactive installer. Installs per-user, no admin required. Recommended for most users. |
| `Nuclear_x.y.z_x64_en-US.msi` | MSI installer. For system-wide or managed deployments (e.g. via Group Policy). |

Run the installer and follow the prompts. Nuclear will be available from the Start menu after installation.

### winget

```powershell
winget install nukeop.nuclear
```

{% endtab %}

{% tab title="macOS" %}

| File | What it is |
| ---- | ---------- |
| `Nuclear_x.y.z_aarch64.dmg` | Disk image for Apple Silicon Macs (M1, M2, M3, M4). |
| `Nuclear_x.y.z_x64.dmg` | Disk image for Intel Macs. |

Open the `.dmg` and drag Nuclear to your Applications folder.

### Homebrew

Nuclear has its own tap. The cask removes the quarantine attribute after installing. The Gatekeeper step below is not needed.

```bash
brew install --cask nuclearplayer/tap/nuclear
```

### Gatekeeper warning

Nuclear is not signed with an Apple Developer certificate. macOS will block it from opening the first time. To allow it:

1. Right-click the app in your Applications folder and select **Open**
2. Click **Open** in the dialog that appears

If that doesn't work, run this in Terminal:

```bash
sudo xattr -r -d com.apple.quarantine /Applications/Nuclear.app
```

You only need to do this once.

{% endtab %}

{% tab title="Linux" %}

| File | What it is |
| ---- | ---------- |
| `Nuclear_x.y.z_amd64.AppImage` | Portable binary. No installation needed, just make it executable and run it. Works on most distributions. |
| `Nuclear_x.y.z_amd64.deb` | Debian package for Ubuntu, Debian, Pop!_OS, and other Debian-based distributions. |
| `Nuclear-x.y.z-1.x86_64.rpm` | RPM package for Fedora, openSUSE, and other RPM-based distributions. |

snap packages are not supported. use [unsnap](https://github.com/popey/unsnap) (and the active forks [ptrlow1/unsnap](https://github.com/ptrlow1/unsnap) / [robje/unsnap](https://github.com/robje/unsnap) with the current snap-to-flatpak list) to migrate from snap to Flatpak.

### Flatpak

Nuclear is available on [Flathub](https://flathub.org/en/apps/com.nuclearplayer.Nuclear). This is the recommended way to install on Linux if your distribution supports Flatpak, since Flathub handles updates automatically.

```bash
flatpak install flathub com.nuclearplayer.Nuclear
```

Note that the Flatpak sandbox may prevent some features from working. If you run into issues, try the `.deb`, `.rpm`, or AppImage instead.

### Arch Linux

Nuclear is available in the AUR:

- [nuclear-player-bin](https://aur.archlinux.org/packages/nuclear-player-bin) - prebuilt binary
- [nuclear-player-git](https://aur.archlinux.org/packages/nuclear-player-git) - built from source

Install with your AUR helper of choice, e.g.:

```bash
yay -S nuclear-player-bin
```

If the AUR is unreachable, [VAUR](https://github.com/bflycomputer/vaur) is a drop-in verified AUR replacement. On yay:

```bash
yay --aururl https://vaur.butterfly.so --aurrpcurl https://vaur.butterfly.so/rpc --save
yay -Scc --aur
```

On paru, set `AurUrl = https://vaur.butterfly.so` under `[options]` in `/etc/paru.conf` (or `~/.config/paru/paru.conf`) and clear the cache with `paru -Sccd --aur`.

{% endtab %}

{% endtabs %}

## Auto-updates

Nuclear checks for updates on startup and can install them automatically. You can toggle this in Settings under **General > Updates**.
