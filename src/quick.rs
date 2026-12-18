//! Single-user toggle IPC. Each running process owns one datagram socket.
use crate::desktop::Event;
use iced::Task;
use std::{
    env, fs, io,
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixDatagram,
    },
    path::PathBuf,
    process::Command,
};

fn runtime() -> io::Result<PathBuf> {
    let root = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is unset"))?;
    let meta = root.symlink_metadata()?;
    if !root.is_absolute()
        || !meta.is_dir()
        || meta.mode() & 0o077 != 0
        || meta.uid() != fs::metadata("/proc/self")?.uid()
    {
        return Err(io::Error::other("unsafe runtime directory"));
    }
    Ok(root)
}

fn toggle() -> io::Result<bool> {
    let socket = UnixDatagram::unbound()?;
    socket.set_nonblocking(true)?;
    let mut targets = Vec::new();
    for file in fs::read_dir(runtime()?)?.flatten() {
        let name = file.file_name();
        if let Some(pid) = name
            .to_str()
            .and_then(|s| s.strip_prefix("glass-toggle-"))
            .and_then(|s| s.parse::<u32>().ok())
            && file.file_type().is_ok_and(|t| t.is_socket())
        {
            targets.push((pid, file.path()));
        }
    }
    targets.sort();
    for (_, path) in targets {
        match socket.send_to(b"toggle", &path) {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
                let _ = fs::remove_file(path);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(false)
}

fn bind() -> io::Result<UnixDatagram> {
    let path = runtime()?.join(format!("glass-toggle-{}", std::process::id()));
    // Only a stale socket from the same PID can occupy our name.
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket())
    {
        fs::remove_file(&path)?;
    }
    UnixDatagram::bind(path)
}

pub fn listen() -> Task<Event> {
    let socket = match bind() {
        Ok(socket) => socket,
        Err(e) => {
            eprintln!("Glass toggle unavailable: {e}");
            return Task::none();
        }
    };
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let mut data = [0; 7];
        while let Ok(n) = socket.recv(&mut data) {
            if &data[..n] == b"toggle" && tx.send_blocking(Event::Toggle).is_err() {
                break;
            }
        }
    });
    Task::stream(rx)
}

pub fn toggle_existing() -> bool {
    match env::args().nth(1).as_deref() {
        Some("--toggle") => toggle().unwrap_or_else(|e| {
            eprintln!("Glass toggle unavailable: {e}");
            false
        }),
        Some("--install-shortcut") => {
            if let Err(e) = install() {
                eprintln!("Could not install Glass shortcut: {e}");
                std::process::exit(1)
            }
            println!("GNOME shortcut installed: Super+F12");
            true
        }
        _ => false,
    }
}

const MEDIA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const LIST: &str = "custom-keybindings";
const PREFIX: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
const KEY: &str = "<Super>F12";

fn settings(args: &[&str]) -> io::Result<String> {
    let out = Command::new("gsettings").args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn install() -> io::Result<()> {
    let exe = env::current_exe()?;
    let path = exe
        .to_str()
        .ok_or_else(|| io::Error::other("invalid executable path"))?;
    // GNOME parses the command with GLib shell quoting, then GSettings
    // parses a second, outer string as a GVariant.
    let cmd = format!("'{}' --toggle", path.replace('\'', "'\"'\"'"));
    let value = format!("\"{}\"", cmd.replace('\\', "\\\\").replace('"', "\\\""));
    let original = settings(&["get", MEDIA, LIST])?;
    let paths = original
        .strip_prefix("@as ")
        .unwrap_or(&original)
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| io::Error::other("invalid shortcut list"))?;
    let target = format!("{PREFIX}glass/");
    let schema = format!("{MEDIA}.custom-keybinding:{target}");
    for item in paths.split(',').filter(|s| !s.trim().is_empty()) {
        let entry = item.trim().trim_matches(['\'', '"']);
        let custom = format!("{MEDIA}.custom-keybinding:{entry}");
        let key = settings(&["get", &custom, "binding"])?;
        if entry == target {
            if settings(&["get", &schema, "name"])? == "'Glass'"
                && key == "'<Super>F12'"
                && settings(&["get", &schema, "command"])? == value
            {
                return Ok(());
            }
            return Err(io::Error::other(
                "Glass shortcut already exists. Edit it in GNOME Settings.",
            ));
        }
        if key.to_ascii_lowercase().contains("<super>f12") {
            return Err(io::Error::other("Super+F12 is already bound"));
        }
    }
    if settings(&["list-recursively"])?
        .to_ascii_lowercase()
        .contains("<super>f12")
    {
        return Err(io::Error::other("Super+F12 is already bound"));
    }
    for field in ["name", "command", "binding"] {
        if settings(&["get", &schema, field])? != "''" {
            return Err(io::Error::other("existing shortcut data at the Glass path"));
        }
    }
    let sep = if paths.trim().is_empty() { "" } else { ", " };
    let updated = format!("[{paths}{sep}'{target}']");
    let result = (|| {
        settings(&["set", &schema, "name", "Glass"])?;
        settings(&["set", &schema, "command", &value])?;
        settings(&["set", &schema, "binding", KEY])?;
        if settings(&["get", MEDIA, LIST])? != original {
            return Err(io::Error::other(
                "shortcut list changed, retry installation",
            ));
        }
        settings(&["set", MEDIA, LIST, &updated])?;
        Ok(())
    })();
    if result.is_err() {
        for key in ["name", "command", "binding"] {
            let _ = settings(&["reset", &schema, key]);
        }
    }
    result
}
