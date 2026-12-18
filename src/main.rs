mod config;
mod core;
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
    let cfg = Config::load().unwrap_or_default();
    iced::application(App::boot, App::update, App::view)
        .title(|a: &App| format!("{} — Glass", a.active().title))
        .window(window::Settings {
            transparent: true,
            blur: cfg.window.blur > 0.,
            decorations: cfg.window.decorations == "native",
            size: Size::new(960., 620.),
            min_size: Some(Size::new(440., 300.)),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "glass".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .theme(|_: &App| iced::Theme::Dark)
        .style(|_, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::WHITE,
        })
        .subscription(App::subscriptions)
        .run()
}
struct Tab {
    panes: pane_grid::State<usize>,
    focus: usize,
}
struct Shell {
    session: Session,
    title: String,
    name: String,
    theme: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Panel {
    Settings,
    Search,
    Palette,
}
#[derive(Debug, Clone)]
enum Message {
    Wake,
    Resize(usize, usize, usize),
    Focus(usize),
    Copy(String),
    Paste(usize),
    Pasted(usize, Option<String>),
    Key(Key, keyboard::Modifiers, Option<String>),
    Active(bool),
    Action(String),
    Tab(usize),
    Close(usize),
    Split(pane_grid::ResizeEvent),
    Drag,
    Minimize,
    Maximize,
    Quit,
    Grip,
    Panel(Option<Panel>),
    Page(usize),
    Query(String),
    Submit,
    Profile(usize),
    Change(Box<Config>),
    Bind(String),
    ThemeFile(bool),
    Dismiss,
    Frame,
}
struct App {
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
    transition: Instant,
    progress: f32,
    focused: bool,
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
fn window_task(f: impl Fn(window::Id) -> Task<Message> + Send + 'static) -> Task<Message> {
    window::oldest().and_then(f)
}
impl App {
    fn boot() -> Self {
        let loaded = Config::load();
        let error = loaded.as_ref().err().cloned();
        let cfg = loaded.unwrap_or_default();
        let mut app = Self {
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
            transition: Instant::now(),
            progress: 0.,
            focused: true,
            last_alert: None,
        };
        app.spawn(None, None);
        if app.tabs.is_empty() {
            app.cfg = Config::default();
            app.spawn(None, None);
        }
        if app.tabs.is_empty() {
            eprintln!("Glass: {:?}", app.error);
            std::process::exit(1)
        }
        app
    }
    fn subscriptions(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(|| SIGNAL.1.clone()).map(|_| Message::Wake),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) => Some(Message::Key(key, modifiers, text.map(|s| s.to_string()))),
                iced::Event::Window(window::Event::Focused) => Some(Message::Active(true)),
                iced::Event::Window(window::Event::Unfocused) => Some(Message::Active(false)),
                _ => None,
            }),
        ];
        if self.progress < 1. {
            subs.push(window::frames().map(|_| Message::Frame))
        }
        Subscription::batch(subs)
    }
    fn id(&self) -> usize {
        self.tabs[self.index].focus
    }
    fn active(&self) -> &Shell {
        &self.shells[&self.id()]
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
        match Session::new(&p, self.cfg.scrollback.lines, self.cfg.osc52) {
            Ok(session) => {
                let id = self.next;
                self.next += 1;
                self.shells.insert(
                    id,
                    Shell {
                        session,
                        title: p.name.clone(),
                        name: p.name,
                        theme: p.theme,
                    },
                );
                if let Some(axis) = axis {
                    let tab = &mut self.tabs[self.index];
                    let pane = *tab.panes.iter().find(|(_, i)| **i == tab.focus).unwrap().0;
                    tab.panes.split(axis, pane, id);
                    tab.focus = id;
                } else {
                    self.index = self.tabs.len();
                    self.tabs.push(Tab {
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
            return iced::exit();
        }
        for (index, t) in self.tabs.iter_mut().enumerate() {
            let pane = t.panes.iter().find(|(_, i)| **i == id).map(|(p, _)| *p);
            if let Some(p) = pane {
                if let Some((_, other)) = t.panes.close(p) {
                    if t.focus == id {
                        t.focus = *t.panes.get(other).unwrap()
                    }
                } else {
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
    fn apply_config(&mut self, cfg: Config) {
        if self.cfg.scrollback != cfg.scrollback || self.cfg.osc52 != cfg.osc52 {
            for shell in self.shells.values() {
                shell.session.configure(cfg.scrollback.lines, cfg.osc52);
            }
        }
        self.cfg = cfg;
        self.error = None;
    }

    fn pump(&mut self) -> Task<Message> {
        if self
            .watch
            .as_ref()
            .is_some_and(|(_, rx)| rx.try_iter().count() > 0)
        {
            match Config::load() {
                Ok(cfg) => self.apply_config(cfg),
                Err(e) => self.error = Some(e),
            }
        }
        let mut tasks = vec![];
        let active = self.id();
        for (&id, s) in &mut self.shells {
            if !s.session.dirty() {
                continue;
            }
            if s.session.command_finished()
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
                    TerminalEvent::Exit => tasks.push(Task::done(Message::Close(id))),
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
                        tasks.push(window_task(|id| {
                            window::request_user_attention(
                                id,
                                Some(window::UserAttention::Informational),
                            )
                        }));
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
        Task::batch(tasks)
    }
    fn search(&mut self) {
        if self.query.is_empty() {
            return;
        }
        let result = RegexSearch::new(&self.query).ok().and_then(|mut re| {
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
    fn action(&mut self, name: &str) -> Task<Message> {
        match name {
            "new_tab" => self.spawn(None, None),
            "split_right" => self.spawn(Some(Axis::Vertical), None),
            "split_down" => self.spawn(Some(Axis::Horizontal), None),
            "close_tab" => return self.close(self.id()),
            "next_pane" => {
                let tab = &mut self.tabs[self.index];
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
            "settings" => return self.handle(Message::Panel(Some(Panel::Settings))),
            "command_palette" => return self.handle(Message::Panel(Some(Panel::Palette))),
            "previous_prompt" => self.active().session.previous_prompt(),
            "search" => return self.handle(Message::Panel(Some(Panel::Search))),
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
            "paste" => return self.handle(Message::Paste(self.id())),
            "quake" => {
                self.quake = !self.quake;
                let on = self.quake;
                return window_task(move |id| {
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
            _ => {}
        }
        Task::none()
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        let before = self.id();
        let was = self.focused && self.panel.is_none();
        let task = self.handle(msg);
        let now = self.focused && self.panel.is_none();
        if before != self.id() || was != now {
            if was && let Some(s) = self.shells.get(&before) {
                s.session.focus(false)
            }
            if now {
                self.active().session.focus(true)
            }
        }
        task
    }
    fn handle(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        match msg {
            Wake => return self.pump(),
            Active(on) => self.focused = on,
            Frame => {
                self.progress = if self.cfg.motion.reduce {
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
            Copy(t) => return clipboard::write(t),
            Paste(id) => return clipboard::read().map(move |t| Pasted(id, t)),
            Pasted(id, Some(t)) => {
                if let Some(s) = self.shells.get(&id) {
                    s.session.paste(&t)
                }
            }
            Pasted(_, None) => {}
            Key(k, m, t) => {
                use iced::keyboard::Key::Named as N;
                if k == N(Named::Escape) && self.panel.is_some() {
                    return self.handle(Panel(None));
                }
                let shortcut = chord(&k, m);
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
                if self.panel.is_some() {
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
                        session.write(data)
                    }
                }
            }
            Action(name) => {
                self.panel = None;
                return self.action(&name);
            }
            Tab(i) => {
                if i < self.tabs.len() {
                    self.index = i
                }
            }
            Close(id) => return self.close(id),
            Split(e) => self.tabs[self.index].panes.resize(e.split, e.ratio),
            Drag => return window_task(window::drag),
            Grip => return window_task(|id| window::drag_resize(id, window::Direction::SouthEast)),
            Minimize => return window_task(|id| window::minimize(id, true)),
            Maximize => return window_task(window::toggle_maximize),
            Quit => return iced::exit(),
            Panel(p) => {
                self.panel = p;
                self.query.clear();
                self.bind = None;
                self.transition = Instant::now();
                self.progress = if self.cfg.motion.reduce { 1. } else { 0. };
                if matches!(p, Some(crate::Panel::Palette | crate::Panel::Search)) {
                    return operation::focus("query");
                }
            }
            Page(i) => {
                self.page = i;
                self.bind = None;
                self.query.clear()
            }
            Query(s) => self.query = s,
            Submit => match self.panel {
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
            ThemeFile(import) => {
                let path = std::path::Path::new(&self.query);
                if import {
                    match self.cfg.import_theme(path) {
                        Ok(name) => {
                            let mut c = self.cfg.clone();
                            c.theme.name = name;
                            return self.handle(Change(Box::new(c)));
                        }
                        Err(e) => self.error = Some(e),
                    }
                } else {
                    self.error = self.cfg.export_theme(path).err();
                    if self.error.is_none() {
                        self.query.clear()
                    }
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
