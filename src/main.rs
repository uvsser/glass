mod config;
mod custom;
mod desktop;
mod history;
mod productivity;
mod prompt;
mod quick;
mod runtime;
mod workspace;
use desktop::Desktop;
mod controls;
mod core;
mod fonts;
mod grid;
mod integration;
mod ui;

use alacritty_terminal::{
    event::Event as TerminalEvent,
    grid::Scroll,
    index::{Boundary, Direction, Side},
    selection::{Selection, SelectionType},
    term::search::RegexSearch,
};
use config::Config;
use core::Session;
use iced::{
    Color, Size, Subscription, Task, clipboard,
    keyboard::{self, Key, key::Named},
    widget::{
        operation,
        pane_grid::{self, Axis},
    },
    window,
};
use std::{collections::HashMap, sync::LazyLock, time::Instant};

static SIGNAL: LazyLock<(async_channel::Sender<()>, async_channel::Receiver<()>)> =
    LazyLock::new(|| async_channel::bounded(1));
fn wake() {
    let _ = SIGNAL.0.try_send(());
}

fn main() -> iced::Result {
    if std::env::args().nth(1).as_deref() == Some("--integration") {
        match std::env::args()
            .nth(2)
            .as_deref()
            .and_then(integration::script)
        {
            Some(script) => print!("{script}"),
            None => {
                eprintln!("Usage: glass --integration bash|zsh|fish|nu");
                std::process::exit(2)
            }
        }
        return Ok(());
    }
    if quick::toggle_existing() {
        return Ok(());
    }
    runtime::init();
    fonts::init();
    iced::daemon(Desktop::boot, Desktop::update, Desktop::view)
        .title(|d: &Desktop, id| d.title(id))
        .theme(|_: &Desktop, _| {
            iced::Theme::custom(
                "Glass",
                iced::theme::Palette {
                    primary: ui::BLUE,
                    background: ui::BASE,
                    ..iced::theme::Palette::DARK
                },
            )
        })
        .style(|_, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::WHITE,
        })
        .executor::<runtime::Executor>()
        .subscription(Desktop::subscriptions)
        .run()
}
struct Tab {
    broadcast: bool,
    id: usize,
    pinned: bool,
    name: Option<String>,
    panes: pane_grid::State<usize>,
    focus: usize,
}
struct Shell {
    info: productivity::Info,
    session: Session,
    title: String,
    name: String,
    theme: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Panel {
    Tools,
    Confirm,
    Settings,
    Search,
    Palette,
    Menu,
    Tabs,
    About,
    Context(f32, f32),
    TabMenu(usize, usize),
    Rename(usize),
}
#[derive(Debug, Clone, Copy)]
enum FileAction {
    ImportFont,
    ImportTheme,
    ExportTheme,
}
impl FileAction {
    async fn choose(self) -> Message {
        let dialog = rfd::AsyncFileDialog::new();
        let file = match self {
            Self::ImportFont => {
                dialog
                    .set_title("Choose a monospace font")
                    .add_filter("Font", &["ttf", "otf", "ttc"])
                    .pick_file()
                    .await
            }
            Self::ImportTheme => {
                dialog
                    .set_title("Import a theme")
                    .add_filter("Glass theme", &["toml"])
                    .pick_file()
                    .await
            }
            Self::ExportTheme => {
                dialog
                    .set_title("Export theme")
                    .set_file_name("glass-theme.toml")
                    .save_file()
                    .await
            }
        };
        Message::Chosen(self, file.map(|f| f.path().to_owned()))
    }
}
#[derive(Debug, Clone)]
enum Message {
    Custom(custom::Msg),
    Util(productivity::Msg),
    Tick,
    NewWindow,
    Minimized(bool),
    Exited(usize),
    Detach(usize),
    Begin(usize),
    Move(iced::Point),
    Release,
    Dark(bool),
    Wake,
    Resize(usize, usize, usize),
    Focus(usize),
    Copy(String),
    Paste(usize),
    Primary(usize),
    Ime(usize, String),
    Pasted(usize, Option<String>),
    Key(Key, keyboard::Modifiers, Option<String>),
    Active(bool),
    Action(String),
    Tab(usize),
    Close(usize),
    CloseTab(usize),
    PinTab(usize),
    Split(pane_grid::ResizeEvent),
    Drag,
    Minimize,
    Maximize,
    Quit,
    Grip(window::Direction),
    WindowSize(Size),
    ResizeSettings(bool),
    ResizeTo(iced::Point),
    FitSettings,
    Preview(fn(&mut Config, f32), f32),
    SavePreview,
    CommitPreview,
    Dropped(std::path::PathBuf),
    Fullscreen(bool),
    Panel(Option<Panel>),
    Page(usize),
    Query(String),
    Submit,
    Profile(usize),
    Change(Box<Config>),
    Bind(String),
    Choose(FileAction),
    Chosen(FileAction, Option<std::path::PathBuf>),
    Theme(String),
    Zoom(i8),
    Dismiss,
    Frame,
}
struct App {
    window: window::Id,
    workspace: workspace::Workspace,
    custom: custom::Custom,
    util: productivity::Tools,
    drag: Option<usize>,
    size: Size,
    panel_ratio: Option<Size>,
    resizing: bool,
    pending: Option<Instant>,
    fullscreen: bool,
    custom_frame: bool,
    lens: bool,
    cfg: Config,
    watch: Option<(notify::RecommendedWatcher, std::sync::mpsc::Receiver<()>)>,
    tabs: Vec<Tab>,
    index: usize,
    shells: HashMap<usize, Shell>,
    next: usize,
    panel: Option<Panel>,
    page: usize,
    query: String,
    bind: Option<String>,
    error: Option<String>,
    quake: bool,
    tab_slide: Option<(usize, Instant)>,
    transition: Instant,
    progress: f32,
    focused: bool,
    minimized: bool,
    maintenance: bool,
    last_alert: Option<Instant>,
}
fn chord(key: &Key, m: keyboard::Modifiers) -> String {
    let mut s = String::new();
    for (on, name) in [
        (m.control(), "ctrl+"),
        (m.shift(), "shift+"),
        (m.alt(), "alt+"),
        (m.logo(), "super+"),
    ] {
        if on {
            s.push_str(name)
        }
    }
    s + &match key {
        Key::Character(c) => c.to_lowercase(),
        Key::Named(n) => format!("{n:?}").to_lowercase(),
        _ => String::new(),
    }
}
impl App {
    fn empty(window: window::Id, cfg: Config, error: Option<String>) -> Self {
        Self {
            window,
            workspace: Default::default(),
            custom: Default::default(),
            util: Default::default(),
            drag: None,
            size: Size::new(960., 620.),
            panel_ratio: None,
            resizing: false,
            pending: None,
            fullscreen: false,
            lens: false,
            custom_frame: cfg.window.decorations == "custom",
            cfg,
            error,
            watch: config::watch().map_err(|e| eprintln!("{e}")).ok(),
            tabs: vec![],
            index: 0,
            shells: HashMap::new(),
            next: 0,
            panel: None,
            page: 0,
            query: String::new(),
            bind: None,
            quake: false,
            tab_slide: None,
            transition: Instant::now(),
            progress: 1.,
            focused: true,
            minimized: false,
            maintenance: true,
            last_alert: None,
        }
    }
    fn boot(window: window::Id, cfg: Config, error: Option<String>) -> Result<Self, String> {
        let mut app = Self::empty(window, cfg, error);
        app.restore_workspace();
        if app.tabs.is_empty() {
            app.spawn(None, None);
        }
        if app.tabs.is_empty() {
            app.cfg = Config::default();
            app.spawn(None, None);
        }
        if app.tabs.is_empty() {
            return Err(app
                .error
                .unwrap_or_else(|| "Could not start a shell".into()));
        }
        app.sync_visibility();
        Ok(app)
    }
    fn slide_progress(&self, start: Instant) -> f32 {
        (start.elapsed().as_secs_f32() / (self.cfg.motion.spring * 0.5).clamp(0.08, 0.32)).min(1.)
    }
    fn terminal_focused(&self) -> bool {
        self.focused
            && matches!(
                self.panel,
                None | Some(Panel::Menu | Panel::Context(..) | Panel::TabMenu(..))
            )
    }
    fn settings_size(&self) -> Size {
        let available = Size::new(
            (self.size.width - 24.).max(1.),
            (self.size.height - 24.).max(1.),
        );
        let desired = match self.panel_ratio {
            Some(f) => Size::new(self.size.width * f.width, self.size.height * f.height),
            None => Size::new(
                (self.size.width * 0.80).max(650.),
                (self.size.height * 0.82).max(470.),
            ),
        };
        Size::new(
            desired.width.max(376.).min(available.width),
            desired.height.max(256.).min(available.height),
        )
    }
    fn pane_id(&self) -> usize {
        self.tabs[self.index].focus
    }
    fn tab_title<'a>(&'a self, tab: &'a Tab) -> &'a str {
        tab.name
            .as_deref()
            .unwrap_or(&self.shells[&tab.focus].title)
    }
    fn active(&self) -> &Shell {
        &self.shells[&self.pane_id()]
    }
    fn spawn(&mut self, axis: Option<Axis>, profile: Option<usize>) {
        let mut p = profile
            .and_then(|i| self.cfg.profiles.get(i))
            .unwrap_or_else(|| self.cfg.profile())
            .clone();
        if profile.is_none()
            && !self.tabs.is_empty()
            && self.active().name == p.name
            && let Some(path) = self.active().session.cwd()
        {
            p.cwd = path
        }
        match Session::new(
            &p,
            self.cfg.scrollback.lines,
            self.cfg.osc52,
            self.cfg.scrollback.budget(),
            self.cfg.glass_prompt,
        ) {
            Ok(session) => {
                let id = self.next;
                self.next += 1;
                self.shells.insert(
                    id,
                    Shell {
                        info: Default::default(),
                        session,
                        title: p.name.clone(),
                        name: p.name,
                        theme: p.theme,
                    },
                );
                if let Some(axis) = axis {
                    let tab = &mut self.tabs[self.index];
                    tab.panes.restore();
                    let pane = *tab.panes.iter().find(|(_, i)| **i == tab.focus).unwrap().0;
                    tab.panes.split(axis, pane, id);
                    tab.focus = id;
                } else {
                    self.index = self.tabs.len();
                    self.tabs.push(Tab {
                        broadcast: false,
                        id,
                        pinned: false,
                        name: None,
                        focus: id,
                        panes: pane_grid::State::new(id).0,
                    });
                }
                self.panel = None;
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn close(&mut self, id: usize) -> Task<Message> {
        if !self.shells.contains_key(&id) {
            return Task::none();
        }
        if self.shells.len() == 1 {
            self.save_workspace();
            return window::close(self.window);
        }
        for (index, t) in self.tabs.iter_mut().enumerate() {
            let pane = t.panes.iter().find(|(_, i)| **i == id).map(|(p, _)| *p);
            if let Some(p) = pane {
                t.panes.restore();
                if let Some((_, other)) = t.panes.close(p) {
                    if t.panes.len() == 1 {
                        t.broadcast = false;
                    }
                    if t.focus == id {
                        t.focus = *t.panes.get(other).unwrap()
                    }
                } else {
                    self.util.closed = Some((index, Instant::now()));
                    self.tabs.remove(index);
                    if index < self.index || self.index >= self.tabs.len() {
                        self.index -= 1
                    }
                }
                self.shells.remove(&id);
                break;
            }
        }
        Task::none()
    }
    // Sliders update the visible controls immediately. Coalesce writes so that
    // parsing the config and scanning themes are off the pointer motion path.
    fn commit_preview(&mut self) {
        if self.pending.take().is_some() {
            self.error = self.cfg.save().err();
        }
    }
    fn apply_config(&mut self, cfg: Config) {
        self.pending = None;
        if self.cfg.scrollback != cfg.scrollback || self.cfg.osc52 != cfg.osc52 {
            for shell in self.shells.values() {
                shell
                    .session
                    .configure(cfg.scrollback.lines, cfg.osc52, cfg.scrollback.budget());
            }
        }
        self.maintenance = true;
        self.cfg = cfg;
        self.refresh_hint();
        self.error = None;
    }

    fn pump(&mut self) -> Task<Message> {
        if self
            .watch
            .as_ref()
            .is_some_and(|(_, rx)| rx.try_iter().count() > 0)
            && self.pending.is_none()
        {
            match Config::load() {
                Ok(cfg) => self.apply_config(cfg),
                Err(e) => self.error = Some(e),
            }
        }
        let mut tasks = vec![];
        let active = self.pane_id();
        let mut refresh = false;
        for (&id, s) in &mut self.shells {
            if !s.session.dirty() {
                continue;
            }
            refresh |= active == id;
            let finished = s.session.command_finished();
            let long_job = s.info.since.is_some_and(|t| t.elapsed().as_secs() >= 10);
            if finished {
                self.maintenance = true;
                s.info.since = None;
                s.info.status = if s.session.exit_status().is_some_and(|code| code != 0) {
                    "× "
                } else {
                    "✓ "
                };
            }
            if finished
                && long_job
                && (!self.focused || active != id)
                && self.last_alert.is_none_or(|t| t.elapsed().as_secs() >= 1)
            {
                self.last_alert = Some(Instant::now());
                let name = s.name.clone();
                std::thread::spawn(move || {
                    let _ = std::process::Command::new("notify-send")
                        .args(["--app-name=Glass", "--", "Command finished", &name])
                        .status();
                });
            }
            for event in s.session.drain() {
                match event {
                    TerminalEvent::Title(title) => s.title = title,
                    TerminalEvent::ResetTitle => s.title = s.name.clone(),
                    TerminalEvent::Exit => tasks.push(Task::done(Message::Exited(id))),
                    TerminalEvent::ClipboardStore(_, t) if self.cfg.osc52 => {
                        tasks.push(clipboard::write(t))
                    }
                    TerminalEvent::Bell => {
                        if self
                            .last_alert
                            .is_some_and(|t| t.elapsed().as_millis() < 400)
                        {
                            continue;
                        }
                        self.last_alert = Some(Instant::now());
                        std::thread::spawn(|| {
                            let _ = std::process::Command::new("canberra-gtk-play")
                                .args(["--id", "bell-terminal"])
                                .status();
                        });
                        s.title = format!("• {}", s.name);
                        tasks.push(window::request_user_attention(
                            self.window,
                            Some(window::UserAttention::Informational),
                        ));
                    }
                    TerminalEvent::ColorRequest(i, f) => {
                        let pal = self
                            .cfg
                            .palette_for(s.theme.as_deref().unwrap_or(&self.cfg.theme.name));
                        let [r, g, b, _] = match i {
                            0..16 => pal.ansi[i],
                            257 => pal.background,
                            _ => pal.foreground,
                        }
                        .into_rgba8();
                        s.session
                            .write(f(alacritty_terminal::vte::ansi::Rgb { r, g, b }).into_bytes());
                    }
                    _ => {}
                }
            }
        }
        if refresh && self.shells[&active].info.since.is_none() {
            self.refresh_hint();
        }
        Task::batch(tasks)
    }
    fn search(&mut self) {
        if self.query.is_empty() {
            return;
        }
        let result = RegexSearch::new(&self.pattern()).ok().and_then(|mut re| {
            let mut t = self.active().session.term.lock().unwrap();
            let start = t
                .selection
                .as_ref()
                .and_then(|s| s.to_range(&*t))
                .map(|r| r.start.sub(&*t, Boundary::None, 1))
                .unwrap_or(t.grid().cursor.point);
            let hit = t.search_next(&mut re, start, Direction::Left, Side::Left, None)?;
            t.scroll_to_point(*hit.start());
            let mut sel = Selection::new(SelectionType::Simple, *hit.start(), Side::Left);
            sel.update(*hit.end(), Side::Right);
            t.selection = Some(sel);
            Some(())
        });
        self.error = result
            .is_none()
            .then(|| "No matching text or invalid regular expression".into());
    }
    fn window_task(&self, f: impl FnOnce(window::Id) -> Task<Message>) -> Task<Message> {
        f(self.window)
    }
    fn action(&mut self, name: &str) -> Task<Message> {
        match name {
            "pin_tab" => return self.handle(Message::PinTab(self.tabs[self.index].id)),
            "rename_tab" => {
                return self.handle(Message::Panel(Some(Panel::Rename(
                    self.tabs[self.index].id,
                ))));
            }
            "new_tab" => self.spawn(None, None),
            "new_window" => return Task::done(Message::NewWindow),
            "fullscreen" => {
                return self.window_task(|id| {
                    window::mode(id)
                        .map(|mode| Message::Fullscreen(mode != window::Mode::Fullscreen))
                });
            }
            "magnifier" => self.lens = !self.lens,
            "menu" => return self.handle(Message::Panel(Some(Panel::Menu))),
            "show_open_tabs" => return self.handle(Message::Panel(Some(Panel::Tabs))),
            "shortcuts" => {
                self.page = 5;
                return self.handle(Message::Panel(Some(Panel::Settings)));
            }
            "about" => return self.handle(Message::Panel(Some(Panel::About))),
            "zoom_in" => return self.handle(Message::Zoom(1)),
            "zoom_out" => return self.handle(Message::Zoom(-1)),
            "reset_zoom" => return self.handle(Message::Zoom(0)),
            "split_right" => self.spawn(Some(Axis::Vertical), None),
            "split_down" => self.spawn(Some(Axis::Horizontal), None),
            "close_tab" => return self.handle(Message::Close(self.pane_id())),
            "next_pane" => {
                let tab = &mut self.tabs[self.index];
                tab.panes.restore();
                let mut ids: Vec<_> = tab.panes.iter().map(|(_, id)| *id).collect();
                ids.sort_unstable();
                tab.focus = ids
                    .iter()
                    .copied()
                    .find(|id| *id > tab.focus)
                    .unwrap_or(ids[0]);
            }
            "next_tab" => self.index = (self.index + 1) % self.tabs.len(),
            "previous_tab" => self.index = (self.index + self.tabs.len() - 1) % self.tabs.len(),
            "settings" => {
                self.page = 0;
                return self.handle(Message::Panel(Some(Panel::Settings)));
            }
            "command_palette" => return self.handle(Message::Panel(Some(Panel::Palette))),
            "previous_prompt" => self.active().session.previous_prompt(),
            "search" => return self.handle(Message::Panel(Some(Panel::Search))),
            "select_all" => {
                use alacritty_terminal::{
                    grid::Dimensions,
                    index::{Column, Point},
                };
                let mut term = self.active().session.term.lock().unwrap();
                let mut selection = Selection::new(
                    SelectionType::Simple,
                    Point::new(term.topmost_line(), Column(0)),
                    Side::Left,
                );
                selection.update(
                    Point::new(term.bottommost_line(), term.last_column()),
                    Side::Right,
                );
                term.selection = Some(selection);
            }
            "copy" => {
                if let Some(t) = self
                    .active()
                    .session
                    .term
                    .lock()
                    .unwrap()
                    .selection_to_string()
                {
                    return clipboard::write(t);
                }
            }
            "paste" => return self.handle(Message::Paste(self.pane_id())),
            "quake" => {
                self.quake = !self.quake;
                let on = self.quake;
                return self.window_task(move |id| {
                    Task::batch([
                        window::set_level(
                            id,
                            if on {
                                window::Level::AlwaysOnTop
                            } else {
                                window::Level::Normal
                            },
                        ),
                        window::resize(id, Size::new(960., if on { 360. } else { 620. })),
                        window::move_to(id, iced::Point::new(0., if on { 0. } else { 100. })),
                    ])
                });
            }
            _ => return self.utility(name),
        }
        Task::none()
    }
    fn sync_visibility(&self) {
        let tab = &self.tabs[self.index];
        let zoom = tab.panes.maximized();
        for (&id, s) in &self.shells {
            let visible = !self.minimized
                && (self.panel == Some(Panel::Tabs)
                    || tab
                        .panes
                        .iter()
                        .any(|(p, v)| *v == id && zoom.is_none_or(|z| z == *p)));
            s.session.set_visible(visible);
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        // Coalesce changes and stop the timer entirely when the session settles.
        let changed = matches!(
            &msg,
            Message::CloseTab(_)
                | Message::Close(_)
                | Message::Exited(_)
                | Message::Profile(_)
                | Message::Submit
                | Message::Split(_)
                | Message::Pasted(..)
                | Message::Change(_)
                | Message::Active(true)
                | Message::Util(productivity::Msg::Confirm | productivity::Msg::Use(_))
                | Message::Key(Key::Named(Named::Enter), ..)
        );
        let was_zoomed = self.tabs[self.index].panes.maximized();
        let suggestions = self.cfg.suggestions;
        let old_panel = self.panel;
        let old_index = self.index;
        let before = self.pane_id();
        let was = self.terminal_focused();
        let task = self.handle(msg);
        if changed || before != self.pane_id() || old_index != self.index {
            self.maintenance = true;
        }
        if before != self.pane_id()
            || old_panel != self.panel
            || changed
            || was_zoomed != self.tabs[self.index].panes.maximized()
        {
            self.sync_visibility();
        }
        if before != self.pane_id() {
            self.refresh_hint()
        }
        if old_index != self.index && !self.cfg.reduced() {
            self.tab_slide = Some((old_index, Instant::now()));
        }
        if let Some(Panel::Rename(id) | Panel::TabMenu(id, _)) = self.panel
            && !self.tabs.iter().any(|t| t.id == id)
        {
            self.panel = None;
        }
        let now = self.terminal_focused();
        if before != self.pane_id() || was != now {
            if was && let Some(s) = self.shells.get(&before) {
                s.session.focus(false)
            }
            if now {
                self.active().session.focus(true)
            }
        }
        let history = if !suggestions && self.cfg.suggestions && self.util.history.is_empty() {
            Self::read_history()
        } else {
            Task::none()
        };
        Task::batch([task, history, self.sync_wallpaper()])
    }
    fn handle(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        match msg {
            Custom(m) => return self.custom_update(m),
            Util(m) => return self.tools_update(m),
            Tick => return self.tick(),
            NewWindow => {}
            Minimized(on) => {
                self.minimized = on && !self.focused;
                self.sync_visibility();
            }
            Dark(on) => self.system_theme(on),
            Exited(id) => return self.close(id),
            Detach(_) => {}
            Begin(i) => {
                self.drag = self.tabs.get(i).map(|t| t.id);
                return self.handle(Tab(i));
            }
            Move(pos) if self.resizing => return self.handle(ResizeTo(pos)),
            Move(pos) => self.drag_tab(pos),
            Release => {
                self.resizing = false;
                if let Some(id) = self.drag.take()
                    && self.util.detach
                {
                    self.util.detach = false;
                    return Task::done(Detach(id));
                }
            }
            Wake => return self.pump(),
            Active(on) => {
                self.focused = on;
                if on {
                    self.minimized = false;
                }
                if !on {
                    self.resizing = false;
                    self.drag = None;
                    self.util.detach = false;
                    return window::is_minimized(self.window)
                        .and_then(|v| Task::done(Minimized(v)));
                }
            }
            ResizeSettings(on) => self.resizing = on,
            ResizeTo(pos) if self.resizing => {
                let w = (2. * pos.x - self.size.width + 22.)
                    .clamp(376., (self.size.width - 24.).max(376.));
                let h = (2. * pos.y - self.size.height + 22.)
                    .clamp(256., (self.size.height - 24.).max(256.));
                self.panel_ratio = Some(Size::new(w / self.size.width, h / self.size.height));
            }
            ResizeTo(_) => {}
            FitSettings => {
                self.panel_ratio = if self.panel_ratio.is_some() {
                    None
                } else {
                    Some(Size::new(1., 1.))
                }
            }
            Preview(set, value) => {
                set(&mut self.cfg, value);
                self.pending = Some(Instant::now());
            }
            CommitPreview => self.commit_preview(),
            SavePreview => {
                if self
                    .pending
                    .is_some_and(|last| last.elapsed().as_millis() >= 180)
                {
                    self.commit_preview();
                }
            }
            Frame => {
                self.animate();
                if self
                    .tab_slide
                    .is_some_and(|(_, start)| self.slide_progress(start) >= 1.)
                {
                    self.tab_slide = None;
                }
                self.progress = if self.cfg.reduced() {
                    1.
                } else {
                    (self.transition.elapsed().as_secs_f32() / self.cfg.motion.spring.max(0.05))
                        .min(1.)
                }
            }
            Resize(id, c, r) => {
                if let Some(s) = self.shells.get_mut(&id) {
                    s.session.resize(c, r)
                }
            }
            Focus(id) => {
                if self.tabs[self.index].panes.iter().any(|(_, i)| *i == id) {
                    self.tabs[self.index].focus = id
                }
            }
            Copy(t) if self.cfg.copy_on_select => {
                return Task::batch([clipboard::write_primary(t.clone()), clipboard::write(t)]);
            }
            Copy(t) => return clipboard::write_primary(t),
            Ime(id, text) => {
                if self.shells.contains_key(&id) {
                    for p in self.targets(id) {
                        self.shells[&p].session.write(text.as_bytes().to_vec())
                    }
                }
            }
            Primary(id) => {
                return clipboard::read_primary().map(move |t| {
                    if t.is_some() {
                        Pasted(id, t)
                    } else {
                        Paste(id)
                    }
                });
            }
            Paste(id) => return clipboard::read().map(move |t| Pasted(id, t)),
            Pasted(id, Some(t)) => {
                if self.shells.contains_key(&id) {
                    if t.contains(['\r', '\n']) {
                        self.util.paste = Some((id, t));
                        self.panel = Some(crate::Panel::Confirm)
                    } else {
                        self.send_paste(id, &t)
                    }
                }
            }
            Pasted(_, None) => {}
            Key(k, m, t) => {
                use iced::keyboard::Key::Named as N;
                if k == N(Named::Escape) && self.panel.is_some() {
                    return self.handle(Panel(None));
                }
                if k == N(Named::Escape) && self.lens {
                    self.lens = false;
                    return Task::none();
                }
                if self.util.zen && k == N(Named::Escape) && self.panel.is_none() {
                    self.util.zen = false;
                    return Task::none();
                }
                if k == N(Named::Tab)
                    && self.panel.is_some()
                    && !matches!(
                        self.panel,
                        Some(crate::Panel::Menu | crate::Panel::Context(..))
                    )
                    && self.bind.is_none()
                {
                    return if m.shift() {
                        operation::focus_previous()
                    } else {
                        operation::focus_next()
                    };
                }
                let shortcut = match chord(&k, m).as_str() {
                    "ctrl+=" | "ctrl+shift+=" | "ctrl+shift++" => "ctrl++".to_owned(),
                    other => other.to_owned(),
                };
                if let Some(name) = &self.bind {
                    if matches!(
                        k,
                        N(Named::Control | Named::Shift | Named::Alt | Named::Super)
                    ) {
                        return Task::none();
                    }
                    if self.cfg.keybindings.values().any(|v| v == &shortcut) {
                        self.error = Some("Shortcut already in use".into());
                        return Task::none();
                    }
                    let mut cfg = self.cfg.clone();
                    cfg.keybindings.insert(name.clone(), shortcut);
                    self.bind = None;
                    return self.handle(Change(Box::new(cfg)));
                }
                if matches!(
                    self.panel,
                    Some(crate::Panel::Menu | crate::Panel::Context(..))
                ) {
                    if matches!(
                        k,
                        N(Named::Control | Named::Shift | Named::Alt | Named::Super)
                    ) {
                        return Task::none();
                    }
                    self.panel = None;
                    if self.cfg.keybindings.get("menu") == Some(&shortcut) {
                        return Task::none();
                    }
                }
                if self.panel.is_some() {
                    if let Some((name, _)) =
                        self.cfg.keybindings.iter().find(|(_, v)| **v == shortcut)
                    {
                        match name.as_str() {
                            "fullscreen" | "zoom_in" | "zoom_out" | "reset_zoom" => {
                                return self.action(&name.clone());
                            }
                            "menu" | "show_open_tabs" | "settings" | "shortcuts" => {
                                return self.handle(Panel(None));
                            }
                            _ => {}
                        }
                    }
                    return Task::none();
                }
                if let Some((name, _)) = self.cfg.keybindings.iter().find(|(_, v)| **v == shortcut)
                {
                    return self.action(&name.clone());
                }
                let session = &self.active().session;
                if m.shift() && matches!(k, N(Named::PageUp | Named::PageDown)) {
                    session
                        .term
                        .lock()
                        .unwrap()
                        .scroll_display(if k == N(Named::PageUp) {
                            Scroll::PageUp
                        } else {
                            Scroll::PageDown
                        });
                } else {
                    let data = core::key(&k, m, t.as_deref(), session.mode());
                    if !data.is_empty() {
                        let mut term = session.term.lock().unwrap();
                        term.selection = None;
                        term.scroll_display(Scroll::Bottom);
                        drop(term);
                        self.send_key(data, &k, m)
                    }
                }
            }
            Action(name) => {
                self.panel = None;
                return self.action(&name);
            }
            Tab(i) => {
                self.panel = None;
                if i < self.tabs.len() {
                    self.index = i
                }
            }
            PinTab(id) => {
                self.maintenance = true;
                self.panel = None;
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    let active = self.tabs[self.index].id;
                    let mut tab = self.tabs.remove(i);
                    tab.pinned = !tab.pinned;
                    let at = self.tabs.partition_point(|t| t.pinned);
                    self.tabs.insert(at, tab);
                    self.index = self.tabs.iter().position(|t| t.id == active).unwrap();
                }
            }
            CloseTab(id) => {
                if let Some(tab) = self
                    .tabs
                    .iter()
                    .find(|t| t.panes.iter().any(|(_, p)| *p == id))
                {
                    let ids: Vec<_> = tab.panes.iter().map(|(_, p)| *p).collect();
                    return self.request_close(ids, false);
                }
            }
            Close(id) => return self.request_close(vec![id], false),
            Split(e) => self.resize_split(e),
            Drag => return self.window_task(window::drag),
            Grip(dir) => return self.window_task(move |id| window::drag_resize(id, dir)),
            WindowSize(size) => self.size = size,
            Fullscreen(on) => {
                self.fullscreen = on;
                return self.window_task(move |id| {
                    window::set_mode(
                        id,
                        if on {
                            window::Mode::Fullscreen
                        } else {
                            window::Mode::Windowed
                        },
                    )
                });
            }
            Minimize => {
                self.minimized = true;
                self.sync_visibility();
                return window::minimize(self.window, true);
            }
            Maximize => return self.window_task(window::toggle_maximize),
            Quit => return self.request_close(self.shells.keys().copied().collect(), true),
            Panel(p) => {
                self.resizing = false;
                self.commit_preview();
                if p != Some(crate::Panel::Confirm) {
                    self.util.paste = None;
                }
                self.panel = p;
                self.query.clear();
                self.bind = None;
                self.transition = Instant::now();
                self.progress = if self.cfg.reduced() { 1. } else { 0. };
                if let Some(crate::Panel::Rename(id)) = p
                    && let Some(tab) = self.tabs.iter().find(|t| t.id == id)
                {
                    self.query = self.tab_title(tab).to_owned();
                    return operation::focus("rename").chain(operation::select_all("rename"));
                }
                if matches!(p, Some(crate::Panel::Palette | crate::Panel::Search)) {
                    return operation::focus("query");
                }
            }
            Page(i) => {
                self.commit_preview();
                self.page = i;
                self.bind = None;
                self.query.clear();
                return operation::snap_to(
                    "settings-body",
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
            Query(s) => self.query = s,
            Submit => match self.panel {
                Some(crate::Panel::Rename(id)) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        let name: String = self
                            .query
                            .trim()
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(80)
                            .collect();
                        tab.name = (!name.is_empty()).then_some(name);
                    }
                    return self.handle(Panel(None));
                }
                Some(crate::Panel::Search) => self.search(),
                Some(crate::Panel::Palette) => {
                    if let Some(name) = self.commands().next().cloned() {
                        return Task::done(Action(name));
                    }
                }
                _ => {}
            },
            Profile(i) => self.spawn(None, Some(i)),
            Bind(name) => self.bind = Some(name),
            Change(cfg) => match cfg.save() {
                Ok(()) => self.apply_config(*cfg),
                Err(e) => self.error = Some(e),
            },
            Zoom(step) => {
                let mut cfg = self.cfg.clone();
                cfg.font.size = if step == 0 {
                    13.5
                } else {
                    (cfg.font.size + step as f32).clamp(8., 40.)
                };
                return self.handle(Change(Box::new(cfg)));
            }
            Theme(name) => {
                let mut cfg = self.cfg.clone();
                cfg.select_theme(name);
                return self.handle(Change(Box::new(cfg)));
            }
            Dropped(path) => {
                if self.panel == Some(crate::Panel::Settings) {
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if self.page == 0 && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                        return self
                            .custom_update(custom::Msg::Path(Some(path.display().to_string())));
                    }
                    let action = match (self.page, ext.as_str()) {
                        (1, "ttf" | "otf" | "ttc") => FileAction::ImportFont,
                        (2, "toml") => FileAction::ImportTheme,
                        _ => return Task::none(),
                    };
                    return self.handle(Chosen(action, Some(path)));
                }
                if self.panel.is_none()
                    && let Some(p) = path.to_str()
                    && !p.chars().any(char::is_control)
                {
                    self.send_paste(self.pane_id(), &productivity::quote(p));
                }
            }
            Choose(action) => return Task::perform(action.choose(), |msg| msg),
            Chosen(_, None) => {}
            Chosen(action, Some(path)) => {
                let mut cfg = self.cfg.clone();
                let result = match action {
                    FileAction::ImportFont => {
                        fonts::import(&path).map(|name| cfg.font.family = name)
                    }
                    FileAction::ImportTheme => {
                        cfg.import_theme(&path).map(|name| cfg.select_theme(name))
                    }
                    FileAction::ExportTheme => {
                        self.error = cfg.export_theme(&path).err();
                        return Task::none();
                    }
                };
                match result {
                    Ok(()) => return self.handle(Change(Box::new(cfg))),
                    Err(e) => self.error = Some(e),
                }
            }
            Dismiss => self.error = None,
        }
        Task::none()
    }
    fn commands(&self) -> impl Iterator<Item = &String> {
        self.cfg
            .keybindings
            .keys()
            .filter(|k| k.replace('_', " ").contains(&self.query.to_lowercase()))
    }
}
