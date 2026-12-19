use std::{env, fs, process::Command, sync::LazyLock};

pub static LITE: LazyLock<bool> = LazyLock::new(|| {
    match env::args().nth(1).as_deref() {
        Some("--lite") => return true,
        Some("--full") => return false,
        _ => {}
    }
    let model = fs::read_to_string("/sys/class/dmi/id/product_name")
        .unwrap_or_default()
        .to_lowercase();
    [
        "virtualbox",
        "vmware",
        "kvm",
        "qemu",
        "virtual machine",
        "parallels",
    ]
    .iter()
    .any(|s| model.contains(s))
        || fs::read_to_string("/proc/cpuinfo").is_ok_and(|s| {
            s.lines()
                .find(|l| l.starts_with("flags"))
                .is_some_and(|l| l.split_whitespace().any(|f| f == "hypervisor"))
        })
});

pub fn init() {
    use std::os::unix::process::CommandExt;
    let arg = env::args().nth(1);
    match arg.as_deref() {
        Some("--version" | "-V") => {
            println!("Glass {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0)
        }
        Some("--update" | "--check-update") => {
            if let Err(e) = update(arg.as_deref() == Some("--update")) {
                eprintln!("Glass update failed. {e}");
                std::process::exit(1)
            }
            std::process::exit(0)
        }
        _ => {}
    }
    // Select the backend before any graphics or worker threads start.
    if *LITE && env::var_os("ICED_BACKEND").is_none() {
        let err = Command::new(env::current_exe().unwrap())
            .args(env::args_os().skip(1))
            .env("ICED_BACKEND", "tiny-skia")
            .env("GLASS_AUTO_BACKEND", "1")
            .exec();
        eprintln!("Could not enable software rendering. {err}");
    }
}

fn gh(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gh")
        .args(args)
        .output()
        .map_err(|e| format!("Install GitHub CLI and run gh auth login. {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
fn version(s: &str) -> Result<[u32; 3], String> {
    s.split('.')
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| format!("Unexpected version {s}"))
}
fn update(install: bool) -> Result<(), String> {
    let current = env!("CARGO_PKG_VERSION");
    let sha = gh(&[
        "api",
        "--hostname",
        "github.com",
        "repos/uvsser/glass/commits/main",
        "--jq",
        ".sha",
    ])?;
    if sha.len() != 40 || !sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid GitHub revision".into());
    }
    let manifest = gh(&[
        "api",
        "--hostname",
        "github.com",
        "-H",
        "Accept: application/vnd.github.raw+json",
        &format!("repos/uvsser/glass/contents/Cargo.toml?ref={sha}"),
    ])?;
    let doc = manifest.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let latest = doc
        .get("package")
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .ok_or("Missing package version")?;
    println!("Installed {current} · GitHub {latest}");
    if version(latest)? <= version(current)? {
        println!("Glass is up to date.");
        return Ok(());
    }
    if !install {
        println!("Run glass --update to install.");
        return Ok(());
    }
    let io = |e: std::io::Error| e.to_string();
    let home = env::var_os("HOME").ok_or("Missing HOME")?;
    let cargo = env::var_os("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(&home).join(".cargo"));
    if env::current_exe().map_err(io)? != cargo.join("bin/glass").canonicalize().unwrap_or_default()
    {
        return Err(
            "Use ./install.sh for a per-user installation or update through your package manager."
                .into(),
        );
    }
    let tmp = tempfile::tempdir().map_err(io)?;
    let file = fs::File::create(tmp.path().join("source.tar.gz")).map_err(io)?;
    let status = Command::new("gh")
        .args([
            "api",
            "--hostname",
            "github.com",
            &format!("repos/uvsser/glass/tarball/{sha}"),
        ])
        .stdout(file)
        .status()
        .map_err(io)?;
    if !status.success() {
        return Err("Could not download source archive".into());
    }
    let status = Command::new("tar")
        .current_dir(tmp.path())
        .args(["-xzf", "source.tar.gz", "--strip-components=1"])
        .status()
        .map_err(io)?;
    if !status.success() {
        return Err("Could not extract source archive".into());
    }
    let cache = env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(home).join(".cache"));
    let status = Command::new("sh")
        .arg("install.sh")
        .current_dir(tmp.path())
        .env("CARGO_TARGET_DIR", cache.join("glass/build"))
        .status()
        .map_err(io)?;
    if !status.success() {
        return Err("Installer exited unsuccessfully".into());
    }
    println!("Installed Glass {latest}. Open a new window to use it.");
    Ok(())
}
