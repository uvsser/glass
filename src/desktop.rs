use super::*;
use std::collections::BTreeMap;
pub struct Desktop(BTreeMap<window::Id, App>, window::Id);
#[derive(Clone, Debug)]
pub enum Event {
    One(window::Id, Message),
    All(Message),
    Closed(window::Id),
    Toggle,
}
fn open(cfg: &Config, size: Size) -> (window::Id, Task<Event>) {
    let (id, open) = window::open(window::Settings {
        exit_on_close_request: false,
        icon: controls::window_icon(),
        transparent: !*runtime::LITE,
        resizable: true,
        blur: !*runtime::LITE && cfg.window.blur > 0.,
        decorations: cfg.window.decorations == "native",
        size,
        min_size: Some(Size::new(400., 280.)),
        platform_specific: window::settings::PlatformSpecific {
            application_id: if *runtime::LITE {
                "glass-lite"
            } else {
                "glass"
            }
            .into(),
            ..Default::default()
        },
        ..Default::default()
    });
    (id, open.map(|id| Event::One(id, Message::Wake)))
}
impl Desktop {
    pub fn boot() -> (Self, Task<Event>) {
        let loaded = Config::load();
        let error = loaded.as_ref().err().cloned();
        let cfg = loaded.unwrap_or_default();
        let (id, task) = open(&cfg, Size::new(960., 620.));
        let mut app = App::boot(id, cfg, error).unwrap_or_else(|e| {
            eprintln!("Glass: {e}");
            std::process::exit(1)
        });
        let wallpaper = app.sync_wallpaper().map(move |m| Event::One(id, m));
        let toggle = quick::listen();
        let history = if app.cfg.suggestions {
            App::read_history().map(Event::All)
        } else {
            Task::none()
        };
        (
            Self(BTreeMap::from([(id, app)]), id),
            Task::batch([task, wallpaper, toggle, theme(), history]),
        )
    }
    pub fn title(&self, id: window::Id) -> String {
        self.0
            .get(&id)
            .map(|a| {
                format!(
                    "{} — {}",
                    a.tab_title(&a.tabs[a.index]),
                    if *runtime::LITE {
                        "Glass Lite"
                    } else {
                        "Glass"
                    }
                )
            })
            .unwrap_or_default()
    }
    pub fn view(&self, id: window::Id) -> iced::Element<'_, Event> {
        match self.0.get(&id) {
            Some(a) => a.view().map(move |m| Event::One(id, m)),
            None => iced::widget::space().into(),
        }
    }
    pub fn subscriptions(&self) -> Subscription<Event> {
        let mut subs = vec![
            Subscription::run(output_events).map(|_| Event::All(Message::Wake)),
            window::close_events().map(Event::Closed),
            iced::system::theme_changes()
                .map(|m| Event::All(Message::Dark(m != iced::theme::Mode::Light))),
            iced::event::listen_with(|event, status, id| {
                let msg = match event {
                    iced::Event::Window(window::Event::CloseRequested) => Some(Message::Quit),
                    iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                        iced::mouse::Button::Left,
                    )) => Some(Message::Release),
                    iced::Event::Keyboard(keyboard::Event::KeyPressed {
                        key,
                        modified_key,
                        location,
                        modifiers,
                        text,
                        ..
                    }) if status == iced::event::Status::Ignored
                        || key == Key::Named(Named::Escape) =>
                    {
                        // The unmodified key strips Num Lock and turns KP_1 into End.
                        let key = if location == keyboard::Location::Numpad {
                            modified_key
                        } else {
                            key
                        };
                        Some(Message::Key(key, modifiers, text.map(|s| s.to_string())))
                    }
                    iced::Event::Window(window::Event::FileDropped(path)) => {
                        Some(Message::Dropped(path))
                    }
                    iced::Event::Window(window::Event::Resized(size)) => {
                        Some(Message::WindowSize(size))
                    }
                    iced::Event::Window(window::Event::Focused) => Some(Message::Active(true)),
                    iced::Event::Window(window::Event::Unfocused) => Some(Message::Active(false)),
                    _ => None,
                }?;
                Some(Event::One(id, msg))
            }),
        ];
        if self.0.values().any(|a| a.maintenance || a.util.running) {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(1))
                    .map(|_| Event::All(Message::Tick)),
            );
        }
        if self.0.values().any(|a| a.drag.is_some() || a.resizing) {
            subs.push(iced::event::listen_with(|event, _, id| {
                let m = match event {
                    iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                        Some(Message::Move(position))
                    }
                    _ => None,
                }?;
                Some(Event::One(id, m))
            }));
        }
        if self.0.values().any(|a| a.pending.is_some()) {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(100))
                    .map(|_| Event::All(Message::SavePreview)),
            );
        }
        if self
            .0
            .values()
            .any(|a| a.progress < 1. || a.tab_slide.is_some() || a.util.animating())
        {
            subs.push(window::frames().map(|_| Event::All(Message::Frame)))
        }
        Subscription::batch(subs)
    }
    pub fn update(&mut self, e: Event) -> Task<Event> {
        match e {
            Event::Toggle => {
                let id = self.1;
                let Some(app) = self.0.get(&id) else {
                    return Task::none();
                };
                if app.focused {
                    return Task::done(Event::One(id, Message::Minimize));
                }
                if std::env::var_os("WAYLAND_DISPLAY").is_none()
                    && std::env::var_os("WAYLAND_SOCKET").is_none()
                {
                    return window::minimize(id, false).chain(window::gain_focus(id));
                }
                // Wayland does not let clients unminimize or focus existing surfaces.
                // Transfer the live PTYs to a newly mapped surface instead.
                let (new, task) = open(&app.cfg, app.size);
                let mut app = self.0.remove(&id).unwrap();
                app.window = new;
                app.fullscreen = false;
                app.minimized = false;
                app.util.reset_workers();
                app.custom.reset_worker();
                app.sync_visibility();
                let wallpaper = app.sync_wallpaper().map(move |m| Event::One(new, m));
                self.1 = new;
                self.0.insert(new, app);
                Task::batch([task.chain(window::close(id)), wallpaper])
            }
            Event::Closed(id) => {
                self.0.remove(&id);
                if self.1 == id
                    && let Some((&next, _)) = self.0.first_key_value()
                {
                    self.1 = next;
                }
                if self.0.is_empty() {
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Event::All(m) => Task::batch(
                self.0
                    .iter_mut()
                    .map(|(&id, a)| a.update(m.clone()).map(move |m| Event::One(id, m))),
            ),
            Event::One(id, m) => {
                let Some(a) = self.0.get_mut(&id) else {
                    return Task::none();
                };
                if matches!(m, Message::Active(true)) {
                    self.1 = id;
                }
                if matches!(m, Message::NewWindow) {
                    a.commit_preview();
                    let (new, task) = open(&a.cfg, Size::new(960., 620.));
                    let mut dest = match App::boot(new, a.cfg.clone(), None) {
                        Ok(app) => app,
                        Err(error) => {
                            a.error = Some(error);
                            return Task::none();
                        }
                    };
                    dest.util.history.clone_from(&a.util.history);
                    let wallpaper = dest.sync_wallpaper().map(move |m| Event::One(new, m));
                    self.0.insert(new, dest);
                    return Task::batch([task, wallpaper]);
                }
                if let Message::Detach(tab) = m {
                    a.panel = None;
                    let Some(i) = a.tabs.iter().position(|t| t.id == tab) else {
                        return Task::none();
                    };
                    if a.tabs.len() == 1 {
                        a.error = Some("This tab already has its own window".into());
                        return Task::none();
                    }
                    let (new, open) = open(&a.cfg, a.size);
                    let mut dest = App::empty(new, a.cfg.clone(), None);
                    let tab = a.tabs.remove(i);
                    if a.index > i || a.index == a.tabs.len() {
                        a.index -= 1
                    }
                    dest.util.history.clone_from(&a.util.history);
                    dest.next = a.next;
                    for (_, p) in tab.panes.iter() {
                        dest.shells.insert(*p, a.shells.remove(p).unwrap());
                    }
                    dest.tabs.push(tab);
                    dest.size = a.size;
                    dest.sync_visibility();
                    a.sync_visibility();
                    a.maintenance = true;
                    dest.refresh_hint();
                    a.refresh_hint();
                    a.save_workspace();
                    dest.save_workspace();
                    let wallpaper = dest.sync_wallpaper().map(move |m| Event::One(new, m));
                    self.0.insert(new, dest);
                    return Task::batch([open, wallpaper, theme()]);
                }
                if matches!(m, Message::Move(_)) && a.drag.is_none() && !a.resizing {
                    return Task::none();
                }
                a.update(m).map(move |m| Event::One(id, m))
            }
        }
    }
}
fn theme() -> Task<Event> {
    iced::system::theme().map(|m| Event::All(Message::Dark(m != iced::theme::Mode::Light)))
}

// Show the first bytes immediately. Slow down only sustained bursts in Lite,
// so an interactive prompt need not wait for the bulk output refresh interval.
fn output_events() -> impl iced::futures::Stream<Item = ()> {
    use tokio::time::{Duration, Instant};
    iced::futures::stream::unfold((Instant::now(), 0u8), |(next, burst)| async move {
        SIGNAL.1.recv().await.ok()?;
        let now = Instant::now();
        let burst = if now > next + Duration::from_millis(12) {
            0
        } else {
            burst.saturating_add(1)
        };
        if next > now {
            tokio::time::sleep_until(next).await;
            let _ = SIGNAL.1.try_recv();
        }
        let interval = if *runtime::LITE && burst >= 6 {
            56
        } else if *runtime::LITE {
            24
        } else {
            16
        };
        Some((
            (),
            (Instant::now() + Duration::from_millis(interval), burst),
        ))
    })
}
