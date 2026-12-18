//! Bounded, read-only shell history and repository summaries.
use std::{
    collections::{HashSet, VecDeque},
    env,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, UNIX_EPOCH},
};

const TAIL: u64 = 1 << 20;
const COUNT: usize = 4000;

fn tail(path: &PathBuf) -> Option<(String, u64)> {
    if !path.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let stamp = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let start = meta.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    let first = if start == 0 {
        0
    } else {
        bytes.iter().position(|b| *b == b'\n')? + 1
    };
    Some((String::from_utf8_lossy(&bytes[first..]).into_owned(), stamp))
}

fn fish_command(s: &str) -> Option<String> {
    let mut result = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                '\\' => result.push('\\'),
                'n' => return None, // Avoid pasting a multi-command sequence.
                other => {
                    result.push('\\');
                    result.push(other)
                }
            }
        } else {
            result.push(c)
        }
    }
    Some(result)
}

/// Newest first, comparing embedded timestamps and falling back to file mtime.
pub fn load() -> Vec<String> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let zsh = env::var_os("ZDOTDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone());
    let mut sources = vec![
        home.join(".bash_history"),
        zsh.join(".zsh_history"),
        zsh.join(".zhistory"),
        data.join("fish/fish_history"),
    ];
    if let Some(custom) = env::var_os("HISTFILE").map(PathBuf::from)
        && custom.is_absolute()
        && !sources.contains(&custom)
    {
        sources.push(custom)
    }
    let mut entries = Vec::new();
    for path in sources {
        let Some((text, mtime)) = tail(&path) else {
            continue;
        };
        let fish = path.ends_with("fish_history");
        let mut recent = VecDeque::new();
        let mut stamp = None;
        let mut lines = text.lines().peekable();
        let mut continued = false;
        while let Some(line) = lines.next() {
            let mut cmd = line;
            if fish {
                let Some(s) = line.strip_prefix("- cmd: ") else {
                    continue;
                };
                cmd = s;
                stamp = lines
                    .peek()
                    .and_then(|s| s.trim().strip_prefix("when: ")?.parse::<u64>().ok());
            } else if let Some(time) = line.strip_prefix('#').and_then(|s| s.parse::<u64>().ok()) {
                stamp = Some(time);
                continue;
            } else if let Some((prefix, body)) =
                line.strip_prefix(": ").and_then(|s| s.split_once(';'))
                && let Some((time, duration)) = prefix.split_once(':')
                && duration.parse::<u64>().is_ok()
                && let Ok(t) = time.parse::<u64>()
            {
                cmd = body;
                stamp = Some(t);
            }
            let time = stamp.take().unwrap_or(mtime);
            let skip = continued;
            continued = !fish && cmd.ends_with('\\') && !cmd.ends_with("\\\\");
            if skip
                || continued
                || cmd.len() > 4096
                || cmd.trim().is_empty()
                || cmd.contains(char::is_control)
                || cmd.contains('�')
            {
                continue;
            }
            let command = if fish {
                let Some(value) = fish_command(cmd) else {
                    continue;
                };
                value
            } else {
                cmd.to_owned()
            };
            if recent.len() == COUNT * 2 {
                recent.pop_front();
            }
            recent.push_back((time, command));
        }
        entries.extend(recent);
    }
    // Stable sort keeps history order within a timestamp.
    entries.sort_by_key(|(time, _)| *time);
    let mut seen = HashSet::new();
    entries
        .into_iter()
        .rev()
        .map(|(_, cmd)| cmd)
        .filter(|cmd| seen.insert(cmd.clone()))
        .take(COUNT)
        .collect()
}

/// Case-insensitive subsequence matching without allocating intermediate strings.
pub fn matches(query: &str, line: &str) -> bool {
    let mut chars = line.chars().flat_map(char::to_lowercase);
    query
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .all(|needle| chars.any(|ch| ch == needle))
}

fn summary(text: &str) -> String {
    let mut branch = "";
    let mut oid = "";
    let mut count = 0;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("# branch.head ") {
            branch = value
        } else if let Some(value) = line.strip_prefix("# branch.oid ") {
            oid = value
        } else if !line.starts_with('#') {
            count += 1
        }
    }
    if branch == "(detached)" {
        branch = oid.get(..8).unwrap_or(oid)
    }
    if branch.is_empty() || branch.contains(char::is_control) {
        return String::new();
    }
    let mut name: String = branch.chars().take(32).collect();
    if name.len() < branch.len() {
        name.push('…')
    }
    if count == 0 {
        format!("{name} · clean")
    } else {
        format!("{name} · {count} changed")
    }
}

/// Run on a worker. Bound output and kill slow checks on large working trees.
pub fn git(cwd: String) -> String {
    let Ok(mut child) = Command::new("git")
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain=v2",
            "--branch",
            "--no-ahead-behind",
            "--ignore-submodules=all",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return String::new();
    };
    let stdout = child.stdout.take().expect("piped git output");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if stdout.take(TAIL + 1).read_to_end(&mut bytes).is_ok() && bytes.len() <= TAIL as usize {
            let _ = tx.send(bytes);
        }
    });
    let deadline = std::time::Instant::now() + Duration::from_millis(800);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                if let Ok(bytes) =
                    rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                {
                    return summary(&String::from_utf8_lossy(&bytes));
                }
                break;
            }
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    String::new()
}
