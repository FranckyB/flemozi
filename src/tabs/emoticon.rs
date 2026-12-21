use std::collections::HashSet;

use iced::widget::{self, operation, scrollable};
use iced::Task as Command;

use crate::app::{Message, Move, SearchState, EMOTICON_NAV_COLUMNS};
use crate::assets::emoticons::EMOTICONS;
use crate::emoticon::{filter_emoticons, EmoticonEntry};

const CHIP_ROW_HEIGHT: f32 = 44.0;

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
    let len = filtered.len();
    let next = match mv {
        Move::Up => pos.saturating_sub(EMOTICON_NAV_COLUMNS),
        Move::Down => (pos + EMOTICON_NAV_COLUMNS).min(len - 1),
        Move::Left => pos.saturating_sub(1),
        Move::Right => (pos + 1).min(len - 1),
    };

    let old_row = pos / EMOTICON_NAV_COLUMNS;
    let new_row = next / EMOTICON_NAV_COLUMNS;
    *cursor = next;
    *selected = filtered[next];
    old_row != new_row
}

fn scroll_y(cursor: usize) -> f32 {
    let row = cursor / EMOTICON_NAV_COLUMNS;
    let y = row as f32 * CHIP_ROW_HEIGHT;
    (y - 120.0).max(0.0)
}

pub struct EmoticonTab {
    pub entries: Vec<EmoticonEntry>,
    pub sections: Vec<Section>,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub cursor: usize,
    pub visible: HashSet<usize>,
    pub scroll_id: widget::Id,
    pub saved_search: SearchState,
    recents: Vec<String>,
}

impl EmoticonTab {
    pub fn new(recents: Vec<String>) -> Self {
        let entries: Vec<EmoticonEntry> = EMOTICONS
            .iter()
            .map(|t| EmoticonEntry {
                text: t.text,
                name: t.name,
                tags: t.tags,
                category: t.category,
            })
            .collect();
        let mut tab = Self {
            entries,
            sections: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            cursor: 0,
            visible: HashSet::new(),
            scroll_id: "emoticon-scroll".into(),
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
        let mut seen = Vec::new();
        for entry in &self.entries {
            if !seen.contains(&entry.category) {
                seen.push(entry.category);
                titles.push(entry.category);
            }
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
                indices: filter_emoticons(&self.entries, query),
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
            .filter_map(|text| self.entries.iter().position(|entry| entry.text == text))
            .take(18)
            .collect();
        if !recent.is_empty() {
            sections.push(Section {
                title: "Recent",
                indices: recent,
            });
        }

        let mut seen = Vec::new();
        for entry in &self.entries {
            if !seen.contains(&entry.category) {
                seen.push(entry.category);
            }
        }
        for category in seen {
            let indices: Vec<usize> = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.category == category)
                .map(|(i, _)| i)
                .collect();
            sections.push(Section {
                title: category,
                indices,
            });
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
        Some(entry.text.to_owned())
    }
}
