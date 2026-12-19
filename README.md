# Glass

Glass is a Linux terminal for Wayland and X11. Organize shells in tabs and split panes, search command history, and reopen your workspace after a restart. Glass can use translucent backgrounds on a desktop or run in a lightweight mode for virtual machines.

## Installation

### First install

You need current stable Rust with Cargo, Git, curl, and tar. No GitHub account is required. On Kali, Debian, or Ubuntu, install the build tools first.

```sh
sudo apt update
sudo apt install build-essential git curl tar
```

Install [Rust with rustup](https://rustup.rs/) if needed. Open a new terminal, then run the following as your normal user.

```sh
git clone https://github.com/uvsser/glass.git
cd glass
./install.sh
glass
```

The first build downloads and compiles dependencies. The installer adds **Glass** and **Glass Lite** to the applications menu and puts the command in `~/.cargo/bin` with a link in `~/.local/bin`. If your shell can't find it, run `~/.cargo/bin/glass`. Use `./install.sh --desktop` to put both shortcuts on the desktop. On Xfce, choose **Allow Launching** if prompted.

### Updates

**Already on 0.6.0 or earlier?** Run this once inside your existing Glass checkout to get the sign-in-free updater.

```sh
git pull --ff-only
./install.sh
```

From 0.6.1 onward, run these commands from any directory.

```sh
glass --version        # Show the installed version
glass --check-update   # Check GitHub without installing
glass --update         # Build and install a newer version
```

Keep the build tools installed. Glass checks the version in `Cargo.toml` on `main`, downloads that same revision into a temporary directory, and runs the installer. Build files are cached in `~/.cache/glass/build` by default. Your checkout stays untouched. Launch Glass again to use the update.

<details>
<summary>Debian packages and portable builds</summary>

Run `./package.sh deb` with `dpkg-dev` installed, or `./package.sh portable` for a tar archive. Find the output in `target/packages/`. Install a local Debian package with `sudo apt install ./path/to/file.deb`, or extract the archive and run `bin/glass`. Build on the target distribution for compatible system libraries.

The built-in updater supports per-user installations made with `./install.sh`. Replace packaged builds with a newer package. Glass has no hosted APT repository.

</details>

## Usage

Launch **Glass** from the applications menu or type `glass`. Press **F10** for the menu and **Ctrl+,** for Settings.

### The Glass prompt

```text
kali@lab:~/Projects$
```

The prompt shows your user, host, and working directory. The prompt symbol turns red after a failed command. Root shells show `#`. The default Bash and Zsh profiles load your startup files without editing them. To keep your own prompt, turn off **Settings → Behavior → Glass prompt** and open a new tab.

### Glass Lite on Kali and virtual machines

Open **Glass Lite** directly from the applications menu or desktop. Running `glass --lite` from another terminal returns control to your shell. You can close that terminal and keep using Lite.

Glass automatically selects Lite on common virtual machines. Lite uses software rendering, skips transparency, wallpaper and animations, and refreshes less often during sustained output. Use `--full` to try GPU acceleration if your VM supports it.

```sh
glass --lite    # Lower graphics load
glass --full    # Normal rendering and appearance settings
```

Lite defaults to an 8 MiB scrollback budget per pane. Full mode defaults to 64 MiB. Change the budget for the current mode in **Settings → Behavior**. The line limit also applies. The budget applies to stored terminal cells. The app and running commands use additional memory.

New windows opened with **Ctrl+Shift+N** share the current process and mode. Hidden tabs keep running and collecting output. Git status refreshes after activity and when you return to a window.

### Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| New tab / window | Ctrl+Shift+T / Ctrl+Shift+N |
| Close focused pane or tab | Ctrl+Shift+W |
| Show open tabs | Ctrl+Shift+A |
| Pin / rename tab | Ctrl+Shift+P / Ctrl+Shift+R |
| Split right / below | Ctrl+Shift+D / Ctrl+Shift+E |
| Focus next pane / zoom pane | Ctrl+Shift+O / Ctrl+Shift+Z |
| Copy / paste | Ctrl+Shift+C / Ctrl+Shift+V |
| Increase / decrease / reset text size | Ctrl++ / Ctrl+− / Ctrl+0 |
| Search output / history | Ctrl+Shift+F / Ctrl+Shift+H |
| Command palette / Tools | Ctrl+K / Ctrl+Alt+P |
| Full screen / Zen mode | F11 / Ctrl+Shift+F11 |
| View or change shortcuts | Ctrl+Shift+/ |

### Everyday workflows

Right-click inside a pane for **Copy**, **Paste**, and **Select all**. Select text to enable Copy. In apps that capture mouse clicks, use Shift+right-click. Copy and Paste are also available under F10.

- **Tabs** — Drag a tab sideways to reorder it or down to detach it. Double-click its title to rename it. Right-click for more actions.
- **Workspaces** — Glass restores tabs, pins, directories, and splits in fresh shells. It never replays commands or reconnects SSH. Change this in **Settings → Behavior**.
- **Commands** — Press Right to accept a suggestion from saved shell history. Use **Tools** for SSH aliases and snippets. Snippets are stored in plain text, so keep secrets out of them.
- **Files** — Drop a file or folder to insert its quoted path. Ctrl+click a path to open it in a graphical editor.
- **Appearance** — Open Settings to import fonts, edit themes, and choose a wallpaper.
- **Quick terminal** — Bind `glass --toggle` to a desktop shortcut. On GNOME, `glass --install-shortcut` registers Super+F12.

## License

Glass is available under the [MIT License](LICENSE).
