//! Restore layout and directories only. Never persist terminal contents, command
//! lines, process state, environment variables or titles supplied by the PTY.
use crate::{
    App, Shell, Tab,
    config::Profile,
    core::{Session, is_shell},
};
use iced::widget::pane_grid::{Axis, Configuration, Node, State};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Workspace {
    slot: Option<Slot>,
    last: String,
}

struct Slot {
    _lock: File,
    path: PathBuf,
}

impl Slot {
    // Keep the lock on a separate inode so a rename cannot release it.
    fn acquire() -> io::Result<Self> {
        let dir = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .ok_or_else(|| io::Error::other("No state directory"))?
            .join("glass");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        for n in 0..128 {
            let path = dir.join(format!("workspace-{n}.toml"));
            let lock = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(path.with_extension("lock"))?;
            match lock.try_lock() {
                Ok(()) => return Ok(Self { _lock: lock, path }),
                Err(fs::TryLockError::WouldBlock) => continue,
                Err(fs::TryLockError::Error(e)) => return Err(e),
            }
        }
        Err(io::Error::other("No free workspace slot"))
    }
    fn write(&self, text: &str) -> io::Result<()> {
        let tmp = self.path.with_extension("tmp");
        match fs::remove_file(&tmp) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(tmp, &self.path)
    }
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    active: usize,
    tabs: Vec<SavedTab>,
}
#[derive(Serialize, Deserialize)]
struct SavedTab {
    pinned: bool,
    name: Option<String>,
    layout: Layout,
}
#[derive(Serialize, Deserialize)]
enum Layout {
    Pane {
        profile: String,
        cwd: Option<String>,
        focused: bool,
    },
    Split {
        vertical: bool,
        ratio: f32,
        a: Box<Layout>,
        b: Box<Layout>,
    },
}

impl Layout {
    fn capture(app: &App, tab: &Tab, node: &Node) -> Self {
        match node {
            Node::Pane(p) => {
                let id = tab.panes.panes[p];
                let shell = &app.shells[&id];
                Self::Pane {
                    profile: shell.name.clone(),
                    cwd: shell.session.cwd(),
                    focused: tab.focus == id,
                }
            }
            Node::Split {
                axis, ratio, a, b, ..
            } => Self::Split {
                vertical: *axis == Axis::Vertical,
                ratio: *ratio,
                a: Box::new(Self::capture(app, tab, a)),
                b: Box::new(Self::capture(app, tab, b)),
            },
        }
    }
    fn open(
        self,
        app: &App,
        shells: &mut HashMap<usize, Shell>,
        focus: &mut usize,
    ) -> Result<Configuration<usize>, String> {
        match self {
            Self::Pane {
                profile,
                cwd,
                focused,
            } => {
                if shells.len() >= 128 {
                    return Err("Workspace exceeds 128 panes".into());
                }
                // Resolve names against today's trusted configuration. A changed
                // or missing profile must never replay an arbitrary executable.
                let mut p = app
                    .cfg
                    .profiles
                    .iter()
                    .find(|p| p.name == profile && is_shell(p))
                    .or_else(|| app.cfg.profiles.iter().find(|p| is_shell(p)))
                    .cloned()
                    .unwrap_or_else(|| Profile {
                        name: "sh".into(),
                        command: "/bin/sh".into(),
                        ..Profile::default()
                    });
                p.cwd = cwd
                    .filter(|s| Path::new(s).is_absolute() && Path::new(s).is_dir())
                    .unwrap_or_else(|| "~".into());
                let session = Session::new(
                    &p,
                    app.cfg.scrollback.lines,
                    app.cfg.osc52,
                    app.cfg.scrollback.memory_mb,
                    app.cfg.glass_prompt,
                )?;
                let id = app.next + shells.len();
                if focused {
                    *focus = id
                }
                shells.insert(
                    id,
                    Shell {
                        session,
                        title: p.name.clone(),
                        name: p.name,
                        theme: p.theme,
                        info: Default::default(),
                    },
                );
                Ok(Configuration::Pane(id))
            }
            Self::Split {
                vertical,
                ratio,
                a,
                b,
            } => {
                if !ratio.is_finite() {
                    return Err("Invalid workspace split".into());
                }
                Ok(Configuration::Split {
                    axis: if vertical {
                        Axis::Vertical
                    } else {
                        Axis::Horizontal
                    },
                    ratio: ratio.clamp(0.01, 0.99),
                    a: Box::new(a.open(app, shells, focus)?),
                    b: Box::new(b.open(app, shells, focus)?),
                })
            }
        }
    }
}

impl App {
    pub(crate) fn busy(&self, id: usize) -> bool {
        self.shells.get(&id).is_some_and(|s| s.session.busy())
    }

    pub(crate) fn restore_workspace(&mut self) {
        if !self.cfg.restore_session {
            return;
        }
        if let Err(e) = self.load_snapshot() {
            self.error = Some(format!("Could not restore workspace: {e}"));
        }
    }

    fn load_snapshot(&mut self) -> Result<(), String> {
        let slot = Slot::acquire().map_err(|e| e.to_string())?;
        let data = fs::read_to_string(&slot.path);
        self.workspace.slot = Some(slot);
        let data = match data {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        let snapshot: Snapshot = toml::from_str(&data).map_err(|e| e.to_string())?;
        if snapshot.tabs.is_empty() {
            return Ok(());
        }
        let mut tabs = Vec::new();
        let mut shells = HashMap::new();
        for saved in snapshot.tabs {
            let id = self.next + shells.len();
            let mut focus = id;
            let panes =
                State::with_configuration(saved.layout.open(self, &mut shells, &mut focus)?);
            tabs.push(Tab {
                id,
                focus,
                panes,
                name: saved.name,
                pinned: saved.pinned,
                broadcast: false,
            });
        }
        self.index = snapshot.active.min(tabs.len() - 1);
        self.next += shells.len();
        self.tabs = tabs;
        self.shells = shells;
        self.workspace.last = data;
        Ok(())
    }

    pub(crate) fn save_workspace(&mut self) {
        if !self.cfg.restore_session || self.tabs.is_empty() {
            return;
        }
        if let Err(e) = self.write_snapshot() {
            self.error = Some(format!("Could not save workspace: {e}"));
        }
    }

    fn write_snapshot(&mut self) -> io::Result<()> {
        if self.workspace.slot.is_none() {
            self.workspace.slot = Some(Slot::acquire()?);
        }
        let snapshot = Snapshot {
            active: self.index,
            tabs: self
                .tabs
                .iter()
                .map(|tab| SavedTab {
                    pinned: tab.pinned,
                    name: tab.name.clone(),
                    layout: Layout::capture(self, tab, tab.panes.layout()),
                })
                .collect(),
        };
        let text = toml::to_string(&snapshot).map_err(io::Error::other)?;
        if text != self.workspace.last {
            self.workspace.slot.as_ref().unwrap().write(&text)?;
            self.workspace.last = text;
        }
        Ok(())
    }
}
