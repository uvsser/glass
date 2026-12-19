use iced::Color;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, mpsc};
use std::{env, fs, io::Write};
use toml_edit::{DocumentMut, Item};

macro_rules! section {
    ($name:ident { $($field:ident: $ty:ty = $default:expr),* $(,)? }) => {
        #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
        #[serde(default)]
        pub struct $name { $(pub $field: $ty),* }
        impl Default for $name {
            fn default() -> Self { Self { $($field: $default),* } }
        }
    }
}
section!(Window {
    blur: f32 = 28.,
    opacity: f32 = 0.42,
    adaptive: bool = false,
    wallpaper: String = String::new(),
    wallpaper_fit: String = "cover".into(),
    wallpaper_opacity: f32 = 0.6,
    wallpaper_blur: f32 = 0.,
    radius: f32 = 14.,
    padding: f32 = 22.,
    decorations: String = "custom".into()
});
section!(Font {
    family: String = "Geist Mono".into(),
    size: f32 = 13.5,
    line_height: f32 = 1.4,
    ligatures: bool = true
});
section!(Cursor {
    style: String = "block".into(),
    blink: String = "fade".into(),
    glide: bool = true
});
section!(Motion {
    spring: f32 = 0.45,
    smooth_scroll: bool = true,
    reduce: bool = false
});
section!(Scrollback {
    lines: usize = 10000,
    memory_mb: usize = 64,
    lite_memory_mb: usize = 8
});
impl Scrollback {
    pub fn budget(&self) -> usize {
        if *crate::runtime::LITE {
            self.lite_memory_mb
        } else {
            self.memory_mb
        }
    }
    pub fn set_budget(&mut self, mb: usize) {
        if *crate::runtime::LITE {
            self.lite_memory_mb = mb;
        } else {
            self.memory_mb = mb;
        }
    }
}
section!(Theme {
    name: String = "aurora".into(), automatic: bool = false, colors: Vec<String> = vec![]
});
section!(Shell {
    default: String = shells()[0].name.clone()
});
section!(Profile {
    name:String=String::new(), command:String=String::new(), cwd:String="~".into(),
    args:Vec<String>=vec![], env:HashMap<String,String>=HashMap::new(), theme:Option<String>=None
});

fn shells() -> &'static [Profile] {
    static SHELLS: OnceLock<Vec<Profile>> = OnceLock::new();
    SHELLS.get_or_init(|| {
        let mut profiles = Vec::<Profile>::new();
        let list = fs::read_to_string("/etc/shells").unwrap_or_default();
        let preferred = env::var("SHELL").unwrap_or_default();
        for path in [preferred.as_str(), "/bin/bash", "/bin/sh"]
            .into_iter()
            .chain(list.lines())
        {
            let command = Path::new(path.trim());
            let Some(name) = command.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !command.is_absolute()
                || !command.is_file()
                || !command
                    .metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
                || profiles.iter().any(|p| p.name == name)
                || matches!(name, "false" | "nologin")
            {
                continue;
            }
            profiles.push(Profile {
                name: name.into(),
                command: command.display().to_string(),
                ..Profile::default()
            });
        }
        if profiles.is_empty() {
            profiles.push(Profile {
                name: "sh".into(),
                command: "/bin/sh".into(),
                ..Profile::default()
            });
        }
        profiles
    })
}

fn shortcuts() -> BTreeMap<String, String> {
    [
        ("zen", "ctrl+shift+f11"),
        ("zoom_pane", "ctrl+shift+z"),
        ("broadcast", "ctrl+shift+b"),
        ("history", "ctrl+shift+h"),
        ("snippets", "ctrl+shift+j"),
        ("ssh", "ctrl+shift+s"),
        ("detach_tab", "ctrl+alt+d"),
        ("tools", "ctrl+alt+p"),
        ("new_window", "ctrl+shift+n"),
        ("show_open_tabs", "ctrl+shift+a"),
        ("fullscreen", "f11"),
        ("magnifier", "ctrl+shift+m"),
        ("zoom_in", "ctrl++"),
        ("zoom_out", "ctrl+-"),
        ("reset_zoom", "ctrl+0"),
        ("shortcuts", "ctrl+shift+/"),
        ("menu", "f10"),
        ("rename_tab", "ctrl+shift+r"),
        ("pin_tab", "ctrl+shift+p"),
        ("new_tab", "ctrl+shift+t"),
        ("close_tab", "ctrl+shift+w"),
        ("next_tab", "ctrl+tab"),
        ("next_pane", "ctrl+shift+o"),
        ("previous_tab", "ctrl+shift+tab"),
        ("split_right", "ctrl+shift+d"),
        ("split_down", "ctrl+shift+e"),
        ("command_palette", "ctrl+k"),
        ("settings", "ctrl+,"),
        ("quake", "f12"),
        ("copy", "ctrl+shift+c"),
        ("paste", "ctrl+shift+v"),
        ("previous_prompt", "ctrl+shift+arrowup"),
        ("search", "ctrl+shift+f"),
    ]
    .map(|(k, v)| (k.into(), v.into()))
    .into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub glass_prompt: bool,
    pub suggestions: bool,
    pub git_status: bool,
    pub restore_session: bool,
    pub copy_on_select: bool,
    pub osc52: bool,
    pub window: Window,
    pub font: Font,
    pub cursor: Cursor,
    pub motion: Motion,
    pub scrollback: Scrollback,
    pub theme: Theme,
    pub shell: Shell,
    pub keybindings: BTreeMap<String, String>,
    pub profiles: Vec<Profile>,
    #[serde(skip)]
    palettes: BTreeMap<String, Palette>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            glass_prompt: true,
            suggestions: true,
            git_status: true,
            restore_session: true,
            copy_on_select: false,
            osc52: false,
            window: Window::default(),
            font: Font::default(),
            cursor: Cursor::default(),
            motion: Motion::default(),
            scrollback: Scrollback::default(),
            theme: Theme::default(),
            shell: Shell::default(),
            keybindings: shortcuts(),
            profiles: shells().to_vec(),
            palettes: builtins(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub foreground: Color,
    pub background: Color,
    pub accent: Color,
    pub ansi: [Color; 16],
}

impl Palette {
    pub fn slot(&mut self, index: usize) -> &mut Color {
        match index {
            0 => &mut self.foreground,
            1 => &mut self.background,
            2 => &mut self.accent,
            _ => &mut self.ansi[index - 3],
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ThemeFile {
    foreground: String,
    background: String,
    accent: String,
    ansi: [String; 16],
}

impl ThemeFile {
    fn parse(text: &str) -> Result<Palette, String> {
        let file: Self = toml::from_str(text).map_err(err)?;
        let color = |s: &str| {
            if !s.is_ascii() {
                return Err(format!("Invalid color {s}"));
            }
            s.parse::<Color>().map_err(err)
        };
        let mut ansi = [Color::BLACK; 16];
        for (slot, value) in ansi.iter_mut().zip(file.ansi) {
            *slot = color(&value)?;
        }
        Ok(Palette {
            foreground: color(&file.foreground)?,
            background: color(&file.background)?,
            accent: color(&file.accent)?,
            ansi,
        })
    }
}

fn builtins() -> BTreeMap<String, Palette> {
    use iced::color;
    let aurora = Palette {
        foreground: color!(0xeef1f7),
        background: color!(0x1c1e2c),
        accent: color!(0x8ab4ff),
        ansi: [
            color!(0x353747),
            color!(0xff888f),
            color!(0x8fe3b0),
            color!(0xffd58a),
            color!(0x8ab4ff),
            color!(0xff9ec7),
            color!(0x85dce8),
            color!(0xd8dfea),
            color!(0x858ba5),
            color!(0xffb4ae),
            color!(0xb5f8cc),
            color!(0xffe6b4),
            color!(0xb2cfff),
            color!(0xffc4ed),
            color!(0xb8f9ff),
            Color::WHITE,
        ],
    };
    let tinted = |background, foreground, accent, red, green, yellow, blue, purple, cyan| {
        let mut ansi = aurora.ansi;
        for (i, c) in [red, green, yellow, blue, purple, cyan]
            .into_iter()
            .enumerate()
        {
            ansi[i + 1] = c;
            ansi[i + 9] = Color::from_rgb(c.r * 0.74 + 0.26, c.g * 0.74 + 0.26, c.b * 0.74 + 0.26);
        }
        Palette {
            foreground,
            background,
            accent,
            ansi,
        }
    };
    [
        ("aurora", aurora),
        (
            "daylight",
            Palette {
                foreground: color!(0x17263c),
                background: color!(0xf3f6fc),
                accent: color!(0x275dbd),
                ansi: [
                    color!(0x242835),
                    color!(0xb4243d),
                    color!(0x126842),
                    color!(0x88570a),
                    color!(0x1952ac),
                    color!(0x8f318a),
                    color!(0x006671),
                    color!(0x525b68),
                    color!(0x646a75),
                    color!(0xc41426),
                    color!(0x087850),
                    color!(0x936006),
                    color!(0x1749cc),
                    color!(0x962faf),
                    color!(0x087484),
                    color!(0x333547),
                ],
            },
        ),
        (
            "abyss",
            tinted(
                color!(0x071b2d),
                color!(0xe1f5ff),
                color!(0x48d6fc),
                color!(0xff858f),
                color!(0x66eac8),
                color!(0xfbdc87),
                color!(0x6faeff),
                color!(0xae98ff),
                color!(0x48d6fc),
            ),
        ),
        (
            "ember",
            tinted(
                color!(0x291c1c),
                color!(0xfce9d9),
                color!(0xffaa6d),
                color!(0xff7164),
                color!(0xbdcf80),
                color!(0xffc86a),
                color!(0x8cc6fe),
                color!(0xeb9dcb),
                color!(0x77d3da),
            ),
        ),
        (
            "orchid",
            tinted(
                color!(0x201934),
                color!(0xf3eafa),
                color!(0xcda0ff),
                color!(0xfa83ac),
                color!(0x87e7ad),
                color!(0xf9d897),
                color!(0x95aafc),
                color!(0xcda0ff),
                color!(0x82d8e2),
            ),
        ),
        (
            "pine",
            tinted(
                color!(0x12241e),
                color!(0xe4f1db),
                color!(0xbce698),
                color!(0xf08877),
                color!(0xa5de7a),
                color!(0xeac874),
                color!(0x82b9ed),
                color!(0xd89dd9),
                color!(0x78d7c8),
            ),
        ),
        (
            "midnight",
            tinted(
                color!(0x080a10),
                color!(0xe6e9f1),
                color!(0x859bff),
                color!(0xff6677),
                color!(0x61d7a4),
                color!(0xf2c965),
                color!(0x859bff),
                color!(0xc299fc),
                color!(0x6cdaef),
            ),
        ),
        (
            "coffee",
            tinted(
                color!(0x271e18),
                color!(0xf9ecda),
                color!(0xe5bc8d),
                color!(0xfa9282),
                color!(0xa9cc90),
                color!(0xe9c184),
                color!(0x94bde3),
                color!(0xd49ada),
                color!(0x95ccbd),
            ),
        ),
        (
            "cobalt",
            tinted(
                color!(0x102449),
                color!(0xe3edff),
                color!(0x7abaff),
                color!(0xff8589),
                color!(0x65e7b1),
                color!(0xfbe373),
                color!(0x7abaff),
                color!(0xc7a1ff),
                color!(0x5bdeef),
            ),
        ),
        (
            "rose",
            tinted(
                color!(0x32192b),
                color!(0xffe7ee),
                color!(0xff91aa),
                color!(0xff6984),
                color!(0xa9dcaa),
                color!(0xf8c682),
                color!(0x91b7ed),
                color!(0xd998f1),
                color!(0x93dce5),
            ),
        ),
        (
            "dusk",
            Palette {
                background: color!(0x302038),
                foreground: color!(0xffebf1),
                accent: color!(0xff9ec7),
                ..aurora
            },
        ),
        (
            "mint",
            Palette {
                background: color!(0x0f2928),
                foreground: color!(0xdffaf0),
                accent: color!(0x8fe3b0),
                ..aurora
            },
        ),
        (
            "graphite",
            Palette {
                background: color!(0x202124),
                foreground: color!(0xf1f2f4),
                accent: color!(0xc6ced9),
                ..aurora
            },
        ),
    ]
    .map(|(k, v)| (k.into(), v))
    .into()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn directory() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("glass")
}

fn theme_files() -> impl Iterator<Item = (String, PathBuf)> {
    fs::read_dir(directory().join("themes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "toml" {
                return None;
            }
            Some((path.file_stem()?.to_str()?.to_owned(), path))
        })
}

fn create(path: &Path, text: &str) -> Result<(), String> {
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(err)
}

impl Config {
    pub fn reduced(&self) -> bool {
        self.motion.reduce || *crate::runtime::LITE
    }
    pub fn themes(&self) -> impl Iterator<Item = &String> {
        self.palettes.keys()
    }

    pub fn path() -> PathBuf {
        directory().join("config.toml")
    }

    pub fn profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.name == self.shell.default)
            .or_else(|| self.profiles.first())
            .unwrap_or(&shells()[0])
    }

    pub fn palette(&self) -> Palette {
        self.palette_for(&self.theme.name)
    }

    pub fn select_theme(&mut self, name: String) {
        self.theme.name = name;
        self.theme.automatic = false;
        self.theme.colors.clear();
    }

    pub fn palette_for(&self, name: &str) -> Palette {
        let active = name == self.theme.name;
        let mut palette = if active && self.theme.automatic && !crate::custom::is_dark() {
            self.palettes["daylight"]
        } else {
            self.palettes
                .get(name)
                .copied()
                .unwrap_or(self.palettes["aurora"])
        };
        if active {
            for (index, hex) in self.theme.colors.iter().enumerate() {
                if !hex.is_empty()
                    && let Ok(value) = hex.parse()
                {
                    *palette.slot(index) = value;
                }
            }
        }
        palette
    }

    pub fn export_theme(&self, path: &Path) -> Result<(), String> {
        let p = self.palette();
        let hex = |c: Color| {
            let [r, g, b, a] = c.into_rgba8();
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        };
        let theme = ThemeFile {
            foreground: hex(p.foreground),
            background: hex(p.background),
            accent: hex(p.accent),
            ansi: p.ansi.map(hex),
        };
        create(path, &toml::to_string_pretty(&theme).map_err(err)?)
    }

    pub fn import_theme(&mut self, path: &Path) -> Result<String, String> {
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .ok_or("Invalid theme name")?
            .to_owned();
        let text = fs::read_to_string(path).map_err(err)?;
        let palette = ThemeFile::parse(&text)?;
        if builtins().contains_key(&name) {
            return Err("Choose a different filename from a built-in theme".into());
        }
        create(
            &directory().join("themes").join(format!("{name}.toml")),
            &text,
        )?;
        self.palettes.insert(name.clone(), palette);
        Ok(name)
    }

    pub fn load() -> Result<Self, String> {
        fs::create_dir_all(directory().join("themes")).map_err(err)?;
        if !Self::path().try_exists().map_err(err)? {
            create(&Self::path(), &Self::default().preview())?;
        }
        let text = fs::read_to_string(Self::path()).map_err(err)?;
        Self::parse(&text)
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut config: Self = toml::from_str(text).map_err(err)?;
        let mut keys = shortcuts();
        keys.append(&mut config.keybindings);
        config.keybindings = keys;
        for (name, path) in theme_files() {
            if config.palettes.contains_key(&name) {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(err)?;
            match ThemeFile::parse(&text) {
                Ok(p) => {
                    config.palettes.insert(name, p);
                }
                Err(e)
                    if name == config.theme.name
                        || config
                            .profiles
                            .iter()
                            .any(|p| p.theme.as_ref() == Some(&name)) =>
                {
                    return Err(format!("{}: {e}", path.display()));
                }
                Err(_) => {}
            }
        }
        config.validate(text)?;
        Ok(config)
    }

    fn validate(&self, text: &str) -> Result<(), String> {
        let w = &self.window;
        let invalid = |table: &str, key: &str, reason: &str| {
            let document = toml_edit::Document::parse(text).ok();
            let pos = document
                .as_ref()
                .and_then(|d| d.get(table)?.get(key)?.span())
                .map_or(0, |s| s.start);
            format!(
                "Line {}: {table}.{key} {reason}",
                text[..pos].lines().count().max(1)
            )
        };
        for (table, key, value, min, max) in [
            ("window", "blur", w.blur, 0., 60.),
            ("window", "opacity", w.opacity, 0., 1.),
            ("window", "wallpaper_opacity", w.wallpaper_opacity, 0., 1.),
            ("window", "wallpaper_blur", w.wallpaper_blur, 0., 60.),
            ("window", "radius", w.radius, 0., 28.),
            ("window", "padding", w.padding, 6., 40.),
            ("font", "size", self.font.size, 8., 40.),
            ("font", "line_height", self.font.line_height, 1., 2.),
            ("motion", "spring", self.motion.spring, 0.01, 5.),
        ] {
            if !(min..=max).contains(&value) {
                return Err(invalid(
                    table,
                    key,
                    &format!("must be between {min} and {max}"),
                ));
            }
        }
        if !matches!(
            w.wallpaper_fit.as_str(),
            "cover" | "fit" | "stretch" | "center"
        ) {
            return Err(invalid(
                "window",
                "wallpaper_fit",
                "must be cover, fit, stretch or center",
            ));
        }
        if !matches!(w.decorations.as_str(), "native" | "custom") {
            return Err(invalid("window", "decorations", "must be native or custom"));
        }
        if !matches!(self.cursor.style.as_str(), "block" | "bar" | "underline") {
            return Err(invalid(
                "cursor",
                "style",
                "must be block, bar or underline",
            ));
        }
        if !matches!(self.cursor.blink.as_str(), "fade" | "hard" | "off") {
            return Err(invalid("cursor", "blink", "must be fade, hard or off"));
        }
        if !(1..=4096).contains(&self.scrollback.lite_memory_mb) {
            return Err(invalid(
                "scrollback",
                "lite_memory_mb",
                "must be between 1 and 4096",
            ));
        }
        if !(1..=4096).contains(&self.scrollback.memory_mb) {
            return Err(invalid(
                "scrollback",
                "memory_mb",
                "must be between 1 and 4096",
            ));
        }
        if self.theme.colors.len() > 19
            || self
                .theme
                .colors
                .iter()
                .any(|s| !s.is_empty() && (!s.is_ascii() || s.parse::<Color>().is_err()))
        {
            return Err(invalid(
                "theme",
                "colors",
                "requires up to 19 hex colors or empty strings",
            ));
        }
        if self.scrollback.lines > 100_000 {
            return Err(invalid("scrollback", "lines", "must not exceed 100000"));
        }
        if !self.palettes.contains_key(&self.theme.name) {
            return Err(invalid(
                "theme",
                "name",
                "does not match an installed theme",
            ));
        }
        if self.profiles.is_empty()
            || self
                .profiles
                .iter()
                .any(|p| p.name.trim().is_empty() || p.command.trim().is_empty())
        {
            return Err(
                "At least one profile is required. Each profile needs a name and command.".into(),
            );
        }
        Ok(())
    }

    pub fn preview(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        let text = fs::read_to_string(&path).map_err(err)?;
        let old = Self::parse(&text)?;
        let mut doc = text.parse::<DocumentMut>().map_err(err)?;
        let mut before = old.preview().parse::<DocumentMut>().map_err(err)?;
        let mut after = self.preview().parse::<DocumentMut>().map_err(err)?;
        if old.profiles == self.profiles {
            before.remove("profiles");
            after.remove("profiles");
        }
        merge(doc.as_item_mut(), before.as_item(), after.as_item());
        let next = doc.to_string();
        if next == text {
            return Ok(());
        }
        Self::parse(&next)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        create(&tmp, &next)?;
        fs::rename(tmp, path).map_err(err)
    }
}

// Only update changed entries. Keep unrelated keys, inline comments and table order.
fn merge(target: &mut Item, before: &Item, after: &Item) {
    if !before.is_table() && before.to_string() == after.to_string() {
        return;
    }
    if let (Some(dst), Some(old), Some(new)) = (
        target.as_table_like_mut(),
        before.as_table_like(),
        after.as_table_like(),
    ) {
        for (k, v) in new.iter() {
            let prev = old.get(k).unwrap_or(&Item::None);
            if let Some(item) = dst.get_mut(k) {
                merge(item, prev, v)
            } else if prev.to_string() != v.to_string() {
                dst.insert(k, v.clone());
            }
        }
    } else {
        let decor = target.as_value().map(|v| v.decor().clone());
        *target = after.clone();
        if let (Some(v), Some(d)) = (target.as_value_mut(), decor) {
            *v.decor_mut() = d;
        }
    }
}

pub fn watch() -> Result<(RecommendedWatcher, mpsc::Receiver<()>), String> {
    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(e) = event
            && matches!(
                e.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            )
            && e.paths
                .iter()
                .any(|p| p.extension().is_some_and(|s| s == "toml"))
        {
            let _ = tx.send(());
            crate::wake();
        }
    })
    .map_err(err)?;
    watcher
        .watch(&directory(), RecursiveMode::Recursive)
        .map_err(err)?;
    Ok((watcher, rx))
}
