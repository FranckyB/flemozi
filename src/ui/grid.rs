use iced::widget::{button, container, mouse_area, sensor, space, text};
use iced::{border, Center, Element, Fill};
use iced::font::Font;
use iced::widget::text::Shaping;

use crate::app::{Message, SearchKind, State};

pub fn emoji_cell<'a>(state: &'a State, i: usize, key: usize, combined: bool) -> Element<'a, Message> {
    let entry = &state.emoji.entries[i];
    let is_selected = if combined {
        state.search_pick == Some((SearchKind::Emoji, i))
    } else {
        i == state.emoji.selected
    };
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
        .on_press(if combined {
            Message::SelectedHit(SearchKind::Emoji, i)
        } else {
            Message::Selected(i)
        });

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

    mouse_area(
        sensor(styled)
            .key(key)
            .on_show(move |_| Message::Shown(i)),
    )
    .on_enter(if combined {
        Message::HoveredHit(SearchKind::Emoji, i)
    } else {
        Message::Hovered(i)
    })
    .into()
}
