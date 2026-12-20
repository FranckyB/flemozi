mod grid;
mod preview;
mod styles;

use iced::widget::{
    button, center, column, container, mouse_area, row, scrollable, sensor, space, text, toggler, Id,
};
use iced::font::Font;
use iced::{Alignment, Center, ContentFit, Element, Fill, Length};

use crate::app::{
    content_width, shortcut_display_name, Message, State, Tab, COLUMNS, SCROLLBAR_GAP,
    SCROLLBAR_WIDTH, SPACING,
};
use crate::tabs::gif::{gif_cell_height, gif_column_width, shortest_column, GIF_COLUMNS, GIF_SPACING};

use grid::emoji_cell;
use preview::{empty_preview as preview_empty, preview_bar};
use styles::{
    close_button_style, content_style, copied_style, emoticon_chip_style, gif_tile_style,
    preview_style, search_bar_active_style, search_bar_inactive_style, search_underline_style,
    selected_text_style, sidebar_active_style, sidebar_inactive_style, sidebar_settings_style,
    sidebar_style, subtle, thin_scrollbar_style, titlebar_style, window_style,
};

pub use styles::{app_style, app_theme};

fn thin_scroll<'a>(
    content: impl Into<Element<'a, Message>>,
    id: Id,
) -> Element<'a, Message> {
    scrollable(content)
        .id(id)
        .width(Fill)
        .height(Fill)
        .auto_scroll(true)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(SCROLLBAR_WIDTH)
                .scroller_width(SCROLLBAR_WIDTH)
                .spacing(SCROLLBAR_GAP),
        ))
        .style(thin_scrollbar_style)
        .into()
}

fn section_header(title: &str) -> Element<'_, Message> {
    if title.is_empty() {
        space().height(0).into()
    } else {
        text(title).size(14).style(subtle).into()
    }
}

fn search_query_view(state: &State) -> Element<'_, Message> {
    if state.query.is_empty() {
        if state.search_focused {
            row![
                text("|").size(20),
                text("Search").size(18).style(subtle),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            text("Search").size(18).style(subtle).into()
        }
    } else if let Some((a, b)) = state.selection {
        let lo = a.min(b);
        let hi = a.max(b);
        let before = &state.query[..lo];
        let selected = &state.query[lo..hi];
        let after = &state.query[hi..];
        row![
            text(before).size(20),
            container(text(selected).size(20)).style(selected_text_style),
            text(after).size(20),
        ]
        .into()
    } else if state.search_focused {
        let before = &state.query[..state.cursor];
        let after = &state.query[state.cursor..];
        row![
            text(before).size(20),
            text("|").size(20),
            text(after).size(20),
        ]
        .into()
    } else {
        text(&state.query).size(20).into()
    }
}

fn search_field<'a>(state: &State, content: Element<'a, Message>) -> Element<'a, Message> {
    let field = container(
        content,
    )
    .padding([8, 4])
    .width(Fill)
    .style(if state.search_focused {
        search_bar_active_style
    } else {
        search_bar_inactive_style
    });

    mouse_area(
        column![
            field,
            container(space().width(Fill).height(2)).style(search_underline_style(state.search_focused)),
        ]
        .spacing(0)
        .width(Fill),
    )
    .on_press(Message::FocusSearch)
    .into()
}

pub fn main_view(state: &State) -> Element<'_, Message> {
    let titlebar = titlebar_view();
    let sidebar = sidebar_view(state);
    let content: Element<'_, Message> = match state.tab {
        Tab::Emojis => emoji_view(state),
        Tab::Emoticons => emoticons_view(state),
        Tab::Gifs => gif_view(state),
        Tab::Settings => settings_view(state),
    };

    container(
        column![
            container(titlebar).width(Fill).style(titlebar_style),
            row![
                container(sidebar).height(Fill).style(sidebar_style),
                container(content)
                    .width(Fill)
                    .height(Fill)
                    .clip(true)
                    .style(content_style),
            ]
            .spacing(0)
            .width(Fill)
            .height(Fill),
        ]
        .spacing(0)
        .width(Fill)
        .height(Fill),
    )
    .width(Fill)
    .height(Fill)
    .clip(true)
    .style(window_style)
    .into()
}

fn titlebar_view() -> Element<'static, Message> {
    let close_btn = button(
        text("\u{00d7}")
            .size(14)
            .width(Fill)
            .height(Fill)
            .align_x(Center)
            .align_y(Center),
    )
    .on_press(Message::TitleBarClose)
    .style(close_button_style)
    .width(20)
    .height(20)
    .padding(0);

    row![
        space::horizontal(),
        container(space().width(36).height(4)).style(|theme: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(
                theme.palette().text.scale_alpha(0.35),
            )),
            border: iced::border::rounded(2),
            ..container::Style::default()
        }),
        space::horizontal(),
        close_btn,
    ]
    .padding([4, 8])
    .align_y(Alignment::Center)
    .height(24)
    .into()
}

fn sidebar_view(state: &State) -> Element<'_, Message> {
    let emoji_icon = container(text("\u{263a}").size(18))
        .align_x(Center)
        .align_y(Center)
        .width(Fill)
        .height(Fill);

    let emoticon_icon = container(text(":)").size(14))
        .align_x(Center)
        .align_y(Center)
        .width(Fill)
        .height(Fill);

    let gif_icon = container(text("GIF").size(13))
        .align_x(Center)
        .align_y(Center)
        .width(Fill)
        .height(Fill);

    let settings_icon = container(text("\u{2699}").size(16))
        .align_x(Center)
        .align_y(Center)
        .width(Fill)
        .height(Fill);

    let emoji_btn = button(emoji_icon)
        .on_press(Message::TabSelected(Tab::Emojis))
        .style(if state.tab == Tab::Emojis {
            sidebar_active_style
        } else {
            sidebar_inactive_style
        })
        .width(42)
        .height(42)
        .padding(0);

    let gif_btn = button(gif_icon)
        .on_press(Message::TabSelected(Tab::Gifs))
        .style(if state.tab == Tab::Gifs {
            sidebar_active_style
        } else {
            sidebar_inactive_style
        })
        .width(42)
        .height(42)
        .padding(0);

    let emoticon_btn = button(emoticon_icon)
        .on_press(Message::TabSelected(Tab::Emoticons))
        .style(if state.tab == Tab::Emoticons {
            sidebar_active_style
        } else {
            sidebar_inactive_style
        })
        .width(42)
        .height(42)
        .padding(0);

    let settings_btn = button(settings_icon)
        .on_press(Message::TabSelected(Tab::Settings))
        .style(sidebar_settings_style)
        .width(42)
        .height(42)
        .padding(0);

    column![
        emoji_btn,
        gif_btn,
        emoticon_btn,
        space::vertical(),
        settings_btn,
    ]
    .spacing(0)
    .width(42)
    .height(Fill)
    .align_x(Center)
    .into()
}

fn emoji_view(state: &State) -> Element<'_, Message> {
    let search = search_field(state, search_query_view(state));

    let grid_content: Element<_> = if state.emoji.filtered.is_empty() {
        center(
            text("No emojis found")
                .width(Fill)
                .align_x(Center)
                .size(20)
                .style(subtle),
        )
        .height(200)
        .into()
    } else {
        let mut sections = column![].spacing(14).width(Fill);
        let mut key = 0usize;
        for section in &state.emoji.sections {
            if section.indices.is_empty() {
                continue;
            }
            let cells = section.indices.iter().map(|&i| {
                let cell = emoji_cell(state, i, key);
                key += 1;
                cell
            });
            sections = sections.push(section_header(section.title));
            sections = sections.push(
                iced::widget::grid(cells)
                    .columns(COLUMNS)
                    .spacing(SPACING)
                    .height(iced::widget::grid::Sizing::AspectRatio(1.0)),
            );
        }
        sections.into()
    };

    let scroll = thin_scroll(grid_content, state.emoji.scroll_id.clone());

    let preview = preview_bar(state);

    column![search, scroll, preview]
        .spacing(12)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn emoticon_cell(state: &State, i: usize) -> Element<'_, Message> {
    let entry = &state.emoticon.entries[i];
    let is_selected = i == state.emoticon.selected && !state.search_focused;

    let long = entry.text.chars().count() > 18;
    let kaomoji_font = Font::with_name("Flemozi Kaomoji");
    let label = if long {
        text(entry.text)
            .font(kaomoji_font)
            .size(14)
            .width(Fill)
            .align_x(Center)
            .align_y(Center)
    } else {
        text(entry.text)
            .font(kaomoji_font)
            .size(16)
            .align_x(Center)
            .align_y(Center)
    };

    let chip = button(label)
        .padding([10, 14])
        .style(emoticon_chip_style(is_selected))
        .on_press(Message::Selected(i));

    if long {
        container(chip)
            .max_width(content_width().min(280.0))
            .clip(true)
            .into()
    } else {
        chip.into()
    }
}

fn emoticon_preview(state: &State) -> Element<'_, Message> {
    let (entry, is_copied) = match state.emoticon.filtered.is_empty() {
        false => match state.emoticon.entries.get(state.emoticon.selected) {
            Some(e) => (
                e,
                state.copied.as_deref() == Some(e.text),
            ),
            None => return preview_empty(),
        },
        true => return preview_empty(),
    };

    let preview_text = if entry.text.chars().count() > 42 {
        format!("{}…", entry.text.chars().take(42).collect::<String>())
    } else {
        entry.text.to_string()
    };
    let text_display = text(preview_text)
        .font(Font::with_name("Flemozi Kaomoji"))
        .size(16);

    let category = text(entry.category).size(12).style(subtle);

    let info = column![text_display, category].spacing(2).width(Fill);

    let status = if is_copied {
        text("Copied to clipboard!").size(13).style(copied_style)
    } else {
        text("Press Enter to copy").size(13).style(subtle)
    };

    container(
        row![info, status]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Fill),
    )
    .padding(10)
    .clip(true)
    .style(preview_style)
    .into()
}

fn emoticons_view(state: &State) -> Element<'_, Message> {
    let search = search_field(state, search_query_view(state));

    let grid_content: Element<_> = if state.emoticon.filtered.is_empty() {
        center(
            text("No emoticons found")
                .width(Fill)
                .align_x(Center)
                .size(20)
                .style(subtle),
        )
        .height(200)
        .into()
    } else {
        let mut sections = column![].spacing(14).width(Fill);
        for section in &state.emoticon.sections {
            if section.indices.is_empty() {
                continue;
            }
            let chips = section.indices.iter().map(|&i| emoticon_cell(state, i));
            sections = sections.push(section_header(section.title));
            sections = sections.push(
                container(
                    row(chips)
                        .spacing(8)
                        .width(Fill)
                        .wrap()
                        .vertical_spacing(8),
                )
                .max_width(content_width())
                .width(Fill),
            );
        }
        sections.into()
    };

    let scroll = thin_scroll(grid_content, state.emoticon.scroll_id.clone());

    let preview = emoticon_preview(state);

    column![search, scroll, preview]
        .spacing(12)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn gif_cell(state: &State, i: usize, height: f32) -> Element<'_, Message> {
    let is_visible = state.gif.visible.contains(&i);
    let has_frames = state.gif.frames.contains_key(&i);
    let is_selected = i == state.gif.selected && !state.search_focused;

    let cell: Element<_> = if is_visible && has_frames {
        iced_gif::gif(state.gif.frames.get(&i).unwrap())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Cover)
            .into()
    } else if is_visible {
        text("GIF")
            .size(12)
            .width(Fill)
            .height(Fill)
            .align_x(Center)
            .align_y(Center)
            .style(subtle)
            .into()
    } else {
        space().into()
    };

    let tile = container(
        button(cell)
            .width(Fill)
            .height(Fill)
            .padding(0)
            .style(button::text)
            .on_press(Message::Selected(i)),
    )
    .width(Fill)
    .height(Length::Fixed(height))
    .clip(true)
    .style(gif_tile_style(is_selected));

    sensor(tile)
        .key(i)
        .on_show(move |_| Message::Shown(i))
        .into()
}

fn gif_masonry<'a>(state: &'a State, indices: &[usize]) -> Element<'a, Message> {
    let col_width = gif_column_width();
    let mut columns: Vec<Vec<Element<'_, Message>>> =
        (0..GIF_COLUMNS).map(|_| Vec::new()).collect();
    let mut heights = vec![0.0f32; GIF_COLUMNS];

    for &i in indices {
        let col = shortest_column(&heights);
        let height = state
            .gif
            .entries
            .get(i)
            .map(|entry| gif_cell_height(entry, col_width))
            .unwrap_or(col_width * 0.72);
        columns[col].push(gif_cell(state, i, height));
        heights[col] += height + GIF_SPACING;
    }

    let cols = columns.into_iter().map(|cells| {
        column(cells)
            .spacing(GIF_SPACING)
            .width(Fill)
            .into()
    });

    row(cols).spacing(GIF_SPACING).width(Fill).into()
}

fn gif_browse(state: &State) -> Element<'_, Message> {
    let recent: Vec<usize> = (0..state.gif.recent_count).collect();
    let trending: Vec<usize> = (state.gif.recent_count..state.gif.entries.len()).collect();
    let mut sections = column![].spacing(12).width(Fill);

    if !recent.is_empty() {
        sections = sections.push(section_header("Recent"));
        sections = sections.push(gif_masonry(state, &recent));
    }
    if !trending.is_empty() {
        sections = sections.push(section_header("Trending"));
        sections = sections.push(gif_masonry(state, &trending));
    } else {
        sections = sections.push(section_header("Trending"));
        sections = sections.push(text("Loading GIFs...").size(14).style(subtle));
    }

    sections.into()
}

fn gif_view(state: &State) -> Element<'_, Message> {
    let search = search_field(state, search_query_view(state));

    let grid_content: Element<_> = if let Some(ref err) = state.gif.error {
        center(
            text(format!("Giphy error: {err}"))
                .width(Fill)
                .align_x(Center)
                .size(16)
                .style(subtle),
        )
        .height(200)
        .into()
    } else if state.gif.loading && state.gif.entries.is_empty() {
        center(
            text("Loading GIFs...")
                .width(Fill)
                .align_x(Center)
                .size(20)
                .style(subtle),
        )
        .height(200)
        .into()
    } else if state.gif.filtered.is_empty() {
        center(
            text("No GIFs found")
                .width(Fill)
                .align_x(Center)
                .size(20)
                .style(subtle),
        )
        .height(200)
        .into()
    } else if state.gif.searching {
        gif_masonry(state, &state.gif.filtered)
    } else {
        gif_browse(state)
    };

    let scroll = thin_scroll(grid_content, state.gif.scroll_id.clone());

    column![search, scroll]
        .spacing(12)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn settings_view(state: &State) -> Element<'_, Message> {
    let launch_toggle = toggler(state.config.launch_at_startup)
        .label("Launch at startup")
        .on_toggle(|_| Message::ToggleLaunchAtStartup)
        .size(20)
        .spacing(8);

    let shortcut_label = if state.capturing_shortcut {
        "Press shortcut...".to_string()
    } else {
        shortcut_display_name(&state.config)
    };
    let shortcut_header = text("Global shortcut:").size(16);
    let shortcut_text = text(shortcut_label).size(14).style(subtle);
    let record_btn = if state.capturing_shortcut {
        button(text("Cancel").size(14))
            .on_press(Message::ToggleCaptureShortcut)
            .style(button::text)
            .padding(8)
    } else {
        button(text("Record").size(14))
            .on_press(Message::ToggleCaptureShortcut)
            .style(button::text)
            .padding(8)
    };

    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut content = column![
        text("Flemozi Emoji Picker").size(20),
        text("Version 0.1.0").size(14).style(subtle),
        space::vertical().height(12),
        launch_toggle,
        space::vertical().height(12),
        shortcut_header,
        row![shortcut_text, record_btn].spacing(8).align_y(Alignment::Center),
        space::vertical().height(12),
        text("Keyboard shortcuts:").size(16),
        text("  Escape      - Clear search (when empty, close)")
            .size(14)
            .style(subtle),
        text("  Enter       - Copy emoji").size(14).style(subtle),
        text("  Arrows      - Navigate emojis").size(14).style(subtle),
    ]
    .spacing(4)
    .padding(20);

    // Linux has no tray icon, so the Settings tab provides the quit affordance.
    #[cfg(target_os = "linux")]
    {
        content = content.push(space::vertical().height(12)).push(
            button(text("Exit Flemozi").size(14))
                .on_press(Message::Quit)
                .style(button::text)
                .padding(8),
        );
    }

    container(content).width(Fill).height(Fill).into()
}
