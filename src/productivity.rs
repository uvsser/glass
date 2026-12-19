use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, os::unix::fs::OpenOptionsExt};
#[derive(Default)]
pub struct Info {
    pub since: Option<Instant>,
    pub status: &'static str,
    pub suggestion: String,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    pub ssh: BTreeMap<String, String>,
    pub snippets: BTreeMap<String, String>,
}
impl Library {
    fn path() -> std::path::PathBuf {
        Config::path().with_file_name("tools.toml")
    }
    fn load() -> Result<Self, String> {
        match fs::read_to_string(Self::path()) {
            Ok(text) => toml::from_str(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn store(&self) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        let path = Self::path();
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .mode(0o600)
            .write(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let result = f
            .write_all(text.as_bytes())
            .and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result.map_err(|e| e.to_string())
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    Actions,
    History,
    Ssh,
    Snippets,
}
#[derive(Debug, Clone)]
pub enum Msg {
    Page(Page),
    Name(String),
    Value(String),
    Save,
    Delete(String),
    Use(String),
    Edit(String, String),
    Confirm,
    Case,
    Regex,
    Git(usize, String),
    History(std::sync::Arc<[String]>),
    Suggest,
    Paste,
}
#[derive(Default)]
pub struct Tools {
    pub zen: bool,
    pub detach: bool,
    pub closed: Option<(usize, Instant)>,
    split: Option<(usize, pane_grid::Split, f32, f32, Instant)>,
    pub page: Page,
    pub history: std::sync::Arc<[String]>,
    pub library: Library,
    pub name: String,
    pub value: String,
    pub case: bool,
    pub regex: bool,
    pub git: String,
    pub git_id: Option<usize>,
    checking: bool,
    pub closing: Vec<usize>,
    quit: bool,
    pub running: bool,
    pub paste: Option<(usize, String)>,
}
impl Tools {
    pub fn reset_workers(&mut self) {
        self.checking = false;
    }
    pub fn animating(&self) -> bool {
        self.closed.is_some() || self.split.is_some()
    }
    pub fn entries(&self) -> &BTreeMap<String, String> {
        if self.page == Page::Ssh {
            &self.library.ssh
        } else {
            &self.library.snippets
        }
    }
}
pub fn quote(path: &str) -> String {
    format!("'{}' ", path.replace('\'', "'\"'\"'"))
}
fn valid_host(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._-:[]".contains(c))
}
fn worker<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(f());
    });
    Task::run(rx, |m| m)
}
impl App {
    pub fn pattern(&self) -> String {
        let q = if self.util.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        format!("{}{q}", if self.util.case { "(?-i)" } else { "(?i)" })
    }
    pub fn utility(&mut self, name: &str) -> Task<Message> {
        let tab = &mut self.tabs[self.index];
        match name {
            "detach_tab" => return Task::done(Message::Detach(tab.id)),
            "zen" => self.util.zen = !self.util.zen,
            "broadcast" => {
                if tab.panes.len() > 1 {
                    tab.broadcast = !tab.broadcast
                } else {
                    self.error = Some("Split this tab before broadcasting".into())
                }
            }
            "zoom_pane" => {
                if tab.panes.maximized().is_some() {
                    tab.panes.restore()
                } else if tab.panes.len() > 1 {
                    let pane = *tab.panes.iter().find(|(_, p)| **p == tab.focus).unwrap().0;
                    tab.panes.maximize(pane)
                }
            }
            "history" | "tools" | "snippets" | "ssh" => {
                return self.tools_update(Msg::Page(match name {
                    "history" => Page::History,
                    "snippets" => Page::Snippets,
                    "ssh" => Page::Ssh,
                    _ => Page::Actions,
                }));
            }
            _ => {}
        }
        Task::none()
    }
    pub fn request_close(&mut self, ids: Vec<usize>, quit: bool) -> Task<Message> {
        self.util.paste = None;
        self.util.closing = ids;
        self.util.quit = quit;
        if self.util.closing.iter().any(|&id| self.busy(id)) {
            return self.handle(Message::Panel(Some(Panel::Confirm)));
        }
        self.tools_update(Msg::Confirm)
    }
    pub fn tools_update(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Page(page) => {
                self.panel = Some(Panel::Tools);
                self.util.page = page;
                self.query.clear();
                self.util.name.clear();
                self.util.value.clear();
                match Library::load() {
                    Ok(lib) => self.util.library = lib,
                    Err(e) => self.error = Some(e),
                }
                if page == Page::History {
                    return Task::batch([operation::focus("filter"), Self::read_history()]);
                }
                if page != Page::Actions {
                    return operation::focus("entry");
                }
            }
            Msg::Confirm => {
                self.panel = None;
                if self.util.quit {
                    self.commit_preview();
                    self.save_workspace();
                    return window::close(self.window);
                }
                let ids = std::mem::take(&mut self.util.closing);
                return Task::batch(ids.into_iter().map(|p| self.close(p)));
            }
            Msg::Case => self.util.case = !self.util.case,
            Msg::Regex => self.util.regex = !self.util.regex,
            Msg::Name(s) => self.util.name = s,
            Msg::Value(s) => self.util.value = s,
            Msg::Edit(n, v) => {
                self.util.name = n;
                self.util.value = v;
                return operation::focus("entry");
            }
            Msg::Delete(_) | Msg::Save => {
                let mut lib = match Library::load() {
                    Ok(lib) => lib,
                    Err(e) => {
                        self.error = Some(e);
                        return Task::none();
                    }
                };
                let ssh = self.util.page == Page::Ssh;
                let entries = if ssh { &mut lib.ssh } else { &mut lib.snippets };
                if let Msg::Delete(n) = m {
                    entries.remove(&n);
                } else {
                    let n = self.util.name.trim();
                    let v = self.util.value.trim();
                    if n.is_empty()
                        || v.is_empty()
                        || v.chars().any(char::is_control)
                        || (ssh && !valid_host(v))
                    {
                        self.error=Some("Enter a name and a single line. SSH accepts user@host or a config alias.".into());
                        return Task::none();
                    }
                    entries.insert(n.into(), v.into());
                }
                match lib.store() {
                    Ok(()) => {
                        self.util.library = lib;
                        self.util.name.clear();
                        self.util.value.clear();
                        self.error = None
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Msg::Use(s) => {
                if self.util.page == Page::Ssh {
                    if !valid_host(&s) {
                        self.error = Some("Invalid destination".into());
                        return Task::none();
                    }
                    self.cfg.profiles.push(config::Profile {
                        name: s.clone(),
                        command: "/usr/bin/ssh".into(),
                        args: vec!["--".into(), s],
                        ..Default::default()
                    });
                    self.spawn(None, Some(self.cfg.profiles.len() - 1));
                    self.cfg.profiles.pop();
                } else if !s.chars().any(char::is_control) {
                    self.send_paste(self.pane_id(), &s);
                    self.panel = None;
                }
            }
            Msg::Git(id, s) => {
                self.util.checking = false;
                self.util.git_id = Some(id);
                self.util.git = s
            }
            Msg::History(v) => {
                self.util.history = v;
                self.refresh_hint()
            }
            Msg::Paste => {
                if let Some((id, text)) = self.util.paste.take()
                    && self.shells.contains_key(&id)
                {
                    self.send_paste(id, &text)
                }
                self.panel = None;
            }
            Msg::Suggest => {
                let mut cfg = self.cfg.clone();
                cfg.suggestions = !cfg.suggestions;
                return self.handle(Message::Change(Box::new(cfg)));
            }
        }
        Task::none()
    }
    pub fn read_history() -> Task<Message> {
        worker(|| Message::Util(Msg::History(history::load().into())))
    }
    pub fn tick(&mut self) -> Task<Message> {
        let mut changed = std::mem::take(&mut self.maintenance);
        if !changed && !self.util.running {
            return Task::none();
        }
        self.util.running = false;
        let active = self.pane_id();
        for (&id, s) in &mut self.shells {
            if !changed && s.info.since.is_none() {
                continue;
            }
            if s.session.busy() {
                // Direct programs signal EOF themselves. Only poll shell jobs.
                self.util.running |= !s.session.direct_command;
                s.info.suggestion.clear();
                s.info.since.get_or_insert_with(Instant::now);
                s.info.status = "● ";
            } else if let Some(t) = s.info.since.take() {
                changed = true;
                s.info.status = "✓ ";
                if t.elapsed().as_secs() >= 10
                    && (id != active || !self.focused)
                    && self.last_alert.is_none_or(|t| t.elapsed().as_secs() > 1)
                {
                    self.last_alert = Some(Instant::now());
                    let title = s.name.clone();
                    std::thread::spawn(move || {
                        let _ = std::process::Command::new("notify-send")
                            .args(["--app-name=Glass", "--", "Command finished", &title])
                            .status();
                    });
                }
            }
        }
        if changed {
            self.save_workspace();
            if self.cfg.git_status && self.util.checking {
                self.maintenance = true;
            }
            if self.cfg.git_status
                && !self.minimized
                && !self.util.checking
                && let Some(cwd) = self.active().session.cwd()
            {
                self.util.checking = true;
                return worker(move || Message::Util(Msg::Git(active, history::git(cwd))));
            }
        }
        Task::none()
    }
    pub fn refresh_hint(&mut self) {
        let id = self.pane_id();
        let shell = self.shells.get_mut(&id).unwrap();
        shell.info.suggestion.clear();
        if self.cfg.suggestions
            && !self.tabs[self.index].broadcast
            && let Some(prefix) = shell.session.visible_command()
            && prefix.len() >= 2
            && let Some(h) = self
                .util
                .history
                .iter()
                .find_map(|h| h.strip_prefix(&prefix).filter(|s| !s.is_empty()))
        {
            shell.info.suggestion = h.to_owned();
        }
    }
    pub fn targets(&self, id: usize) -> Vec<usize> {
        let tab = &self.tabs[self.index];
        if tab.broadcast && tab.focus == id {
            tab.panes.iter().map(|(_, p)| *p).collect()
        } else {
            vec![id]
        }
    }
    pub fn send_paste(&self, id: usize, s: &str) {
        for p in self.targets(id) {
            self.shells[&p].session.paste(s)
        }
    }
    pub fn send_key(&mut self, data: Vec<u8>, k: &Key, m: keyboard::Modifiers) {
        let id = self.pane_id();
        let suffix = std::mem::take(&mut self.shells.get_mut(&id).unwrap().info.suggestion);
        if *k == Key::Named(Named::ArrowRight)
            && m.is_empty()
            && !suffix.is_empty()
            && self.active().session.visible_command().is_some()
        {
            self.active().session.paste(&suffix);
            return;
        }
        for p in self.targets(id) {
            self.shells[&p].session.write(data.clone())
        }
    }
    pub fn drag_tab(&mut self, pos: iced::Point) {
        let Some(id) = self.drag else { return };
        self.util.detach = pos.y > 65. || pos.y < -10.;
        if self.util.detach {
            return;
        }
        let (room, count, pinned, first, width) = self.tab_geometry();
        if pos.x > room + 20. {
            return;
        }
        let slot = (((pos.x - 12.) / (width + 4.)) as usize).min(count - 1);
        let i = if slot < pinned {
            slot
        } else {
            first + slot - pinned
        };
        if id == self.tabs[self.index].id && self.tabs[i].pinned == self.tabs[self.index].pinned {
            let t = self.tabs.remove(self.index);
            self.tabs.insert(i, t);
            self.index = i;
        }
    }
    pub fn resize_split(&mut self, e: pane_grid::ResizeEvent) {
        fn ratio(n: &pane_grid::Node, key: pane_grid::Split) -> Option<f32> {
            if let pane_grid::Node::Split {
                id, ratio: r, a, b, ..
            } = n
            {
                if *id == key {
                    Some(*r)
                } else {
                    ratio(a, key).or_else(|| ratio(b, key))
                }
            } else {
                None
            }
        }
        let t = &mut self.tabs[self.index];
        if self.cfg.reduced() {
            t.panes.resize(e.split, e.ratio)
        } else if let Some(r) = ratio(t.panes.layout(), e.split) {
            self.util.split = Some((t.id, e.split, r, e.ratio, Instant::now()));
            t.panes.resize(e.split, r + (e.ratio - r) * 0.65);
        }
    }
    pub fn animate(&mut self) {
        if self
            .util
            .closed
            .is_some_and(|(_, t)| self.slide_progress(t) >= 1. || self.cfg.reduced())
        {
            self.util.closed = None
        }
        if let Some((id, key, r, target, start)) = self.util.split {
            let p = (start.elapsed().as_secs_f32() / 0.075).min(1.);
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                t.panes
                    .resize(key, target + (r - target) * 0.35 * (1. - p).powi(3))
            }
            if p >= 1. {
                self.util.split = None
            }
        }
    }
}
