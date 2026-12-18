//! Fonts imported here belong to Glass only. Leave the system font catalog untouched.
use iced::{Font, advanced::graphics::text::font_system};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

fn directory() -> PathBuf {
    crate::Config::path().with_file_name("fonts")
}

fn load(bytes: Vec<u8>) {
    font_system().write().unwrap().load_font(bytes.into());
}

pub fn init() {
    for entry in fs::read_dir(directory()).into_iter().flatten().flatten() {
        if let Ok(data) = fs::read(entry.path()) {
            load(data);
        }
    }
}

// Font::with_name needs a static reference. Intern each distinct family once.
static FAMILIES: LazyLock<std::sync::RwLock<BTreeSet<&'static str>>> = LazyLock::new(|| {
    let families = font_system()
        .write()
        .unwrap()
        .raw()
        .db()
        .faces()
        .filter(|face| face.monospaced)
        .filter_map(|face| face.families.first().map(|(n, _)| n.clone()))
        .filter(|name| !name.contains("Emoji"))
        .collect::<BTreeSet<_>>();
    std::sync::RwLock::new(
        families
            .into_iter()
            .map(|n| &*Box::leak(n.into_boxed_str()))
            .collect(),
    )
});

pub fn names() -> Vec<&'static str> {
    FAMILIES.read().unwrap().iter().copied().collect()
}
pub fn font_for(name: &str) -> Font {
    FAMILIES
        .read()
        .unwrap()
        .iter()
        .find(|n| n.eq_ignore_ascii_case(name))
        .map_or(Font::MONOSPACE, |n| Font::with_name(n))
}
pub fn import(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mut db = fontdb::Database::new();
    db.load_font_data(bytes.clone());
    let name = db
        .faces()
        .find(|f| f.monospaced)
        .and_then(|f| f.families.first())
        .map(|(name, _)| name.clone())
        .ok_or("Select a monospaced TrueType or OpenType font.")?;
    let dir = directory();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(path.file_name().ok_or("Missing font filename")?);
    if !dest.exists() {
        use std::io::Write;
        fs::File::create_new(dest)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|e| e.to_string())?;
        load(bytes);
    } else if fs::read(dest).map_err(|e| e.to_string())? != bytes {
        return Err("A different font with this filename already exists.".into());
    }
    let mut families = FAMILIES.write().unwrap();
    if !families.contains(name.as_str()) {
        families.insert(Box::leak(name.clone().into_boxed_str()));
    }
    Ok(name)
}
