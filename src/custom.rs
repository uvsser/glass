use crate::{App, Message};
use iced::{
    Color, ContentFit, Element, Fill, Task,
    widget::{Image, image::Handle, space},
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static DARK: AtomicBool = AtomicBool::new(true);
pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub enum Msg {
    Choose,
    Path(Option<String>),
    Loaded(Result<Handle, String>),
    Slot(usize),
    Hex(String),
    Channel(usize, u8),
}

#[derive(Default)]
pub struct Custom {
    loaded_path: String,
    loaded_blur: f32,
    loading: bool,
    image: Option<Handle>,
    pub slot: usize,
    pub hex: Option<String>,
}

impl Custom {
    pub fn reset_worker(&mut self) {
        if self.loading {
            self.loading = false;
            self.loaded_path.clear()
        }
    }
}
fn decode(path: String, blur: f32) -> Result<Handle, String> {
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let mut image = reader.decode().map_err(|e| e.to_string())?;
    let max = if blur > 0. { 1280 } else { 3072 };
    if image.width().max(image.height()) > max {
        image = image.thumbnail(max, max);
    }
    if blur > 0. {
        image = image.fast_blur(blur);
    }
    Ok(Handle::from_rgba(
        image.width(),
        image.height(),
        image.into_rgba8().into_raw(),
    ))
}

pub fn hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02X}{g:02X}{b:02X}")
}

impl App {
    pub fn system_theme(&mut self, dark: bool) {
        DARK.store(dark, Ordering::Relaxed);
    }

    pub fn opacity(&self) -> f32 {
        if *crate::runtime::LITE {
            return 1.;
        }
        let w = &self.cfg.window;
        let opacity = if w.adaptive && self.focused {
            w.opacity.max(0.92)
        } else {
            w.opacity
        };
        if self.cfg.theme.automatic && !is_dark() {
            opacity.max(0.9)
        } else {
            opacity
        }
    }

    pub fn wallpaper(&self) -> Element<'_, Message> {
        if let Some(handle) = &self.custom.image {
            let w = &self.cfg.window;
            iced::widget::container(
                Image::new(handle.clone())
                    .width(Fill)
                    .height(Fill)
                    .opacity(w.wallpaper_opacity)
                    .border_radius(if self.custom_frame && !self.fullscreen {
                        w.radius
                    } else {
                        0.
                    })
                    .content_fit(match w.wallpaper_fit.as_str() {
                        "fit" => ContentFit::Contain,
                        "stretch" => ContentFit::Fill,
                        "center" => ContentFit::ScaleDown,
                        _ => ContentFit::Cover,
                    }),
            )
            .center(Fill)
            .clip(true)
            .into()
        } else {
            space().width(Fill).height(Fill).into()
        }
    }

    // Keep one worker in flight. Rapid slider changes only queue the latest blur.
    pub fn sync_wallpaper(&mut self) -> Task<Message> {
        if *crate::runtime::LITE {
            return Task::none();
        }
        let w = &self.cfg.window;
        let state = &mut self.custom;
        if state.loading
            || (state.loaded_path == w.wallpaper && state.loaded_blur == w.wallpaper_blur)
        {
            return Task::none();
        }
        state.loaded_path.clone_from(&w.wallpaper);
        state.loaded_blur = w.wallpaper_blur;
        if w.wallpaper.is_empty() {
            state.image = None;
            return Task::none();
        }
        state.loading = true;
        let path = w.wallpaper.clone();
        let blur = w.wallpaper_blur;
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(decode(path, blur));
        });
        Task::perform(
            async move {
                rx.recv()
                    .await
                    .unwrap_or_else(|_| Err("Image worker stopped".into()))
            },
            |result| Message::Custom(Msg::Loaded(result)),
        )
    }

    fn set_color(&mut self, c: Color) {
        if self.cfg.theme.automatic {
            if !is_dark() {
                self.cfg.theme.name = "daylight".into()
            }
            self.cfg.theme.automatic = false;
        }
        let colors = &mut self.cfg.theme.colors;
        let index = self.custom.slot;
        if colors.len() <= index {
            colors.resize(index + 1, String::new())
        }
        colors[index] = hex(c);
        self.pending = Some(Instant::now());
    }

    pub fn custom_update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Choose => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Choose wallpaper")
                            .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
                            .pick_file()
                            .await
                            .map(|f| f.path().display().to_string())
                    },
                    |path| Message::Custom(Msg::Path(path)),
                );
            }
            Msg::Path(None) => {}
            Msg::Path(Some(path)) => {
                let mut cfg = self.cfg.clone();
                cfg.window.wallpaper = path;
                self.custom.loaded_path.clear();
                self.custom.image = None;
                return self.handle(Message::Change(Box::new(cfg)));
            }
            Msg::Loaded(result) => {
                self.custom.loading = false;
                if self.custom.loaded_path == self.cfg.window.wallpaper
                    && self.custom.loaded_blur == self.cfg.window.wallpaper_blur
                {
                    match result {
                        Ok(handle) => self.custom.image = Some(handle),
                        Err(e) => {
                            self.custom.image = None;
                            self.error = Some(format!("Wallpaper: {e}"))
                        }
                    }
                }
            }
            Msg::Slot(i) => {
                self.custom.slot = i;
                self.custom.hex = None;
            }
            Msg::Hex(value) => {
                let rgb = value.trim_start_matches('#');
                if rgb.len() == 6
                    && rgb.is_ascii()
                    && let Ok(color) = rgb.parse::<Color>()
                {
                    self.set_color(color);
                    self.custom.hex = None;
                } else {
                    self.custom.hex = Some(value);
                }
            }
            Msg::Channel(i, v) => {
                let mut rgba = self.cfg.palette().slot(self.custom.slot).into_rgba8();
                rgba[i] = v;
                self.custom.hex = None;
                self.set_color(Color::from_rgb8(rgba[0], rgba[1], rgba[2]));
            }
        }
        Task::none()
    }
}
