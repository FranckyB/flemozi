use std::collections::{HashMap, HashSet};

use iced::widget::{self, operation, scrollable};
use iced::Task as Command;
use serde::{Deserialize, Serialize};

use crate::app::{content_width, Message, Move, SearchState};

const API_BASE: &str = "https://api.giphy.com/v1/gifs";
pub(crate) const GIF_COLUMNS: usize = 3;
pub(crate) const GIF_SPACING: f32 = 8.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct GifEntry {
    pub id: String,
    pub url: String,
    pub gif_url: String,
    pub preview_url: String,
    pub slug: String,
    pub rating: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

pub struct GifTab {
    pub entries: Vec<GifEntry>,
    pub frames: HashMap<usize, iced_gif::Frames>,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub visible: HashSet<usize>,
    pub loading_frames: HashSet<usize>,
    pub scroll_id: widget::Id,
    pub saved_search: SearchState,
    pub loading: bool,
    pub error: Option<String>,
    pub recent_count: usize,
    pub searching: bool,
    pub categories: Vec<String>,
    pub active_category: Option<String>,
    search_query: String,
    recent: Vec<GifEntry>,
    trending: Vec<GifEntry>,
}

pub(crate) fn gif_column_width() -> f32 {
    let gaps = (GIF_COLUMNS - 1) as f32 * GIF_SPACING;
    ((content_width() - gaps) / GIF_COLUMNS as f32).max(1.0)
}

pub(crate) fn gif_cell_height(entry: &GifEntry, col_width: f32) -> f32 {
    if entry.width > 0 && entry.height > 0 {
        (col_width * entry.height as f32 / entry.width as f32).max(64.0)
    } else {
        col_width * 0.72
    }
}

pub fn gif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

fn move_in(filtered: &[usize], selected: &mut usize, mv: Move) -> bool {
    if filtered.is_empty() {
        return false;
    }

    let pos = filtered.iter().position(|&i| i == *selected).unwrap_or(0);
    let col = pos % GIF_COLUMNS;
    let len = filtered.len();
    let next = match mv {
        Move::Up => pos.saturating_sub(GIF_COLUMNS),
        Move::Down => (pos + GIF_COLUMNS).min(len - 1),
        Move::Left => {
            if col > 0 {
                pos - 1
            } else {
                pos
            }
        }
        Move::Right => {
            if col + 1 < GIF_COLUMNS && pos + 1 < len {
                pos + 1
            } else {
                pos
            }
        }
    };

    let old_row = pos / GIF_COLUMNS;
    let new_row = next / GIF_COLUMNS;
    *selected = filtered[next];
    old_row != new_row
}

fn scroll_y(entries: &[GifEntry], filtered: &[usize], selected: usize) -> f32 {
    let col_width = gif_column_width();
    let mut heights = [0.0f32; GIF_COLUMNS];

    for &i in filtered {
        let col = shortest_column(&heights);
        if i == selected {
            return (heights[col] - 80.0).max(0.0);
        }
        let height = entries
            .get(i)
            .map(|entry| gif_cell_height(entry, col_width))
            .unwrap_or(col_width * 0.72);
        heights[col] += height + GIF_SPACING;
    }

    0.0
}

pub(crate) fn shortest_column(heights: &[f32]) -> usize {
    heights
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .unwrap_or(0)
}

impl GifTab {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            frames: HashMap::new(),
            filtered: Vec::new(),
            selected: 0,
            visible: HashSet::new(),
            loading_frames: HashSet::new(),
            scroll_id: "gif-scroll".into(),
            saved_search: SearchState::new(),
            loading: true,
            error: None,
            recent_count: 0,
            searching: false,
            categories: Vec::new(),
            active_category: None,
            search_query: String::new(),
            recent: Vec::new(),
            trending: Vec::new(),
        }
    }

    fn refresh_filtered(&mut self) {
        self.filtered = (0..self.entries.len()).collect();
        self.selected = self.filtered.first().copied().unwrap_or(0);
        self.error = None;
    }

    fn rebuild_default(&mut self) {
        self.searching = false;
        self.active_category = None;
        self.search_query.clear();
        self.entries = self.recent.clone();
        self.recent_count = self.recent.len();
        for entry in &self.trending {
            if !self.entries.iter().any(|seen| seen.id == entry.id) {
                self.entries.push(entry.clone());
            }
        }
        // Thumbnails are stored by list index. Keeping the previous frames
        // would paint the last search results over Recent and Trending.
        self.frames.clear();
        self.loading_frames.clear();
        self.visible.clear();
        self.refresh_filtered();
        self.loading = self.trending.is_empty() && self.recent.is_empty();
    }

    pub fn has_recent(&self) -> bool {
        !self.recent.is_empty()
    }

    pub fn set_recent(&mut self, entries: Vec<GifEntry>) {
        self.recent = entries;
        self.frames.clear();
        self.loading_frames.clear();
        self.visible.clear();
        self.rebuild_default();
    }

    pub fn set_trending(&mut self, entries: Vec<GifEntry>) {
        self.trending = entries;
        if !self.searching {
            self.rebuild_default();
            self.loading = false;
        }
    }

    pub fn set_category_entries(&mut self, category: String, entries: Vec<GifEntry>) {
        self.searching = true;
        self.active_category = Some(category);
        self.recent_count = 0;
        self.entries = entries;
        self.refresh_filtered();
        self.loading = false;
        self.frames.clear();
        self.loading_frames.clear();
        self.visible.clear();
    }

    pub fn set_entries(&mut self, entries: Vec<GifEntry>) {
        self.searching = true;
        self.active_category = None;
        self.recent_count = 0;
        self.entries = entries;
        self.refresh_filtered();
        self.loading = false;
        self.frames.clear();
        self.loading_frames.clear();
        self.visible.clear();
    }

    pub fn set_error(&mut self, msg: String) {
        self.entries.clear();
        self.filtered.clear();
        self.loading = false;
        self.error = Some(msg);
    }

    pub fn apply_search(&mut self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            self.rebuild_default();
            return false;
        }
        if self.search_query != query {
            self.search_query = query.to_string();
            self.searching = true;
            self.active_category = None;
            self.recent_count = 0;
            self.entries.clear();
            self.filtered.clear();
            self.frames.clear();
            self.loading_frames.clear();
            self.visible.clear();
            self.loading = true;
            self.error = None;
        }
        true
    }

    pub fn move_selection(&mut self, mv: Move) -> bool {
        move_in(&self.filtered, &mut self.selected, mv)
    }

    pub fn scroll_to_selected(&self) -> Command<Message> {
        if self.filtered.is_empty() {
            return Command::none();
        }
        let y = scroll_y(&self.entries, &self.filtered, self.selected);
        operation::scroll_to(
            self.scroll_id.clone(),
            scrollable::AbsoluteOffset { x: 0.0, y },
        )
    }

    pub fn copy_text(&self) -> Option<String> {
        let entry = self.entries.get(self.selected)?;
        if !self.filtered.contains(&self.selected) {
            return None;
        }
        Some(entry.gif_url.clone())
    }
}

// ── Minimal Giphy API response types ──

#[derive(Deserialize)]
struct GiphyResponse {
    data: Vec<GiphyGif>,
    meta: GiphyMeta,
}

#[derive(Deserialize)]
struct GiphyMeta {
    status: i64,
    msg: String,
}

#[derive(Deserialize)]
struct GiphyGif {
    id: String,
    url: String,
    slug: String,
    rating: String,
    images: GiphyImages,
}

#[derive(Deserialize)]
struct GiphyImages {
    downsized: Option<GiphyImage>,
    downsized_still: Option<GiphyImage>,
    fixed_width_small: Option<GiphyImage>,
    original: Option<GiphyImage>,
}

#[derive(Deserialize)]
struct GiphyImage {
    #[serde(default)]
    url: String,
    #[serde(default)]
    width: String,
    #[serde(default)]
    height: String,
}

fn image_url(image: Option<&GiphyImage>) -> Option<String> {
    image.and_then(|img| {
        let url = img.url.trim();
        if url.is_empty() {
            None
        } else {
            Some(url.to_string())
        }
    })
}

fn image_size(image: Option<&GiphyImage>) -> Option<(u32, u32)> {
    let image = image?;
    let width = image.width.trim().parse().ok()?;
    let height = image.height.trim().parse().ok()?;
    if width == 0 || height == 0 {
        None
    } else {
        Some((width, height))
    }
}

// ── HTTP helpers ──

fn api_key() -> Result<String, String> {
    crate::env::giphy_api_key()
        .ok_or_else(|| "GIPHY_API_KEY not set (missing from .env at build time)".to_string())
}

async fn get(path: &str, params: &[(&str, &str)]) -> Result<Vec<GifEntry>, String> {
    let key = api_key()?;
    let url = reqwest::Url::parse_with_params(
        &format!("{API_BASE}{path}"),
        std::iter::once(&("api_key", key.as_str())).chain(params),
    )
    .map_err(|e| format!("invalid URL: {e}"))?;

    let resp = reqwest::get(url)
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Giphy API returned {status}: {body}"));
    }

    let body: GiphyResponse = resp
        .json()
        .await
        .map_err(|e| format!("JSON parse failed: {e}"))?;

    if body.meta.status != 200 {
        return Err(format!("Giphy API error: {} ({})", body.meta.msg, body.meta.status));
    }

    Ok(body
        .data
        .into_iter()
        .map(|g| {
            let original_url = image_url(g.images.original.as_ref());
            let preview_url = image_url(g.images.fixed_width_small.as_ref())
                .or_else(|| image_url(g.images.downsized_still.as_ref()))
                .or_else(|| original_url.clone())
                .unwrap_or_default();
            let (width, height) = image_size(g.images.fixed_width_small.as_ref())
                .or_else(|| image_size(g.images.downsized.as_ref()))
                .or_else(|| image_size(g.images.original.as_ref()))
                .unwrap_or((0, 0));
            GifEntry {
                id: g.id,
                url: g.url,
                gif_url: image_url(g.images.downsized.as_ref())
                    .or(original_url)
                    .unwrap_or_default(),
                preview_url,
                slug: g.slug,
                rating: g.rating,
                width,
                height,
            }
        })
        .collect())
}

pub async fn download_image(url: String) -> Vec<u8> {
    let Ok(resp) = reqwest::get(&url).await else {
        return Vec::new();
    };
    resp.bytes().await.map(|b| b.to_vec()).unwrap_or_default()
}

pub async fn fetch_gif_categories() -> Result<Vec<String>, String> {
    let key = api_key()?;
    let url = reqwest::Url::parse_with_params(
        &format!("{API_BASE}/categories"),
        [("api_key", key.as_str())],
    )
    .map_err(|e| format!("invalid URL: {e}"))?;

    let resp = reqwest::get(url)
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Giphy categories returned {}", resp.status()));
    }

    let body: GiphyCategories = resp
        .json()
        .await
        .map_err(|e| format!("JSON parse failed: {e}"))?;
    if body.meta.status != 200 {
        return Err(format!("Giphy API error: {} ({})", body.meta.msg, body.meta.status));
    }

    Ok(body
        .data
        .into_iter()
        .map(|category| category.name)
        .filter(|name| !name.trim().is_empty())
        .collect())
}

#[derive(Deserialize)]
struct GiphyCategories {
    data: Vec<GiphyCategory>,
    meta: GiphyMeta,
}

#[derive(Deserialize)]
struct GiphyCategory {
    name: String,
}

pub async fn fetch_trending_gifs() -> Result<Vec<GifEntry>, String> {
    let result = get("/trending", &[("limit", "50"), ("offset", "0"), ("rating", "g")]).await;
    if let Err(ref e) = result {
        tracing::error!("Giphy trending failed: {e}");
    }
    result
}

pub async fn search_gifs(query: String) -> Result<Vec<GifEntry>, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return fetch_trending_gifs().await;
    }
    let result = get(
        "/search",
        &[
            ("q", &q),
            ("limit", "50"),
            ("offset", "0"),
            ("rating", "g"),
            ("lang", "en"),
        ],
    )
    .await;
    if let Err(ref e) = result {
        tracing::error!("Giphy search failed: {e}");
    }
    result
}
