#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo install --locked --path . --force
bin="${CARGO_HOME:-$HOME/.cargo}/bin/glass"
# Some graphical login sessions include ~/.local/bin but omit Cargo's bin directory.
mkdir -p "$HOME/.local/bin"
if [ ! -e "$HOME/.local/bin/glass" ] && [ ! -L "$HOME/.local/bin/glass" ]; then
    ln -s "$bin" "$HOME/.local/bin/glass"
fi
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icons="$data/icons/hicolor"
icon="$icons/256x256/apps/glass.png"
apps="$data/applications"
install -Dm644 assets/glass.svg "$icons/scalable/apps/glass.svg"
install -Dm644 assets/glass.png "$icon"
touch "$icons"
mkdir -p "$apps"
cat >"$apps/glass.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Glass
GenericName=Terminal Emulator
Comment=Open a terminal window
Exec="$bin"
Icon=$icon
Terminal=false
Categories=System;TerminalEmulator;
Keywords=terminal;shell;console;
StartupWMClass=glass
DESKTOP
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$apps"
fi
if ! command -v glass >/dev/null; then
    echo "Add $(dirname "$bin") to your PATH to run glass from the shell."
fi

# A desktop shortcut is optional on desktops that display files on the desktop.
if [ "${1:-}" = "--desktop" ]; then
    desktop=$(xdg-user-dir DESKTOP 2>/dev/null || printf '%s' "$HOME/Desktop")
    if [ -n "$desktop" ] && [ "$desktop" != "$HOME" ]; then
        shortcut="$desktop/glass.desktop"
        if [ ! -e "$shortcut" ] || grep -Fqx "Exec=\"$bin\"" "$shortcut"; then
            install -Dm755 "$apps/glass.desktop" "$shortcut"
            if command -v gio >/dev/null; then
                gio set "$shortcut" metadata::trusted true || echo "Choose Allow Launching on the desktop shortcut."
            fi
        fi
    fi
fi
