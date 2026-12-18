# Glass

Glass is a Linux terminal with translucent windows, tabs, resizable split panes, scrollback search, and live TOML settings. It runs your installed shell on Wayland or X11.

## Install and run

Use a Linux desktop with a C compiler and linker, Git, and current stable Rust with Cargo. On Ubuntu or Debian, install the build tools with `sudo apt install build-essential git`. If you need Rust, follow the [rustup instructions](https://rustup.rs/) and open a new terminal.

Clone the private repository using a GitHub account with access. If you use the GitHub CLI, run `gh auth login` first.

```sh
gh repo clone uvsser/glass
cd glass
./install.sh
glass
```

You can also clone with `git clone https://github.com/uvsser/glass.git`. The installer updates Glass for your account, adds its icon and launcher to the applications menu, and makes the executable available in `~/.cargo/bin` and `~/.local/bin` by default. Run `./install.sh --desktop` to also place a Glass shortcut on desktops that support icons. Open **Glass** from the app launcher or type `glass` in any directory. If neither folder is on your PATH, run `~/.cargo/bin/glass`.

To run directly from the checkout without installing, use `cargo run --locked --release`. The first build downloads and compiles the dependencies.

If the graphics driver reports an invalid surface or you are using a virtual display, try software rendering with `ICED_BACKEND=tiny-skia glass`. Background blur depends on your compositor. Change opacity in Settings if text is hard to read.

## First launch

Glass creates `~/.config/glass/config.toml` under the standard config directory and detects installed shells. If set, `XDG_CONFIG_HOME` replaces `~/.config`. Open Settings to customize fonts, themes, profiles, motion, and shortcuts. Restart Glass after changing window decorations or compositor blur.

| Shortcut | Action |
| --- | --- |
| F10 | Open the menu |
| F11 | Toggle full screen |
| Ctrl+, | Open settings |
| Ctrl+Shift+N | Open a new window |
| Ctrl+Shift+A | Show open tabs with live previews |
| Ctrl+Shift+P | Pin or unpin the active tab |
| Ctrl+Shift+R | Rename the active tab |
| Ctrl+Shift+M | Magnify the text under the pointer |
| Ctrl++ / Ctrl+− / Ctrl+0 | Increase, decrease, or reset font size |
| Ctrl+Shift+/ | View or rebind shortcuts |
| Ctrl+K | Open the command palette |
| Ctrl+Shift+T / W | Open a tab / close the focused pane |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+Shift+D / E | Split right / below |
| Ctrl+Shift+O | Focus the next pane |
| Ctrl+Shift+C / V | Copy / paste |
| Ctrl+Shift+F | Search scrollback with a regular expression |
| Esc | Dismiss a panel |

Right-click a tab to pin or rename it. Double-click its title to rename quickly. Save an empty name to restore the shell title. Pinned tabs stay on the left for this window session.

Drag any edge or corner to resize the window. Settings follows the window size. Drag its lower-right grip to adjust it or use the expand button beside Close. The menu keeps the terminal focused, so typing dismisses the menu and goes directly to your shell. Double-click the empty title bar to maximize or restore it. Press Esc to turn off the magnifier.

Under **Settings → Text & cursor**, select an installed monospace family or import a TTF, OTF, or TTC file. Imported fonts are private to Glass. **Settings → Themes** includes 12 palettes and lets you import or export Glass theme files. You can also drop a font or theme onto its settings page. The file picker uses the desktop portal or Zenity.

## Optional shell hooks

For prompt navigation, run `source <(glass --integration bash)` in Bash or `source <(glass --integration zsh)` in Zsh. In Fish, use `glass --integration fish | source`. In Nushell, run `glass --integration nu | save glass.nu` and then `source glass.nu` at the next prompt.

Press Ctrl+Shift+Up to jump to a prompt above the viewport. Background command notifications use `notify-send` when available. Glass leaves your shell startup files alone.
