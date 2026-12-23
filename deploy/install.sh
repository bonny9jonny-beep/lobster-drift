#!/usr/bin/env bash
# install.sh — Install Lobster Drift (simplified)
#
#   ./deploy/install.sh               minimal install (core components only)
#   ./deploy/install.sh --full        full install (all components + optional deps)
#   ./deploy/install.sh --uninstall   remove Lobster Drift
#   ./deploy/install.sh --greeter     also setup the login screen (greetd)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
SHARE_DIR="$DATA_HOME/lobster"

# Core binaries (always installed)
CORE_BINARIES=(lobsterd lobster-ui lobster-ctl lobster-lock)
# Optional binaries (installed with --full)
OPTIONAL_BINARIES=(lobster-rec lobster-video lobster-phoned lobster-wallpaper lobster-secretd lobster-native-host)

FULL=0
UNINSTALL=0
GREETER=0
for arg in "$@"; do
    case "$arg" in
        --full) FULL=1 ;;
        --uninstall) UNINSTALL=1 ;;
        --greeter) GREETER=1 ;;
        -h|--help) sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Unknown option: $arg (see --help)" >&2; exit 2 ;;
    esac
done

# ═══════════════════════════════════════════════════════════════
# Uninstall
# ═══════════════════════════════════════════════════════════════
if [ "$UNINSTALL" = 1 ]; then
    echo "Removing Lobster Drift..."
    systemctl --user disable --now lobsterd 2>/dev/null || true
    for b in "${CORE_BINARIES[@]}" "${OPTIONAL_BINARIES[@]}"; do
        rm -f "$BIN_DIR/$b"
    done
    rm -rf "$SHARE_DIR"
    rm -f "$SYSTEMD_USER_DIR/lobsterd.service"
    rm -f "$CONFIG_HOME/lobster/config.json" 2>/dev/null || true
    systemctl --user daemon-reload 2>/dev/null || true
    echo "Done. Backups of settings may exist in ~/.config/lobster"
    exit 0
fi

# ═══════════════════════════════════════════════════════════════
# Install
# ═══════════════════════════════════════════════════════════════
echo "=================================================="
echo "  Installing Lobster Drift $([ "$FULL" = 1 ] && echo '(full)' || echo '(minimal)')"
echo "=================================================="

# Check Rust
if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: Rust is required. Install from https://rustup.rs" >&2
    exit 1
fi

# Check basic dependencies (always needed)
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

# Check optional dependencies for full install
if [ "$FULL" = 1 ]; then
    for pkg in libpipewire-0.3 libavcodec; do
        if ! pkg-config --exists "$pkg" 2>/dev/null; then
            echo "Warning: $pkg not found. Optional features (recording, video wallpaper) may not work." >&2
        fi
    done
fi

echo "[1/4] Building..."
if [ "$FULL" = 1 ]; then
    cargo build --release --manifest-path "$REPO_DIR/Cargo.toml"
else
    # Build only core crates (no pipewire/ffmpeg)
    cargo build --release --manifest-path "$REPO_DIR/Cargo.toml" \
        --no-default-features \
        -p lobster-common -p lobster-ctl -p lobster-lock -p lobster-ui -p lobsterd
fi

echo "[2/4] Installing binaries to $BIN_DIR..."
mkdir -p "$BIN_DIR"
for b in "${CORE_BINARIES[@]}"; do
    if [ -f "$REPO_DIR/target/release/$b" ]; then
        install -m755 "$REPO_DIR/target/release/$b" "$BIN_DIR/$b"
        echo "  installed $b"
    fi
done

if [ "$FULL" = 1 ]; then
    for b in "${OPTIONAL_BINARIES[@]}"; do
        if [ -f "$REPO_DIR/target/release/$b" ]; then
            install -m755 "$REPO_DIR/target/release/$b" "$BIN_DIR/$b"
            echo "  installed $b"
        fi
    done
fi

echo "[3/4] Installing service and data..."
mkdir -p "$SYSTEMD_USER_DIR" "$SHARE_DIR/wallpapers"
install -m644 "$SCRIPT_DIR/lobsterd.service" "$SYSTEMD_USER_DIR/lobsterd.service"
[ -f "$REPO_DIR/assets/wallpapers/lobster.png" ] && \
    install -Dm644 "$REPO_DIR/assets/wallpapers/lobster.png" "$SHARE_DIR/wallpapers/lobster.png" || true
systemctl --user daemon-reload

echo "[4/4] Done!"
echo ""
echo "Next steps:"
echo "  1. Add ~/.local/bin to your PATH:"
echo "     export PATH=\"\$HOME/.local/bin:\$PATH\""
echo "  2. Start Lobster Drift:"
echo "     systemctl --user enable --now lobsterd"
echo "  3. Configure your compositor (see README-DRIFTWM.md)"
echo ""
if [ "$FULL" != 1 ]; then
    echo "For full installation (recording, video wallpaper, phone sync):"
echo "  ./deploy/install.sh --full"
fi

if [ "$GREETER" = 1 ]; then
    echo ""
    echo "Greeter setup requires greetd and cage. Install them and run:"
echo "  ./deploy/install.sh --greeter"
fi
