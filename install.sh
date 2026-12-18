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
icons="$data/icons/hicolor/scalable/apps"
apps="$data/applications"
install -Dm644 assets/glass.svg "$icons/glass.svg"
mkdir -p "$apps"
cat >"$apps/glass.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Glass
GenericName=Terminal Emulator
Comment=Open a terminal window
Exec="$bin"
Icon=glass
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
