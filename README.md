<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="assets/logo/lobster-lockup-light.png">
    <img src="assets/logo/lobster-lockup.png" alt="Lobster Drift" width="420">
  </picture>
</p>

# Lobster Drift

> A native Rust Wayland desktop shell for **driftwm**, with a ready config snippet (`deploy/lobster-drift.toml`).

Launcher, search, notification center, bar, dock, desktop widgets, lock screen, greeter and more in one shell.
It draws with cairo/pango straight into Wayland layer surfaces, runs one resident UI process and sits at 0% CPU
when idle.

## Features

- **Launcher and Spotlight search** in four designs (Classic, Slices, Spectrum, Deck): apps, files, calculator,
  unit conversion, commands and web search.
- **Notification center and server**: history, quick toggles, Wi-Fi, Bluetooth, VPN and sound pages, actions,
  inline replies, do-not-disturb.
- **Bar and dock**: the bar in five styles (Classic, Lobster Drift, Halftone, Terminal, Constellation), each showing
  volume, brightness and notifications its own way; auto-hide for both.
- **Desktop widgets** with several looks each: clocks, calendar, media player with synced lyrics, weather, notes,
  timer, phone, batteries, a cat. They can blur the wallpaper or sit behind its foreground (depth mask).
- **Lock screen and greeter** in nine designs, video wallpapers, wallpaper filters and Material You colours from
  [matugen](https://github.com/InioX/matugen).
- **Screenshots, recording and OCR**, a colour picker, and a desktop portal for screen sharing in apps.
- **Phone sync** with the [KDE Connect](https://kdeconnect.kde.org/) Android app: notifications, media,
  clipboard, files and remote input.
- **Download manager** with the [Lobster Drift Downloads](https://addons.mozilla.org/en-US/firefox/addon/lobster-downloads/)
  Firefox extension, which also saves the videos a page plays.
- **Lobster Drift's own keyring** (opt-in, Settings > System): a Secret Service that replaces gnome-keyring, with
  Argon2id and authenticated encryption, per-app access prompts, unlocked when you log in through greetd
  (`pam_lobster_keyring`) and locked and unlocked together with Lobster Drift's lock screen. Switching it on copies your passwords over; switching it off brings gnome-keyring back.
- **Everyday tools**: clipboard history, emoji picker, Alt+Tab switcher, power menu, keybind viewer, calendars,
  blue light filter, idle dimming, game mode, update and drive notifications, polkit and keyring prompts.
- **New release notifications**: Lobster Drift tells you once when a newer release is published here (Settings >
  System > New Lobster Drift Releases); the notification opens the release page and updating stays up to you.
- **Settings** for all of it, with live apply and undo, and a first-time setup guide.

## Install

**Quick start (minimal install):**

```bash
git clone https://github.com/bonny9jonny-beep/lobster-drift.git && cd lobster-drift
./deploy/install.sh          # minimal: core components only
systemctl --user enable --now lobsterd
```

**Full install (all components):**

```bash
./deploy/install.sh --full   # includes recording, video wallpaper, phone sync
```

> **Note:** Video wallpapers and screen recording require `pipewire` and `ffmpeg`.
> Install them with your package manager (e.g. `sudo pacman -S pipewire ffmpeg`) or use `--full`.

**Arch Linux (pacman package):**

```bash
VER=0.3.2
curl -LO https://github.com/bonny9jonny-beep/lobster-drift/releases/download/v$VER/lobster-shell-$VER-1-x86_64.pkg.tar.zst
sudo pacman -U lobster-shell-$VER-1-x86_64.pkg.tar.zst
lobster-setup          # once, as your user
```

### Build options

Heavy dependencies (pipewire, ffmpeg) are optional via cargo features:

```bash
# Build without pipewire/ffmpeg (lighter dependencies)
cargo build --release --no-default-features

# Build with specific features
cargo build --release --features pipewire,ffmpeg
```

Then include the driftwm snippet from `deploy/` (`lobster-drift.toml`): copy it to
`~/.config/driftwm/config.toml` and add the `lobster-ctl` bindings. The setup guide for driftwm (canvas badge,
mini-map, Alt+Tab via IPC) is in [README-DRIFTWM.md](README-DRIFTWM.md) and [docs/driftwm.md](docs/driftwm.md).
The prebuilt archive, requirements, checksums, uninstalling, the greeter and the Firefox extension are in
[docs/INSTALL.md](docs/INSTALL.md).

## Use

- Settings: `lobster-ctl settings toggle`. Everything is kept in `~/.config/lobster/config.json` and reloaded live.
- Every command: `lobster-ctl --help` or `man lobster-ctl` (launcher, search, notifications, screenshots, lock,
  volume, brightness, media...).
- Logs: `journalctl --user -u lobsterd -f`.

## License

[GPL-3.0-or-later](LICENSE). The bundled Pixelify Sans font is under the SIL Open Font License
(`deploy/fonts/PixelifySans-OFL.txt`).
