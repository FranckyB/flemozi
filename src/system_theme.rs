//! Colors and blur preference taken from the desktop session.
//!
//! On Plasma this reads `kdeglobals` and `kwinrc`, so the picker follows the
//! user's color scheme, accent, and blur setting. Other desktops keep the
//! built-in dark palette.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use iced::Color;

#[derive(Clone, Copy)]
pub struct SystemTheme {
    pub chrome: Color,
    pub content: Color,
    pub text: Color,
    pub accent: Color,
    pub blur: bool,
}

impl SystemTheme {
    fn fallback() -> Self {
        Self {
            chrome: Color::from_rgb8(0x3c, 0x40, 0x48),
            content: Color::from_rgb8(0x10, 0x11, 0x14),
            text: Color::from_rgb8(0xee, 0xee, 0xee),
            accent: Color::from_rgb8(0x2e, 0xc4, 0xb6),
            blur: false,
        }
    }
}

struct Cache {
    theme: SystemTheme,
    kde_mtime: Option<SystemTime>,
    kwin_mtime: Option<SystemTime>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

pub fn current() -> SystemTheme {
    let kde = config_file("kdeglobals");
    let kwin = config_file("kwinrc");
    let kde_mtime = mtime(&kde);
    let kwin_mtime = mtime(&kwin);

    let mut cache = CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some(cached) = cache.as_ref() {
        if cached.kde_mtime == kde_mtime && cached.kwin_mtime == kwin_mtime {
            return cached.theme;
        }
    }

    let theme = load(&kde, &kwin);
    *cache = Some(Cache {
        theme,
        kde_mtime,
        kwin_mtime,
    });
    theme
}

pub fn blur_enabled() -> bool {
    // Windows and macOS keep the existing translucency. Linux follows KWin.
    if !cfg!(target_os = "linux") {
        return true;
    }
    current().blur
}

fn load(kde: &Path, kwin: &Path) -> SystemTheme {
    let mut theme = SystemTheme::fallback();
    let Ok(kde_text) = std::fs::read_to_string(kde) else {
        return theme;
    };
    let groups = parse_ini(&kde_text);

    if let Some(window) = groups.iter().find(|group| group.name == "Colors:Window") {
        if let Some(color) = group_color(window, "BackgroundAlternate")
            .or_else(|| group_color(window, "BackgroundNormal"))
        {
            theme.chrome = color;
        }
        if let Some(color) = group_color(window, "ForegroundNormal") {
            theme.text = color;
        }
        if let Some(color) = group_color(window, "DecorationFocus") {
            theme.accent = color;
        }
    }
    if let Some(view) = groups.iter().find(|group| group.name == "Colors:View") {
        if let Some(color) = group_color(view, "BackgroundNormal") {
            theme.content = color;
        }
    }
    if let Some(general) = groups.iter().find(|group| group.name == "General") {
        if let Some(color) = group_color(general, "AccentColor") {
            theme.accent = color;
        }
    }

    theme.blur = blur_from_kwin(kwin);
    theme
}

fn blur_from_kwin(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        // Plasma enables the blur effect by default.
        return cfg!(target_os = "linux")
            && path
                .parent()
                .is_some_and(|dir| dir.join("kdeglobals").exists());
    };
    let groups = parse_ini(&text);
    let Some(plugins) = groups.iter().find(|group| group.name == "Plugins") else {
        return true;
    };
    match plugins
        .entries
        .iter()
        .find(|(key, _)| key == "blurEnabled")
        .map(|(_, value)| value.as_str())
    {
        Some("false") | Some("0") => false,
        _ => true,
    }
}

fn config_file(name: &str) -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join(name);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config").join(name)
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

struct Group {
    name: String,
    entries: Vec<(String, String)>,
}

fn parse_ini(text: &str) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut current = Group {
        name: String::new(),
        entries: Vec::new(),
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            if !current.name.is_empty() || !current.entries.is_empty() {
                groups.push(current);
            }
            current = Group {
                name: name.to_string(),
                entries: Vec::new(),
            };
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            current
                .entries
                .push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    if !current.name.is_empty() || !current.entries.is_empty() {
        groups.push(current);
    }
    groups
}

fn group_color(group: &Group, key: &str) -> Option<Color> {
    let value = group.entries.iter().find(|(name, _)| name == key)?.1.as_str();
    parse_rgb(value)
}

fn parse_rgb(value: &str) -> Option<Color> {
    let mut parts = value.split(',');
    let r = parts.next()?.trim().parse::<u8>().ok()?;
    let g = parts.next()?.trim().parse::<u8>().ok()?;
    let b = parts.next()?.trim().parse::<u8>().ok()?;
    Some(Color::from_rgb8(r, g, b))
}
