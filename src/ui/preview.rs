use iced::widget::{container, row, text};
use iced::{Alignment, Element, Fill};
use iced::font::Font;
use iced::widget::text::Shaping;

use crate::app::{Message, State};

use super::styles::{copied_style, preview_style};

pub fn preview_bar(state: &State) -> Element<'_, Message> {
    let (entry, is_copied) = match state.emoji.filtered.is_empty() {
        false => match state.emoji.entries.get(state.emoji.selected) {
            Some(e) => (e, state.copied.as_deref() == Some(e.emoji)),
            None => return empty_preview(),
        },
        true => return empty_preview(),
    };

    let icon: Element<_> = text(entry.emoji)
        .size(40)
        .font(Font::with_name("Noto Color Emoji"))
        .shaping(Shaping::Advanced)
        .into();

    let description = text(entry.description).size(16);

    let mut preview = row![icon, description]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Fill);
    if is_copied {
        preview = preview.push(text("Copied to clipboard!").size(13).style(copied_style));
    }

    container(preview)
    .padding(10)
    .style(preview_style)
    .into()
}

pub fn empty_preview() -> Element<'static, Message> {
    container(text(" ").size(16))
        .padding(10)
        .style(preview_style)
        .into()
}
