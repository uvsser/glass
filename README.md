# Glass

Glass is a Linux terminal with translucent windows, tabs, resizable split panes, scrollback search, and live TOML settings. It runs your installed shell on Wayland or X11.

## Install and run

Use a Linux desktop with a C compiler and linker, Git, and current stable Rust with Cargo. On Ubuntu or Debian, install the build tools with `sudo apt install build-essential git`. If you need Rust, follow the [rustup instructions](https://rustup.rs/) and open a new terminal.

Clone the private repository using a GitHub account with access. If you use the GitHub CLI, run `gh auth login` first.

```sh
gh repo clone uvsser/glass
cd glass
cargo install --locked --path .
glass
```

You can also clone with `git clone https://github.com/uvsser/glass.git`. Cargo installs the executable in `~/.cargo/bin` by default. If your shell cannot find it, run `~/.cargo/bin/glass`.

To run directly from the checkout without installing, use `cargo run --locked --release`. The first build downloads and compiles the dependencies.

If the graphics driver reports an invalid surface or you are using a virtual display, try software rendering with `ICED_BACKEND=tiny-skia glass`. Background blur depends on your compositor. Change opacity in Settings if text is hard to read.

## First launch

Glass creates `~/.config/glass/config.toml` under the standard config directory and detects installed shells. If set, `XDG_CONFIG_HOME` replaces `~/.config`. Open Settings to customize fonts, themes, profiles, motion, and shortcuts. Restart Glass after changing window decorations or compositor blur.

| Shortcut | Action |
| --- | --- |
| Ctrl+, | Open settings |
| Ctrl+K | Open the command palette |
| Ctrl+Shift+T / W | Open a tab / close the focused pane |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+Shift+D / E | Split right / below |
| Ctrl+Shift+O | Focus the next pane |
| Ctrl+Shift+C / V | Copy / paste |
| Ctrl+Shift+F | Search scrollback with a regular expression |
| Esc | Dismiss a panel |

## Optional shell hooks

For prompt navigation, run `source <(glass --integration bash)` in Bash or `source <(glass --integration zsh)` in Zsh. In Fish, use `glass --integration fish | source`. In Nushell, run `glass --integration nu | save glass.nu` and then `source glass.nu` at the next prompt.

Press Ctrl+Shift+Up to jump to a prompt above the viewport. Background command notifications use `notify-send` when available. Glass leaves your shell startup files alone.
