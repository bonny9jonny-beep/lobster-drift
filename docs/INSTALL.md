# Installing Lobster Drift

Short version in the [README](../README.md#install). Everything else is here.

## Quick Start

**Minimal install** (core components only, no pipewire/ffmpeg):

```bash
git clone https://github.com/bonny9jonny-beep/lobster-drift.git && cd lobster-drift
./deploy/install.sh
systemctl --user enable --now lobsterd
```

**Full install** (all components including recording, video wallpaper, phone sync):

```bash
./deploy/install.sh --full
```

> **Note:** Video wallpapers, screen recording and screen sharing require `pipewire` and `ffmpeg`.
> Install them with your package manager (e.g. `sudo pacman -S pipewire ffmpeg`) or use `--full`.

**Build without heavy dependencies:**

```bash
cargo build --release --no-default-features
```

## Requirements

- **Rust** 1.88 or newer.
- **Libraries**: wayland-client, xkbcommon, cairo, pango/pangocairo, gdk-pixbuf, GTK 3 (`gdk`), PAM, FFmpeg
  (libavcodec, libavformat, libavutil, libswscale, libswresample) and PipeWire for the recorder, and libclang at
  build time (bindings for FFmpeg and PipeWire).
- **Runtime programs and services**. Each feature needs only its own. `lobster-ctl deps` lists what is missing on
  this computer (the installer runs it at the end and offers to install it, and the setup guide's last page shows
  it). Packages are named as on Arch Linux:

| Program / service | Package | Used for |
|---|---|---|
| **Needed** | | |
| `wpctl` | `wireplumber` | Volume and microphone, the sound OSD |
| `pw-dump` | `pipewire` | Per-app mixer, Sound page, privacy indicator |
| `xdg-open` | `xdg-utils` | Opening files, folders and links |
| `gsettings` | `glib2` | Following the icon theme |
| `fc-list` | `fontconfig` | Font lists in Settings |
| xdg-desktop-portal | `xdg-desktop-portal` | Screen sharing, screenshots for apps, folder pickers |
| **Recommended** | | |
| `matugen` | `matugen-bin` (AUR) | Palette from the wallpaper |
| NetworkManager | `networkmanager` | Wi-Fi, Ethernet and VPN pages |
| BlueZ | `bluez bluez-utils` | Bluetooth page (when the computer has Bluetooth) |
| UPower | `upower` | Battery levels and low battery warnings |
| power-profiles-daemon | `power-profiles-daemon` | Power profiles, game mode |
| UDisks2 | `udisks2` | Mounting and ejecting USB drives |
| Secret Service | `gnome-keyring` | Calendar addresses in the keyring (and app passwords); not needed once Lobster Drift's own keyring is on (Settings > System) |
| `pkexec` | `polkit` | Changes that need your password (Lobster Drift is the polkit agent) |
| `ffmpeg` | `ffmpeg` | Trimming recordings, GIFs, joining downloaded videos |
| `curl` | `curl` | Weather, online calendars, sunset times, new release notifications |
| `pactl` | `libpulse` | Choosing sound devices and ports |
| `brightnessctl` | `brightnessctl` | Screen brightness (laptops) |
| **Optional** | | |
| `ddcutil` | `ddcutil` | Brightness of external monitors |
| `tesseract` | `tesseract tesseract-data-eng` | Copy text from the screen |
| `wtype` | `wtype` | Typing an emoji from the emoji picker |
| `plocate` | `plocate` | Finding files in Search (`pkexec updatedb` rebuilds the index) |
| `checkupdates` | `pacman-contrib` | Counting package updates |
| obexd | `bluez-obex` | Receiving files over Bluetooth |
| `python3` | `python` | Keybind viewer, wallpaper depth (installs its own venv) |
| `greetd`, `cage` | `greetd cage` | The login screen (greeter; the installer checks them when you set it up) |
| `awww` or `swww` | | Only when chosen instead of the built-in wallpaper daemon |
| KDE Connect app on the phone | | Phone sync (open UDP 1716 and TCP 1714-1764 in the firewall) |

Clipboard (ext-data-control), media control (MPRIS, `lobster-ctl media play-pause|next|previous|stop` for media
keys), notifications and wallpaper resizing are built in; wl-clipboard, playerctl, libnotify and ImageMagick
are not needed. Also built in, each switched on in Settings: the wallpaper daemon (Wallpaper tab, replaces
awww/swww), monitor resolution, scale, rotation and adaptive sync (Display tab, replaces wlr-randr), and under
the System and Connections tabs an MPRIS bridge for MPD (mpd-mpris), the polkit agent (polkit-gnome), Wi-Fi/VPN password prompts
(nm-applet; with optional saving of VPN user names and passwords), Bluetooth file receiving (blueman) and
Network / Bluetooth tray icons (VPN, device and send-file menus). The Control Centre has a VPN page (connect,
filter, bulk import of .ovpn / WireGuard files through `nmcli`), Bluetooth devices have a Send button, and its
tiles are chosen in Settings > Notifications. Stop the program a service replaces before turning it on.

There are three ways to install. On Arch Linux and Arch-based systems (CachyOS, EndeavourOS, Manjaro once it
has caught up with Arch's FFmpeg and PipeWire), the pacman package is the simplest: nothing to compile, and
pacman brings in the libraries and keeps track of the files.

## Arch Linux: pacman package

Each [release](https://github.com/bonny9jonny-beep/lobster-drift/releases) has `lobster-shell-<version>-1-x86_64.pkg.tar.zst`,
built on an up-to-date Arch Linux by `.github/workflows/release.yml` from `deploy/arch/PKGBUILD`.

```bash
VER=0.3.2   # the release you want
curl -LO https://github.com/bonny9jonny-beep/lobster-drift/releases/download/v$VER/lobster-shell-$VER-1-x86_64.pkg.tar.zst
curl -LO https://github.com/bonny9jonny-beep/lobster-drift/releases/download/v$VER/lobster-shell-$VER-1-x86_64.pkg.tar.zst.sha256
sha256sum -c lobster-shell-$VER-1-x86_64.pkg.tar.zst.sha256
sudo pacman -U lobster-shell-$VER-1-x86_64.pkg.tar.zst
lobster-setup          # once, as your user (not root)
```

The package puts the programs in `/usr/bin`, the rest in `/usr/share/lobster`, and installs the user service,
the screen-sharing portal, the app icon, the Lobster Drift Settings launcher entry, the man page, the Pixel launcher
font, the lock screen's PAM service (`/etc/pam.d/lobster`) and the keyring's login module
(`/usr/lib/security/pam_lobster_keyring.so`) system-wide. Recommended and optional programs
from the table above are its optional dependencies (`pacman -Qi lobster-shell` lists them).

`lobster-setup` is the installer in package mode: it enables `lobsterd`, chooses the Lobster Drift portal for your desktop,
offers the battery charge limit rule and the login screen (greeter), and checks the run-time programs. It also
finds an earlier manual install in your home folder (which would run instead) and offers to remove it; your
settings stay. Compositor snippets are in `/usr/share/lobster/deploy/`.

To update, install the new release's package the same way, then `systemctl --user restart lobsterd`.

To build the package yourself: copy `deploy/arch/PKGBUILD` and `deploy/arch/lobster-shell.install` into an empty
directory and run `makepkg -si` there (it downloads the tagged sources; compiling takes a while, see below).

## Arch Linux: prebuilt archive (no root)

The same binaries for an install in your home folder (`~/.local`), like a source build: each release also has
`lobster-<version>-x86_64.tar.gz` and its `.sha256`.

```bash
VER=0.3.2   # the release you want
curl -LO https://github.com/bonny9jonny-beep/lobster-drift/releases/download/v$VER/lobster-$VER-x86_64.tar.gz
curl -LO https://github.com/bonny9jonny-beep/lobster-drift/releases/download/v$VER/lobster-$VER-x86_64.tar.gz.sha256
sha256sum -c lobster-$VER-x86_64.tar.gz.sha256
tar xzf lobster-$VER-x86_64.tar.gz
cd lobster-$VER-x86_64
./deploy/install.sh
systemctl --user enable --now lobsterd
```

To update, do the same with the new release.

The installer sees the prebuilt binaries and installs them without compiling; everything else is as below. When
a library they were built against is missing or of another version, it says which; update the system
(`sudo pacman -Syu`) or build from source. `deploy/package-release.sh` makes the same archive locally.

## Any distribution: build from source

```bash
git clone https://github.com/bonny9jonny-beep/lobster-drift.git
cd lobster
./deploy/install.sh
systemctl --user enable --now lobsterd
```

> **The build takes a while, and `lobster-ui` longest.** Release builds use link-time optimisation and a single
> code unit per crate (`[profile.release]` in `Cargo.toml`) for smaller, faster binaries. Cargo can sit on
> `lobster-ui` for several minutes with one CPU core busy: that is expected, it has not frozen. Later builds
> recompile only what changed. The prebuilt release above skips this.

The installer checks the build dependencies, builds the workspace and installs:
- the binaries (`lobsterd`, `lobster-ui`, `lobster-ctl`, `lobster-native-host`, `lobster-lock`, `lobster-phoned`, `lobster-rec`,
  `lobster-video`) to `~/.local/bin/`;
- helper scripts to `~/.local/share/lobster/scripts/`, and Lobster Drift's own wallpaper (the logo on #1A1B26) to
  `~/.local/share/lobster/wallpapers/lobster.png`, shown on first start with the built-in wallpaper engine until you
  pick one;
- the `lobster-ctl(1)` man page to `~/.local/share/man/man1/`;
- `lobsterd.service` to `~/.config/systemd/user/`.

At the end it checks the programs and services Lobster Drift uses at run time (the table above), lists what is missing
and offers to install it with `pacman`. The first time Lobster Drift starts, the setup guide opens by itself; its last
page lists anything still missing.

Run from a terminal, it asks whether to add `~/.local/bin` to your shell's PATH when it is missing (so `lobster-ctl`
works from a terminal and from compositor keybinds), whether to install the lock screen's PAM service and the keyring's login module
(`/usr/local/lib/security/pam_lobster_keyring.so`), and, on the first install, whether to set up the login screen (greeter, below). Nothing outside your home directory changes unless you say yes there.
`--greeter`, `--no-greeter` and `--yes` answer without asking; `--uninstall` and `--purge` remove Lobster Drift
(below).

Run it again to update (after `git pull`): it restarts `lobsterd` when it is running (apps you opened keep running) and offers to update
the greeter when it is installed. `lobsterd` starts `lobster-ui` itself. Do not also start `lobsterd` from the compositor
config.

## Uninstall

Uninstalling stops `lobsterd` and removes what the installer put in place. It asks before each step that needs
`sudo`, and before deleting your settings and data.

**Installed from source or the prebuilt archive:** from the same folder you installed from,

```bash
./deploy/install.sh --uninstall     # keeps your settings and data unless you say otherwise
./deploy/install.sh --purge         # also deletes them, without asking
```

**Installed with the pacman package:**

```bash
lobster-setup --uninstall             # or: lobster-setup --purge
```

It removes your user's setup, then asks before removing the package itself (`sudo pacman -Rn lobster-shell`).
Other users of the computer run `lobster-setup --uninstall` before that. Avoid `pacman -Rns lobster-shell`: `-s`
would also remove libraries such as FFmpeg and GTK when no other package depends on them, even if you use
them yourself.

What is removed:
- Lobster Drift's keyring, when it is on: gnome-keyring is given the keyring back first (the uninstaller offers to
  copy your passwords back into it); Lobster Drift's keyring files in `~/.local/share/lobster/keyring` stay unless you
  purge;
- the programs in `~/.local/bin`, the helper scripts and default wallpaper in `~/.local/share/lobster`, the
  `lobsterd` service, the portal files, the app icon, the launcher entry, the man page and the Pixel launcher
  font (a manual install; pacman removes the package's own);
- the portal choices file the installer wrote (`~/.config/xdg-desktop-portal/<desktop>-portals.conf`, only
  when unchanged) and the Firefox / LibreWolf native messaging files for Lobster Drift Downloads;
- with `sudo`, each after asking: `/etc/pam.d/lobster`, the battery charge limit udev rule, the keyring lines
  Lobster Drift added to `/etc/pam.d/greetd` and `/etc/pam.d/passwd`, the keyring's login module in
  `/usr/local/lib/security`, and the greeter: your earlier greetd config is put back from its backup,
  then `/usr/local/bin/lobster-lock`, `/usr/local/bin/lobster-video` and `/var/lib/greetd/lobster` are removed. With no
  backup to put back, the greeter stays (you could not log in without it); set another greeter in
  `/etc/greetd/config.toml` or switch display manager, then run the uninstaller again;
- the line the installer added to your shell's PATH, only if you say yes (other programs in `~/.local/bin`
  may need it).

**Packages are your choice.** Lobster Drift uses programs that are useful on their own (matugen, ddcutil, tesseract,
NetworkManager...), so the uninstaller never removes one by itself. On Arch-based systems it lists those that
are installed, numbered, and you type the numbers of the ones to remove separated by spaces, `all` for every
one, or just Enter to keep them all:

```
  1) matugen                      colours taken from the wallpaper (recommended)
  ...
 12) ddcutil                      brightness of external monitors (optional)
 13) tesseract tesseract-data-eng Copy text from the screen (optional)
  Numbers to remove, separated by spaces, "all", or Enter to keep them all: 1 13
```

Only those are removed, with `sudo pacman -Rns` (pacman shows the full list and asks once more), and the rest
stay. A chosen package that another installed package still needs is kept and the uninstaller says which
package needs it. Sound (PipeWire, WirePlumber), the desktop portal, xdg-utils, GLib and fontconfig are not
offered: the desktop needs them. Without a terminal, and with `--yes` or `--purge`, no package is removed.

Your settings and data are kept unless you say yes, or pass `--purge`: `~/.config/lobster`,
`~/.local/share/lobster`, `~/.local/state/lobster`, `~/.cache/lobster` and the wallpaper copies `~/.wa.jpg` and
`~/.wa-thumb.jpg`.

Left for you: the Lobster Drift lines in your compositor config and the matugen template. Calendar addresses stay in
your keyring, and a keyring renamed to "login" keeps that name. Remove the Lobster Drift Downloads extension in
Firefox's Add-ons page.

## Compositor

Include the snippet for your compositor. It sets up the keybinds and, for MangoWM, the layer rules (blur only behind cards).
`/path/to/lobster` is the folder you installed from, or `/usr/share/lobster` with the pacman package:

| Compositor | Add to config |
|---|---|
| MangoWM (`~/.config/mango/config.conf`) | `source=/path/to/lobster/deploy/lobster-mango.conf` |
| Niri (`~/.config/niri/config.kdl`) | `include "/path/to/lobster/deploy/lobster-niri.kdl"` |
| Hyprland 0.55+ (`~/.config/hypr/hyprland.lua`) | `require("lobster")`, after `ln -s /path/to/lobster/deploy/lobster-hyprland.lua ~/.config/hypr/lobster.lua` |

`lobsterd` starts with `graphical-session.target`, so start Niri with `niri-session`. Older Hyprland releases may need
UWSM to reach that target.

`lobsterd.service` also starts `xdg-desktop-autostart.target`, which runs the XDG autostart entries
(`~/.config/autostart`, `/etc/xdg/autostart`) once per session. MangoWM does not run them otherwise. Do not also
launch those apps from the compositor config (`exec-once`, `dex -a`), or they run twice.

## Theme

Add the template in `deploy/matugen/lobster-colors.json` to `~/.config/matugen/config.toml` as
`[templates.lobster-rust]`, writing to `~/.config/lobster/colors.json`.

## Firefox extension (Lobster Drift Downloads)

Install **Lobster Drift Downloads** from addons.mozilla.org (https://addons.mozilla.org/en-US/firefox/addon/lobster-downloads/), also linked from
Settings > Downloads, or build it yourself: `deploy/package-extension.sh` writes
`target/extension/lobster-downloads-<version>.xpi` (signing steps in the script), and `about:debugging` > This
Firefox > Load Temporary Add-on (`extension/manifest.json`) loads it until Firefox restarts. Nothing else to set
up: `lobsterd` registers `lobster-native-host` with Firefox and LibreWolf when they are installed
(`~/.mozilla/native-messaging-hosts/lobster_downloads.json`). The extension shows "Connected to Lobster Drift" in its
settings once Lobster Drift runs.

## Lock screen and greeter (optional, needs root)

```bash
# PAM service for the lock screen (otherwise "login" is used)
sudo install -Dm644 deploy/pam.d/lobster /etc/pam.d/lobster

# Check your password works before relying on the lock screen
lobster-lock --check-auth

# Greeter (needs greetd and cage): answer yes when the installer asks, or pass --greeter.
# Through sudo it installs lobster-lock to /usr/local/bin, /var/lib/greetd/lobster
# and deploy/greetd/config.toml as /etc/greetd/config.toml (the old one backed up)
./deploy/install.sh --greeter
```

## Lobster Drift's keyring at login (optional)

Settings > System > Use Lobster Drift's Keyring replaces gnome-keyring with Lobster Drift's own keyring. With the keyring's
login module installed (the package does it; the installer offers it with sudo), switching on also asks once
for your password to add two marked lines to `/etc/pam.d/greetd`, so logging in through greetd unlocks the
keyring, and one to `/etc/pam.d/passwd`, so the keyring keeps your login password when you change it with
`passwd`. Switching off takes them out again (and puts back gnome-keyring's lines if switching on removed
them); Settings > Greeter > Unlock Keyring at Login turns the greetd part on and off. The module never stops a
login: whatever happens it leaves the decision to the rest of the stack, and it does nothing for users who have
not switched. Other display managers and console logins do not unlock it; the keyring then asks for its
password the first time an app needs it.

Test the greeter from a TTY (`sudo systemctl restart greetd`) before rebooting. The greeter reads the wallpaper,
palette and settings that Lobster Drift copies into `/var/lib/greetd/lobster` (a directory your user must be able
to write to, e.g. through a shared group).
