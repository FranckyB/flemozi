use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;

use crate::config::Config;
use crate::tabs::gif::GifEntry;

const MAX_GIF_HISTORY: usize = 48;

/// Recently used emoji and emoticon keys, most recent first.
/// GIF history is stored separately and ranked by use count.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Recents {
    #[serde(default)]
    pub emojis: Vec<String>,
    #[serde(default)]
    pub emoticons: Vec<String>,
    #[serde(default)]
    pub gifs: Vec<GifRecent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GifRecent {
    pub id: String,
    #[serde(default)]
    pub url: String,
    pub gif_url: String,
    pub preview_url: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub rating: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default = "default_uses")]
    pub uses: u32,
}

fn default_uses() -> u32 {
    1
}

impl GifRecent {
    fn from_entry(entry: &GifEntry, uses: u32) -> Self {
        Self {
            id: entry.id.clone(),
            url: entry.url.clone(),
            gif_url: entry.gif_url.clone(),
            preview_url: entry.preview_url.clone(),
            slug: entry.slug.clone(),
            rating: entry.rating.clone(),
            width: entry.width,
            height: entry.height,
            uses,
        }
    }

    fn update_from(&mut self, entry: &GifEntry) {
        self.url = entry.url.clone();
        self.gif_url = entry.gif_url.clone();
        self.preview_url = entry.preview_url.clone();
        self.slug = entry.slug.clone();
        self.rating = entry.rating.clone();
        if entry.width > 0 {
            self.width = entry.width;
        }
        if entry.height > 0 {
            self.height = entry.height;
        }
    }

    pub fn to_entry(&self) -> GifEntry {
        GifEntry {
            id: self.id.clone(),
            url: self.url.clone(),
            gif_url: self.gif_url.clone(),
            preview_url: self.preview_url.clone(),
            slug: self.slug.clone(),
            rating: self.rating.clone(),
            width: self.width,
            height: self.height,
        }
    }
}

impl Recents {
    fn path() -> std::path::PathBuf {
        Config::config_dir().join("recents.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, s);
        }
    }

    pub fn promote_emoji(&mut self, emoji: &str) {
        promote(&mut self.emojis, emoji);
    }

    pub fn promote_emoticon(&mut self, text: &str) {
        promote(&mut self.emoticons, text);
    }

    pub fn record_gif(&mut self, entry: &GifEntry) {
        if entry.id.is_empty() || entry.gif_url.is_empty() {
            return;
        }

        if let Some(pos) = self.gifs.iter().position(|gif| gif.id == entry.id) {
            let mut item = self.gifs.remove(pos);
            item.uses = item.uses.saturating_add(1);
            item.update_from(entry);
            self.gifs.insert(0, item);
        } else {
            self.gifs.insert(0, GifRecent::from_entry(entry, 1));
        }

        self.gifs.sort_by(|a, b| b.uses.cmp(&a.uses));
        self.gifs.truncate(MAX_GIF_HISTORY);
    }

    pub fn gif_entries(&self) -> Vec<GifEntry> {
        self.gifs.iter().map(GifRecent::to_entry).collect()
    }
}

fn promote(list: &mut Vec<String>, item: &str) {
    list.retain(|s| s != item);
    list.insert(0, item.to_string());
}

/// Put recently used matches first, keeping unused items in their current order.
#[allow(dead_code)]
pub fn prioritize<T>(
    entries: &[T],
    filtered: Vec<usize>,
    recents: &[String],
    key: impl Fn(&T) -> &str,
) -> Vec<usize> {
    if recents.is_empty() || filtered.is_empty() {
        return filtered;
    }

    let rank: HashMap<&str, usize> = recents
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i))
        .collect();

    let mut recent = Vec::new();
    let mut rest = Vec::new();
    for i in filtered {
        let Some(entry) = entries.get(i) else {
            continue;
        };
        if rank.contains_key(key(entry)) {
            recent.push(i);
        } else {
            rest.push(i);
        }
    }

    recent.sort_by_key(|&i| rank[key(&entries[i])]);
    recent.extend(rest);
    recent
}
