#!/bin/sh
# Native Linux packages. GLASS_BIN may point to an already-built release.
set -eu
umask 022
cd "$(dirname "$0")"
format=${1:-both}
case "$format" in
    both|deb|portable) ;;
    *) echo "Usage: ./package.sh [both|portable|deb]" >&2; exit 2 ;;
esac

version=$(awk -F '"' '/^version *=/ { print $2; exit }' Cargo.toml)
target=${CARGO_TARGET_DIR:-target}
if [ -z "${GLASS_BIN:-}" ]; then
    cargo build --locked --release
    GLASS_BIN="$target/release/glass"
fi
out="$target/packages"
mkdir -p "$out"
work=$(mktemp -d "$out/.stage.XXXXXX")
trap 'rm -rf "$work"' EXIT
pkg="$work/pkg"
share="$pkg/usr/share"
install -Dm644 LICENSE "$share/doc/glass/copyright"
install -Dm755 "$GLASS_BIN" "$pkg/usr/bin/glass"
install -Dm644 assets/glass.svg "$share/icons/hicolor/scalable/apps/glass.svg"
install -Dm644 assets/glass.png "$share/icons/hicolor/256x256/apps/glass.png"
mkdir -p "$share/applications"
cat > "$share/applications/glass.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Glass
GenericName=Terminal Emulator
Comment=Open a terminal window
Exec=glass
Icon=glass
Terminal=false
Categories=System;TerminalEmulator;
Keywords=terminal;shell;console;
StartupWMClass=glass
DESKTOP
sed -e 's/^Name=Glass$/Name=Glass Lite/' \
    -e 's/^Comment=.*/Comment=Open a low-resource terminal window/' \
    -e 's/^Exec=glass$/Exec=glass --lite/' \
    -e 's/^StartupWMClass=glass$/StartupWMClass=glass-lite/' \
    "$share/applications/glass.desktop" >"$share/applications/glass-lite.desktop"

if [ "$format" != deb ]; then
    name="glass-$version-linux-$(uname -m)"
    ln -s pkg/usr "$work/$name"
    tar --owner=0 --group=0 -czhf "$work/$name.tar.gz" -C "$work" "$name"
    mv "$work/$name.tar.gz" "$out/"
    echo "$out/$name.tar.gz"
fi

if [ "$format" != portable ]; then
    arch=$(dpkg --print-architecture)
    # Derive minimum shared library versions from this binary on the build host.
    mkdir "$work/debian" "$pkg/DEBIAN"
    touch "$work/debian/control"
    deps=$(cd "$work" && dpkg-shlibdeps -O pkg/usr/bin/glass)
    cat > "$pkg/DEBIAN/control" <<CONTROL
Package: glass
Version: $version
Architecture: $arch
Maintainer: Glass <uvsser@users.noreply.github.com>
Section: utils
Priority: optional
Depends: ${deps#shlibs:Depends=}, libxkbcommon0, libwayland-client0 | libx11-6
Recommends: fonts-dejavu-core, libvulkan1, libnotify-bin, xdg-utils
Description: Translucent terminal emulator for Linux
 Glass provides tabs, split panes, scrollback search and live settings.
CONTROL
    name="glass_${version}_$arch.deb"
    dpkg-deb --root-owner-group -Zgzip --build "$pkg" "$work/$name"
    mv "$work/$name" "$out/"
    echo "$out/$name"
fi
