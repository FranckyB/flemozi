use iced::widget::{button, container, sensor, space, text};
use iced::{border, Center, Element, Fill};
use iced::font::Font;
use iced::widget::text::Shaping;

use crate::app::{Message, State};

pub fn emoji_cell<'a>(state: &'a State, i: usize, key: usize) -> Element<'a, Message> {
    let entry = &state.emoji.entries[i];
    let is_selected = i == state.emoji.selected;
    // Search results are a short list, so draw them immediately. Browse mode
    // still waits for the cell sensor so off-screen emoji stay cheap.
    let is_visible = !state.query.trim().is_empty() || state.emoji.visible.contains(&i);

    let cell: Element<_> = if is_visible {
        text(entry.emoji)
            .width(Fill)
            .height(Fill)
            .align_x(Center)
            .size(36)
            .font(Font::with_name("Noto Color Emoji"))
            .shaping(Shaping::Advanced)
            .into()
    } else {
        space().into()
    };

    let button = button(cell)
        .width(Fill)
        .height(Fill)
        .padding(1)
        .style(button::text)
        .on_press(Message::Selected(i));

    let styled: Element<_> = if is_selected && !state.search_focused {
        container(button)
            .style(move |_theme| container::Style {
                border: border::rounded(4)
                    .width(2.0)
                    .color(super::styles::accent()),
                ..container::Style::default()
            })
            .into()
    } else {
        button.into()
    };

    sensor(styled)
        .key(key)
        .on_show(move |_| Message::Shown(i))
        .into()
}
