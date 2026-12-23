#!/usr/bin/env bash
# install.sh — Minimal install for Lobster Drift
#
#   ./deploy/install.sh               install core components to ~/.local
#   ./deploy/install.sh --full        also install optional components (rec, video, greeter)
#   ./deploy/install.sh --uninstall   remove everything
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
SHARE_DIR="$DATA_HOME/lobster"

# Core binaries (minimal install)
CORE_BINARIES=(lobsterd lobster-ui lobster-ctl lobster-lock)
# Optional binaries (require pipewire/ffmpeg)
OPTIONAL_BINARIES=(lobster-rec lobster-video lobster-phoned lobster-wallpaper lobster-secretd lobster-native-host)

FULL=0
UNINSTALL=0
for arg in "$@"; do
    case "$arg" in
        --full) FULL=1 ;;
        --uninstall) UNINSTALL=1 ;;
        -h|--help) sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Unknown option: $arg" >&2; exit 2 ;;
    esac
done

if [ "$UNINSTALL" = 1 ]; then
    echo "Removing Lobster Drift..."
    systemctl --user disable --now lobsterd 2>/dev/null || true
    for b in "${CORE_BINARIES[@]}" "${OPTIONAL_BINARIES[@]}"; do
        rm -f "$BIN_DIR/$b"
    done
    rm -rf "$SHARE_DIR"
    rm -f "$SYSTEMD_USER_DIR/lobsterd.service"
    systemctl --user daemon-reload 2>/dev/null || true
    echo "Done. Settings kept in ~/.config/lobster"
    exit 0
fi

echo "=================================================="
echo "  Installing Lobster Drift (minimal)"
echo "=================================================="

# Check Rust
if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: Rust is required. Install from https://rustup.rs" >&2
    exit 1
fi

# Check basic dependencies
MISSING=()
for pkg in wayland-client xkbcommon; do
    if ! pkg-config --exists "$pkg" 2>/dev/null; then
        MISSING+=("$pkg")
    fi
done
if [ ${#MISSING[@]} -gt 0 ]; then
    echo "Missing dependencies: ${MISSING[*]}" >&2
    echo "Install them with your package manager and run again." >&2
    exit 1
fi

echo "[1/4] Building..."
if [ "$FULL" = 1 ]; then
    cargo build --release --manifest-path "$REPO_DIR/Cargo.toml"
else
    # Build only core crates
    cargo build --release --manifest-path "$REPO_DIR/Cargo.toml" \
        -p lobster-common -p lobster-ctl -p lobster-lock -p lobster-ui -p lobsterd
fi

echo "[2/4] Installing binaries to $BIN_DIR..."
mkdir -p "$BIN_DIR"
for b in "${CORE_BINARIES[@]}"; do
    if [ -f "$REPO_DIR/target/release/$b" ]; then
        install -m755 "$REPO_DIR/target/release/$b" "$BIN_DIR/$b"
    fi
done

if [ "$FULL" = 1 ]; then
    for b in "${OPTIONAL_BINARIES[@]}"; do
        if [ -f "$REPO_DIR/target/release/$b" ]; then
            install -m755 "$REPO_DIR/target/release/$b" "$BIN_DIR/$b"
        fi
    done
fi

echo "[3/4] Installing service and data..."
mkdir -p "$SYSTEMD_USER_DIR" "$SHARE_DIR"
install -m644 "$SCRIPT_DIR/lobsterd.service" "$SYSTEMD_USER_DIR/lobsterd.service"
install -Dm644 "$REPO_DIR/assets/wallpapers/lobster.png" "$SHARE_DIR/wallpapers/lobster.png" 2>/dev/null || true
systemctl --user daemon-reload

echo "[4/4] Done!"
echo ""
echo "Next steps:"
echo "  1. systemctl --user enable --now lobsterd"
echo "  2. Add ~/.local/bin to your PATH"
echo "  3. Configure your compositor (see README-DRIFTWM.md)"
echo ""
echo "For full installation with recording/video support: ./deploy/install.sh --full"
