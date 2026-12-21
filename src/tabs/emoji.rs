use std::collections::HashSet;

use iced::widget::{self, operation, scrollable};
use iced::Task as Command;

use crate::app::{content_width, Message, Move, SearchState, COLUMNS, SPACING};
use crate::assets::emojis::EMOJIS;
use crate::emoji::EmojiEntry;
use crate::search::filter;

pub const EMOJI_CATEGORIES: &[(&str, &str)] = &[
    ("Smileys & Emotion", "Smileys"),
    ("People & Body", "People"),
    ("Animals & Nature", "Animals & nature"),
    ("Food & Drink", "Food & drink"),
    ("Travel & Places", "Travel & places"),
    ("Activities", "Activities"),
    ("Objects", "Objects"),
    ("Symbols", "Symbols"),
    ("Flags", "Flags"),
];

#[derive(Debug, Clone)]
pub struct Section {
    pub title: &'static str,
    pub indices: Vec<usize>,
}

fn move_in(filtered: &[usize], cursor: &mut usize, selected: &mut usize, mv: Move) -> bool {
    if filtered.is_empty() {
        return false;
    }

    let pos = (*cursor).min(filtered.len() - 1);
    let col = pos % COLUMNS;
    let len = filtered.len();
    let next = match mv {
        Move::Up => pos.saturating_sub(COLUMNS),
        Move::Down => (pos + COLUMNS).min(len - 1),
        Move::Left => {
            if col > 0 {
                pos - 1
            } else {
                pos
            }
        }
        Move::Right => {
            if col + 1 < COLUMNS && pos + 1 < len {
                pos + 1
            } else {
                pos
            }
        }
    };

    let old_row = pos / COLUMNS;
    let new_row = next / COLUMNS;
    *cursor = next;
    *selected = filtered[next];
    old_row != new_row
}

fn scroll_y(cursor: usize) -> f32 {
    let row = cursor / COLUMNS;
    let gaps = (COLUMNS - 1) as f32 * SPACING;
    let cell_width = (content_width() - gaps) / COLUMNS as f32;
    let row_height = cell_width + SPACING;
    let y = row as f32 * row_height;
    (y - 120.0).max(0.0)
}

pub struct EmojiTab {
    pub entries: Vec<EmojiEntry>,
    pub sections: Vec<Section>,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub cursor: usize,
    pub visible: HashSet<usize>,
    pub scroll_id: widget::Id,
    pub saved_search: SearchState,
    recents: Vec<String>,
}

impl EmojiTab {
    pub fn new(recents: Vec<String>) -> Self {
        let entries: Vec<EmojiEntry> = EMOJIS.iter().map(EmojiEntry::from_type).collect();
        let mut tab = Self {
            entries,
            sections: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            cursor: 0,
            visible: HashSet::new(),
            scroll_id: "emoji-scroll".into(),
            saved_search: SearchState::new(),
            recents,
        };
        tab.reset_search();
        tab
    }

    pub fn jump_titles(&self) -> Vec<&'static str> {
        let mut titles = Vec::new();
        if !self.recents.is_empty() {
            titles.push("Recent");
        }
        for &(_, title) in EMOJI_CATEGORIES {
            titles.push(title);
        }
        titles
    }

    pub fn remember_used(&mut self, recents: Vec<String>, query: &str) {
        self.recents = recents;
        self.apply_search(query);
    }

    pub fn apply_search(&mut self, query: &str) {
        if query.trim().is_empty() {
            self.sections = self.browse_sections();
        } else {
            self.sections = vec![Section {
                title: "",
                indices: filter(&self.entries, query),
            }];
        }
        self.filtered = self
            .sections
            .iter()
            .flat_map(|section| section.indices.iter().copied())
            .collect();
        self.cursor = 0;
        self.selected = self.filtered.first().copied().unwrap_or(0);
    }

    fn browse_sections(&self) -> Vec<Section> {
        let mut sections = Vec::new();
        let recent: Vec<usize> = self
            .recents
            .iter()
            .filter_map(|emoji| self.entries.iter().position(|entry| entry.emoji == emoji))
            .take(27)
            .collect();
        if !recent.is_empty() {
            sections.push(Section {
                title: "Recent",
                indices: recent,
            });
        }

        for &(category, title) in EMOJI_CATEGORIES {
            let indices: Vec<usize> = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.category == category)
                .map(|(i, _)| i)
                .collect();
            if !indices.is_empty() {
                sections.push(Section { title, indices });
            }
        }
        sections
    }

    pub fn reset_search(&mut self) {
        self.apply_search("");
    }

    pub fn select_entry(&mut self, index: usize) {
        self.selected = index;
        if let Some(pos) = self.filtered.iter().position(|&i| i == index) {
            self.cursor = pos;
        }
    }

    pub fn move_selection(&mut self, mv: Move) -> bool {
        move_in(&self.filtered, &mut self.cursor, &mut self.selected, mv)
    }

    pub fn scroll_to_selected(&self) -> Command<Message> {
        if self.filtered.is_empty() {
            return Command::none();
        }
        let y = scroll_y(self.cursor);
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
        Some(entry.emoji.to_owned())
    }
}
