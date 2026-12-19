//! One PTY and one independently parsed grid per pane.
use crate::config::Profile;
use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::Dimensions,
    term::{Config, Osc52, TermMode},
    vte::ansi::Processor,
};
use iced::keyboard::{Key, Modifiers, key::Named};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    io::{ErrorKind, Read, Write},
    os::fd::{AsRawFd, BorrowedFd},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    thread,
    time::Instant,
};

struct Size(PtySize);

impl Dimensions for Size {
    fn columns(&self) -> usize {
        self.0.cols.into()
    }
    fn screen_lines(&self) -> usize {
        self.0.rows.into()
    }
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
}

pub struct Listener {
    input: Sender<Vec<u8>>,
    events: SyncSender<Event>,
    notify: Arc<AtomicBool>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => {
                let _ = self.input.send(text.into_bytes());
            }
            Event::MouseCursorDirty | Event::Wakeup => {}
            // Never let a flood of bells or title changes block the parser.
            other => {
                if self.events.try_send(other).is_ok() {
                    self.notify.store(true, Ordering::Release);
                }
            }
        }
    }
}

fn invalidate(dirty: &AtomicBool) {
    if !dirty.swap(true, Ordering::AcqRel) {
        crate::wake();
    }
}

pub struct Session {
    _prompt: Option<tempfile::TempDir>,
    pub term: Arc<Mutex<Term<Listener>>>,
    master: Box<dyn MasterPty + Send>,
    child: Option<Box<dyn Child + Send + Sync>>,
    input: Sender<Vec<u8>>,
    events: Receiver<Event>,
    dirty: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    size: PtySize,
    history: std::cell::Cell<(usize, bool, usize)>,
    pub(crate) direct_command: bool,
    prompts: Arc<Mutex<std::collections::VecDeque<usize>>>,
    finished: Arc<AtomicBool>,
    status: Arc<Mutex<Option<i32>>>,
}

/// Only interactive system shells can be reopened automatically.
pub fn is_shell(profile: &Profile) -> bool {
    let path = std::path::Path::new(&profile.command);
    matches!(
        path.parent().and_then(|p| p.to_str()),
        Some("/bin" | "/usr/bin" | "/usr/local/bin")
    ) && matches!(
        path.file_name().and_then(|n| n.to_str()),
        Some("sh" | "bash" | "zsh" | "fish" | "nu" | "dash" | "ksh" | "tcsh" | "csh")
    ) && profile.args.iter().all(|arg| {
        matches!(
            arg.as_str(),
            "-l" | "-i" | "--login" | "--interactive" | "--norc" | "--noprofile"
        )
    })
}

impl Session {
    pub fn new(
        profile: &Profile,
        lines: usize,
        osc52: bool,
        memory_mb: usize,
        glass_prompt: bool,
    ) -> Result<Self, String> {
        let size = PtySize::default();
        let pair = native_pty_system()
            .openpty(size)
            .map_err(|e| e.to_string())?;
        // Own the read descriptor so the parser can wait for synchronized-output
        // deadlines without a second reader thread and a queue of copied chunks.
        let raw = pair
            .master
            .as_raw_fd()
            .ok_or("Missing Linux PTY descriptor")?;
        // SAFETY: pair.master owns this descriptor until after the clone completes.
        let fd = unsafe { BorrowedFd::borrow_raw(raw) }
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?;
        let mut reader = std::fs::File::from(fd);
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new(&profile.command);
        cmd.args(&profile.args);
        cmd.env("TERM", "xterm-256color");
        if std::env::var_os("GLASS_AUTO_BACKEND").is_some() {
            cmd.env_remove("GLASS_AUTO_BACKEND");
            cmd.env_remove("ICED_BACKEND");
        }
        cmd.env("COLORTERM", "truecolor");
        for (name, value) in &profile.env {
            cmd.env(name, value);
        }
        if !profile.cwd.is_empty() {
            let path = PathBuf::from(&profile.cwd);
            if let Ok(suffix) = path.strip_prefix("~") {
                let home = std::env::var_os("HOME").ok_or("HOME is unset")?;
                cmd.cwd(PathBuf::from(home).join(suffix));
            } else {
                cmd.cwd(path);
            }
        }
        let _prompt = if glass_prompt && profile.args.is_empty() {
            crate::prompt::setup(&mut cmd, &profile.command).map_err(|e| e.to_string())?
        } else {
            None
        };
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);

        let (input, writes) = mpsc::channel::<Vec<u8>>();
        let (events, rx) = mpsc::sync_channel(128);
        let visible = Arc::new(AtomicBool::new(true));
        let notify = Arc::new(AtomicBool::new(false));
        let listener = Listener {
            notify: notify.clone(),
            input: input.clone(),
            events,
        };
        let config = Self::options(lines, osc52, memory_mb, size.cols);
        let term = Arc::new(Mutex::new(Term::new(config, &Size(size), listener)));
        let dirty = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let prompts = Arc::new(Mutex::new(std::collections::VecDeque::new()));
        let finished = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(None));
        let session = Self {
            _prompt,
            status: status.clone(),
            history: std::cell::Cell::new((lines, osc52, memory_mb)),
            direct_command: !is_shell(profile),
            prompts: prompts.clone(),
            finished: finished.clone(),
            term: term.clone(),
            master: pair.master,
            child: Some(child),
            input,
            events: rx,
            dirty: dirty.clone(),
            visible: visible.clone(),
            ended: ended.clone(),
            size,
        };

        thread::spawn(move || {
            for bytes in writes {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
        });

        thread::spawn(move || {
            let mut scanner = crate::integration::PromptScanner::default();
            let mut parser: Processor = Processor::new();
            let mut buf = [0u8; 16384];
            loop {
                // Plain streams require just one blocking read. Never wait on I/O
                // with the grid locked, even for incomplete synchronized updates.
                if let Some(deadline) = parser.sync_timeout().sync_timeout() {
                    let timeout = deadline.saturating_duration_since(Instant::now());
                    let mut poll = libc::pollfd {
                        fd: reader.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    let ms = timeout.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32;
                    // SAFETY: poll points to one initialized entry and reader owns its fd.
                    let n = unsafe { libc::poll(&mut poll, 1, ms) };
                    if n < 0 {
                        if std::io::Error::last_os_error().kind() == ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                    if n == 0 || ms == 0 {
                        parser.stop_sync(&mut *term.lock().unwrap());
                        if visible.load(Ordering::Acquire) || notify.swap(false, Ordering::AcqRel) {
                            invalidate(&dirty);
                        }
                        continue;
                    }
                }
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let mut remaining = &buf[..n];
                {
                    let mut t = term.lock().unwrap();
                    while let Some(end) = scanner.next(remaining) {
                        parser.advance(&mut *t, &remaining[..end]);
                        remaining = &remaining[end..];
                        *status.lock().unwrap() = scanner.status;
                        let grid = t.grid();
                        let row = grid.history_size() + grid.cursor.point.line.0 as usize;
                        let mut marks = prompts.lock().unwrap();
                        if !marks.is_empty() {
                            finished.store(true, Ordering::Release);
                        }
                        if marks.back().is_some_and(|last| *last >= row) {
                            marks.clear();
                        }
                        if marks.len() >= 4096 {
                            marks.pop_front();
                        }
                        marks.push_back(row);
                    }
                    if !remaining.is_empty() {
                        parser.advance(&mut *t, remaining);
                    }
                }
                // Parse hidden output normally, but only wake the GUI for events
                // such as titles, bells, prompt completion or a visible pane.
                if notify.swap(false, Ordering::AcqRel)
                    || visible.load(Ordering::Acquire)
                    || finished.load(Ordering::Acquire)
                {
                    invalidate(&dirty);
                }
            }
            ended.store(true, Ordering::Release);
            invalidate(&dirty);
        });
        Ok(session)
    }

    fn options(lines: usize, osc52: bool, memory_mb: usize, columns: u16) -> Config {
        // Budget the backing cells at the current width. Combining characters
        // and hyperlinks may allocate additional storage outside the grid.
        let row_bytes =
            usize::from(columns) * std::mem::size_of::<alacritty_terminal::term::cell::Cell>() + 32;
        let max_rows = memory_mb.saturating_mul(1024 * 1024) / row_bytes;
        Config {
            scrolling_history: lines.min(max_rows),
            osc52: if osc52 {
                Osc52::OnlyCopy
            } else {
                Osc52::Disabled
            },
            ..Config::default()
        }
    }

    pub fn configure(&self, lines: usize, osc52: bool, memory_mb: usize) {
        self.history.set((lines, osc52, memory_mb));
        self.term.lock().unwrap().set_options(Self::options(
            lines,
            osc52,
            memory_mb,
            self.size.cols,
        ));
        invalidate(&self.dirty);
    }

    pub fn exit_status(&self) -> Option<i32> {
        *self.status.lock().unwrap()
    }
    /// Read only what the shell has actually drawn. Readline disables tty echo
    /// and draws input itself, so tracking key presses risks capturing secrets.
    pub fn visible_command(&self) -> Option<String> {
        use alacritty_terminal::index::{Column, Point};
        self.master.process_group_leader()?;
        if self.busy() {
            return None;
        }
        let term = self.term.lock().ok()?;
        let grid = term.grid();
        let cursor = grid.cursor.point;
        if term.mode().contains(TermMode::ALT_SCREEN)
            || grid.display_offset() != 0
            || cursor.column.0 == 0
        {
            return None;
        }
        // Suppress completions while editing inside a command.
        if (cursor.column.0..grid.columns()).any(|col| grid[cursor.line][Column(col)].c != ' ') {
            return None;
        }
        let line = term.bounds_to_string(
            Point::new(cursor.line, Column(0)),
            Point::new(cursor.line, Column(cursor.column.0 - 1)),
        );
        let offset = ["$ ", "# ", "% ", "> ", "❯ ", "➜ ", "λ ", "❱ ", "➤ ", "› "]
            .iter()
            .filter_map(|mark| line.rfind(mark).map(|i| i + mark.len()))
            .max()?;
        let command = &line[offset..];
        if command.is_empty()
            || command.starts_with(char::is_whitespace)
            || command.chars().any(char::is_control)
        {
            return None;
        }
        Some(command.to_string())
    }

    pub fn command_finished(&self) -> bool {
        self.finished.swap(false, Ordering::AcqRel)
    }

    pub fn previous_prompt(&self) {
        let mut term = self.term.lock().unwrap();
        let grid = term.grid();
        let top = grid.history_size() - grid.display_offset();
        let marks = self.prompts.lock().unwrap();
        if let Some(&row) = marks.iter().rev().find(|&&row| row < top) {
            term.scroll_display(alacritty_terminal::grid::Scroll::Delta((top - row) as i32));
        }
    }

    pub fn set_visible(&self, on: bool) {
        if self.visible.swap(on, Ordering::AcqRel) != on && on {
            invalidate(&self.dirty)
        }
    }

    pub fn dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
    pub fn drain(&mut self) -> Vec<Event> {
        // Observe EOF before draining so the final title or bell cannot race Exit.
        let ended = self.ended.swap(false, Ordering::AcqRel);
        let mut events: Vec<_> = self.events.try_iter().collect();
        if ended {
            events.push(Event::Exit);
        }
        events
    }
    pub fn mode(&self) -> TermMode {
        *self.term.lock().unwrap().mode()
    }
    /// Foreground process groups cover job-control shells. Also check children
    /// for shells without job control and background tasks.
    pub fn busy(&self) -> bool {
        let Some(pid) = self.child.as_ref().and_then(|c| c.process_id()) else {
            return false;
        };
        let Some(group) = self.master.process_group_leader() else {
            return false;
        };
        self.direct_command
            || group as u32 != pid
            || std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
                .is_ok_and(|children| !children.trim().is_empty())
    }
    pub fn cwd(&self) -> Option<String> {
        let pid = self.child.as_ref()?.process_id()?;
        std::fs::read_link(format!("/proc/{pid}/cwd"))
            .ok()?
            .into_os_string()
            .into_string()
            .ok()
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.clamp(2, u16::MAX as usize) as u16;
        let rows = rows.clamp(1, u16::MAX as usize) as u16;
        if self.size.cols == cols && self.size.rows == rows {
            return;
        }
        let new = PtySize {
            cols,
            rows,
            ..self.size
        };
        if self.master.resize(new).is_ok() {
            let (lines, osc52, mb) = self.history.get();
            let before = Self::options(lines, osc52, mb, self.size.cols);
            let after = Self::options(lines, osc52, mb, new.cols);
            let mut term = self.term.lock().unwrap();
            if after.scrolling_history < before.scrolling_history {
                term.set_options(after);
                term.resize(Size(new));
            } else {
                term.resize(Size(new));
                if after.scrolling_history != before.scrolling_history {
                    term.set_options(after);
                }
            }
            self.size = new;
            invalidate(&self.dirty);
        }
    }
    pub fn write(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.input.send(bytes);
        }
    }
    pub fn focus(&self, active: bool) {
        if self.mode().contains(TermMode::FOCUS_IN_OUT) {
            self.write(if active { b"\x1b[I" } else { b"\x1b[O" }.to_vec());
        }
    }
    pub fn paste(&self, text: &str) {
        let clean = text.replace(['\x1b', '\x03', '\u{9b}'], "");
        let data = if self.mode().contains(TermMode::BRACKETED_PASTE) {
            format!("\x1b[200~{clean}\x1b[201~")
        } else {
            clean.replace("\r\n", "\r").replace('\n', "\r")
        };
        self.write(data.into_bytes());
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // portable-pty allows a grace period on hangup. Never wait on the UI thread.
        if let Some(mut child) = self.child.take() {
            thread::spawn(move || {
                if let Ok(None) = child.try_wait() {
                    let _ = child.kill();
                }
                let _ = child.wait();
            });
        }
    }
}

/// Encode XTerm modifiers, cursor/application keys and text committed by the IME.
pub fn key(key: &Key, modifiers: Modifiers, text: Option<&str>, mode: TermMode) -> Vec<u8> {
    use Named::*;
    let ctrl = modifiers.control();
    let alt = modifiers.alt();
    let param = 1 + modifiers.shift() as u8 + 2 * alt as u8 + 4 * ctrl as u8;
    let mut bytes = match key.as_ref() {
        Key::Named(Enter) => vec![b'\r'],
        Key::Named(Backspace) => vec![if ctrl { 8 } else { 127 }],
        Key::Named(Tab) if modifiers.shift() => return b"\x1b[Z".to_vec(),
        Key::Named(Tab) => vec![b'\t'],
        Key::Named(Escape) => vec![27],
        Key::Named(Space) => vec![if ctrl { 0 } else { 32 }],
        Key::Named(named) => {
            let suffix = match named {
                ArrowUp => "A",
                ArrowDown => "B",
                ArrowRight => "C",
                ArrowLeft => "D",
                Home => "H",
                End => "F",
                F1 => "P",
                F2 => "Q",
                F3 => "R",
                F4 => "S",
                Insert => "2",
                Delete => "3",
                PageUp => "5",
                PageDown => "6",
                F5 => "15",
                F6 => "17",
                F7 => "18",
                F8 => "19",
                F9 => "20",
                F10 => "21",
                F11 => "23",
                F12 => "24",
                _ => return vec![],
            };
            return if suffix.as_bytes()[0].is_ascii_digit() {
                if param == 1 {
                    format!("\x1b[{suffix}~")
                } else {
                    format!("\x1b[{suffix};{param}~")
                }
            } else if param > 1 {
                format!("\x1b[1;{param}{suffix}")
            } else if mode.contains(TermMode::APP_CURSOR) || matches!(named, F1 | F2 | F3 | F4) {
                format!("\x1bO{suffix}")
            } else {
                format!("\x1b[{suffix}")
            }
            .into_bytes();
        }
        Key::Character(c) if ctrl && c.len() == 1 => match c.as_bytes()[0] {
            b' ' | b'2' => vec![0],
            b'3'..=b'7' => vec![c.as_bytes()[0] - b'3' + 27],
            b'8' | b'?' => vec![127],
            ch @ (b'@'..=b'_' | b'a'..=b'z') => vec![ch & 31],
            _ => text.unwrap_or(c).as_bytes().to_vec(),
        },
        Key::Character(c) => text.unwrap_or(c).as_bytes().to_vec(),
        Key::Unidentified => text.unwrap_or_default().as_bytes().to_vec(),
    };
    if alt && !bytes.is_empty() {
        bytes.insert(0, 27);
    }
    bytes
}
