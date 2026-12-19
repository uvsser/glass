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
write_launcher() {
    cat >"$apps/$1.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$2
GenericName=Terminal Emulator
Comment=$3
Exec="$bin"$4
Icon=$icon
Terminal=false
Categories=System;TerminalEmulator;
Keywords=terminal;shell;console;
StartupWMClass=$1
DESKTOP
}
write_launcher glass Glass "Open a terminal window" ""
write_launcher glass-lite "Glass Lite" "Open a low-resource terminal window" " --lite"
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$apps"
fi
if ! command -v glass >/dev/null; then
    echo "Add $(dirname "$bin") to your PATH to run glass from the shell."
fi

# Keep previous desktop installs up to date. Do not replace a custom shortcut.
desktop=$(xdg-user-dir DESKTOP 2>/dev/null || printf '%s' "$HOME/Desktop")
if [ -n "$desktop" ] && [ "$desktop" != "$HOME" ] &&
   { [ "${1:-}" = "--desktop" ] || grep -Fqx "Exec=\"$bin\"" "$desktop/glass.desktop" 2>/dev/null; }; then
    for id in glass glass-lite; do
        shortcut="$desktop/$id.desktop"
        if [ ! -e "$shortcut" ] || grep -Fqx "$(grep '^Exec=' "$apps/$id.desktop")" "$shortcut"; then
            install -Dm755 "$apps/$id.desktop" "$shortcut"
            if command -v gio >/dev/null; then
                gio set "$shortcut" metadata::trusted true || echo "Choose Allow Launching on $shortcut."
            fi
        fi
    done
fi
