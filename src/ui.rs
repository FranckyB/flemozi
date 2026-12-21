mod grid;
mod preview;
mod styles;

use iced::widget::{
    button, center, column, container, mouse_area, row, scrollable, sensor, space, text, tooltip,
    toggler, Id,
};
use iced::font::Font;
use iced::{Alignment, Center, ContentFit, Element, Fill, Length};

use crate::app::{
    content_width, shortcut_display_name, Message, SearchKind, State, Tab, COLUMNS, JUMP_WIDTH,
    SCROLLBAR_GAP, SCROLLBAR_WIDTH, SPACING,
};
use crate::tabs::gif::{gif_cell_height, gif_column_width, shortest_column, GIF_COLUMNS, GIF_SPACING};

use grid::emoji_cell;
use preview::{empty_preview as preview_empty, preview_bar};
use styles::{
    close_button_style, content_style, copied_style, emoticon_chip_style, gif_tile_style,
    jump_active_style, jump_inactive_style, preview_style, search_bar_active_style,
    search_bar_inactive_style, search_clear_style, search_underline_style, selected_text_style, sidebar_active_style,
    sidebar_inactive_style, sidebar_settings_style, sidebar_style, subtle, thin_scrollbar_style,
    titlebar_style, window_style,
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

pub fn section_id(prefix: &str, index: usize) -> Id {
    Id::from(format!("{prefix}-section-{index}"))
}

pub fn scroll_section_into_view(scroll_id: Id, section_id: Id) -> iced::Task<Message> {
    iced::advanced::widget::operate(FindSection {
        scroll_id,
        section_id,
        content_y: None,
        section_y: None,
    })
}

struct FindSection {
    scroll_id: Id,
    section_id: Id,
    content_y: Option<f32>,
    section_y: Option<f32>,
}

impl iced::advanced::widget::Operation<Message> for FindSection {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
    ) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if id == Some(&self.scroll_id) {
            self.content_y = Some(content_bounds.y);
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: iced::Rectangle) {
        if id == Some(&self.section_id) {
            self.section_y = Some(bounds.y);
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
        match (self.content_y, self.section_y) {
            (Some(content_y), Some(section_y)) => {
                let y = (section_y - content_y).max(0.0);
                iced::advanced::widget::operation::Outcome::Chain(Box::new(
                    iced::advanced::widget::operation::scrollable::scroll_to(
                        self.scroll_id.clone(),
                        iced::advanced::widget::operation::scrollable::AbsoluteOffset {
                            x: Some(0.0),
                            y: Some(y),
                        },
                    ),
                ))
            }
            _ => iced::advanced::widget::operation::Outcome::None,
        }
    }
}

fn jump_rail(state: &State) -> Element<'_, Message> {
    let items = jump_items(state);
    let mut buttons = column![].spacing(2).width(JUMP_WIDTH);
    for (index, item) in items.into_iter().enumerate() {
        let active = index == state.jump_index;
        let icon: Element<'_, Message> = if item.emoji {
            text(item.icon)
                .size(16)
                .font(Font::with_name("Noto Color Emoji"))
                .into()
        } else {
            text(item.icon).size(11).into()
        };
        let button = button(
            container(icon)
                .width(Fill)
                .height(Fill)
                .align_x(Center)
                .align_y(Center),
        )
        .on_press(Message::JumpCategory(index))
        .style(if active {
            jump_active_style
        } else {
            jump_inactive_style
        })
        .width(JUMP_WIDTH)
        .height(JUMP_WIDTH)
        .padding(0);

        buttons = buttons.push(
            tooltip(
                button,
                container(text(item.title.clone()).size(12))
                    .padding(6)
                    .style(preview_style),
                tooltip::Position::Right,
            )
            .gap(6),
        );
    }

    scrollable(buttons)
        .width(JUMP_WIDTH)
        .height(Fill)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        ))
        .into()
}

struct JumpItem {
    icon: &'static str,
    title: String,
    emoji: bool,
}

fn jump_items(state: &State) -> Vec<JumpItem> {
    if state.combined_search() {
        return state
            .search_groups()
            .into_iter()
            .map(|kind| match kind {
                SearchKind::Emoji => JumpItem {
                    icon: "😀",
                    title: "Emojis".into(),
                    emoji: true,
                },
                SearchKind::Emoticon => JumpItem {
                    icon: ":)",
                    title: "Emoticons".into(),
                    emoji: false,
                },
                SearchKind::Gif => JumpItem {
                    icon: "GIF",
                    title: "Gifs".into(),
                    emoji: false,
                },
            })
            .collect();
    }

    match state.tab {
        Tab::Emojis => state
            .emoji
            .jump_titles()
            .into_iter()
            .map(|title| JumpItem {
                icon: emoji_category_icon(title),
                title: title.to_string(),
                emoji: true,
            })
            .collect(),
        Tab::Emoticons => state
            .emoticon
            .jump_titles()
            .into_iter()
            .map(|title| JumpItem {
                icon: emoticon_category_icon(title),
                title: title.to_string(),
                emoji: false,
            })
            .collect(),
        Tab::Gifs => {
            let mut items = Vec::new();
            if state.gif.has_recent() {
                items.push(JumpItem {
                    icon: "🕒",
                    title: "Recent".into(),
                    emoji: true,
                });
            }
            items.push(JumpItem {
                icon: "🔥",
                title: "Trending".into(),
                emoji: true,
            });
            for category in &state.gif.categories {
                items.push(JumpItem {
                    icon: gif_category_icon(category),
                    title: category.clone(),
                    emoji: true,
                });
            }
            items
        }
        Tab::Settings => Vec::new(),
    }
}

fn emoji_category_icon(title: &str) -> &'static str {
    match title {
        "Recent" => "🕒",
        "Smileys" => "😀",
        "People" => "👋",
        "Animals & nature" => "🐻",
        "Food & drink" => "🍔",
        "Travel & places" => "✈️",
        "Activities" => "⚽",
        "Objects" => "💡",
        "Symbols" => "🔣",
        "Flags" => "🏳️",
        _ => "•",
    }
}

fn emoticon_category_icon(title: &str) -> &'static str {
    match title {
        "Recent" => "<3",
        "Classic ASCII Emoticons" => ":)",
        "Happy" => "^_^",
        "Greeting" => "hi",
        "Acting cute" => "♡",
        "Sad" => ";_;",
        "Angry" => ">:|",
        "Surprised/Speechless" => ":O",
        "Animals" => "^.^",
        "Others" => "•ᴥ•",
        _ => "•",
    }
}

fn gif_category_icon(category: &str) -> &'static str {
    match category.to_ascii_lowercase().as_str() {
        "actions" => "🏃",
        "adjectives" => "💬",
        "animals" => "🐻",
        "anime" => "🌸",
        "art & design" | "art" => "🎨",
        "cartoons & comics" => "💭",
        "celebrities" => "🌟",
        "decades" => "📅",
        "emotions" => "😊",
        "fashion & beauty" => "💄",
        "food & drink" | "food" => "🍕",
        "gaming" => "🎮",
        "greetings" => "👋",
        "holidays" => "🎉",
        "identity" => "👤",
        "interests" => "⭐",
        "memes" => "😹",
        "movies" => "🎥",
        "music" => "🎵",
        "nature" => "🌿",
        "news & politics" | "news" => "📰",
        "reactions" => "😂",
        "science" => "🔬",
        "sports" => "⚽",
        "stickers" => "🏷️",
        "transportation" | "cars" => "🚗",
        "tv" => "📺",
        "weird" => "👽",
        "entertainment" => "🎬",
        "travel" => "✈️",
        _ => "✨",
    }
}

fn with_jump_rail<'a>(state: &'a State, scroll: Element<'a, Message>) -> Element<'a, Message> {
    row![jump_rail(state), scroll]
        .spacing(crate::app::JUMP_GAP)
        .width(Fill)
        .height(Fill)
        .into()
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
    let field = container(content)
        .padding([8, 4])
        .width(Fill)
        .style(if state.search_focused {
            search_bar_active_style
        } else {
            search_bar_inactive_style
        });

    let query = mouse_area(field).on_press(Message::FocusSearch);

    let mut field_row = row![query]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Fill);

    if !state.query.is_empty() {
        let clear = button(
            text("\u{00d7}")
                .size(12)
                .width(Fill)
                .height(Fill)
                .align_x(Center)
                .align_y(Center),
        )
        .on_press(Message::ClearSearch)
        .style(search_clear_style)
        .width(18)
        .height(18)
        .padding(0);
        field_row = field_row.push(clear);
    }

    column![
        field_row,
        container(space().width(Fill).height(2)).style(search_underline_style(state.search_focused)),
    ]
    .spacing(0)
    .width(Fill)
    .into()
}

pub fn main_view(state: &State) -> Element<'_, Message> {
    let titlebar = titlebar_view();
    let sidebar = sidebar_view(state);
    let content: Element<'_, Message> = if state.combined_search() {
        combined_search_view(state)
    } else {
        match state.tab {
            Tab::Emojis => emoji_view(state),
            Tab::Emoticons => emoticons_view(state),
            Tab::Gifs => gif_view(state),
            Tab::Settings => settings_view(state),
        }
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
        let mut section_index = 0usize;
        for section in &state.emoji.sections {
            if section.indices.is_empty() {
                continue;
            }
            let cells = section.indices.iter().map(|&i| {
                let cell = emoji_cell(state, i, key, false);
                key += 1;
                cell
            });
            sections = sections.push(
                container(section_header(section.title))
                    .id(section_id("emoji", section_index))
                    .width(Fill),
            );
            section_index += 1;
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
    let body = with_jump_rail(state, scroll);

    let preview = preview_bar(state);

    column![search, body, preview]
        .spacing(12)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn emoticon_cell(state: &State, i: usize, combined: bool) -> Element<'_, Message> {
    let entry = &state.emoticon.entries[i];
    let is_selected = if combined {
        state.search_pick == Some((SearchKind::Emoticon, i)) && !state.search_focused
    } else {
        i == state.emoticon.selected && !state.search_focused
    };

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
        .on_press(if combined {
            Message::SelectedHit(SearchKind::Emoticon, i)
        } else {
            Message::Selected(i)
        });

    let chip: Element<_> = if long {
        container(chip)
            .max_width(content_width().min(280.0))
            .clip(true)
            .into()
    } else {
        chip.into()
    };

    mouse_area(chip)
        .on_enter(if combined {
            Message::HoveredHit(SearchKind::Emoticon, i)
        } else {
            Message::Hovered(i)
        })
        .into()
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

    let label = text(format!("{}  ·  {}", entry.name, entry.category))
        .size(12)
        .style(subtle);

    let info = column![text_display, label].spacing(2).width(Fill);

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
        let mut section_index = 0usize;
        for section in &state.emoticon.sections {
            if section.indices.is_empty() {
                continue;
            }
            let chips = section.indices.iter().map(|&i| emoticon_cell(state, i, false));
            sections = sections.push(
                container(section_header(section.title))
                    .id(section_id("emoticon", section_index))
                    .width(Fill),
            );
            section_index += 1;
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
    let body = with_jump_rail(state, scroll);

    let preview = emoticon_preview(state);

    column![search, body, preview]
        .spacing(12)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn gif_cell(state: &State, i: usize, height: f32, combined: bool) -> Element<'_, Message> {
    let is_visible = state.gif.visible.contains(&i);
    let has_frames = state.gif.frames.contains_key(&i);
    let is_selected = if combined {
        state.search_pick == Some((SearchKind::Gif, i)) && !state.search_focused
    } else {
        i == state.gif.selected && !state.search_focused
    };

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
            .on_press(if combined {
                Message::SelectedHit(SearchKind::Gif, i)
            } else {
                Message::Selected(i)
            }),
    )
    .width(Fill)
    .height(Length::Fixed(height))
    .clip(true)
    .style(gif_tile_style(is_selected));

    sensor(tile)
        .key(i)
        .on_show(move |_| {
            if combined {
                Message::GifShown(i)
            } else {
                Message::Shown(i)
            }
        })
        .into()
}

fn gif_masonry<'a>(state: &'a State, indices: &[usize], combined: bool) -> Element<'a, Message> {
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
        columns[col].push(gif_cell(state, i, height, combined));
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

    let mut section_index = 0usize;
    if !recent.is_empty() {
        sections = sections.push(
            container(section_header("Recent"))
                .id(section_id("gif", section_index))
                .width(Fill),
        );
        section_index += 1;
        sections = sections.push(gif_masonry(state, &recent, false));
    }
    if !trending.is_empty() {
        sections = sections.push(
            container(section_header("Trending"))
                .id(section_id("gif", section_index))
                .width(Fill),
        );
        sections = sections.push(gif_masonry(state, &trending, false));
    } else {
        sections = sections.push(
            container(section_header("Trending"))
                .id(section_id("gif", section_index))
                .width(Fill),
        );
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
        gif_masonry(state, &state.gif.filtered, false)
    } else {
        gif_browse(state)
    };

    let scroll = thin_scroll(grid_content, state.gif.scroll_id.clone());
    let body = with_jump_rail(state, scroll);

    column![search, body]
        .spacing(12)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn search_preview(state: &State) -> Element<'_, Message> {
    match state.search_pick {
        Some((SearchKind::Emoji, _)) => preview_bar(state),
        Some((SearchKind::Emoticon, _)) => emoticon_preview(state),
        Some((SearchKind::Gif, index)) => {
            let Some(entry) = state.gif.entries.get(index) else {
                return preview_empty();
            };
            let title = if entry.slug.is_empty() {
                "GIF".to_string()
            } else {
                entry.slug.replace('-', " ")
            };
            let is_copied = state.copied.as_deref() == Some(entry.gif_url.as_str());
            let status = if is_copied {
                text("Copied to clipboard!").size(13).style(copied_style)
            } else {
                text("Press Enter to copy").size(13).style(subtle)
            };
            container(
                row![
                    column![text(title).size(16), text("GIF").size(12).style(subtle)].spacing(2),
                    status
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .width(Fill),
            )
            .padding(10)
            .clip(true)
            .style(preview_style)
            .into()
        }
        None => preview_empty(),
    }
}

fn combined_search_view(state: &State) -> Element<'_, Message> {
    let search = search_field(state, search_query_view(state));
    let groups = state.search_groups();
    let gif_pending = state.gif.loading && state.gif.filtered.is_empty() && state.gif.error.is_none();

    let grid_content: Element<_> = if groups.is_empty() {
        center(
            text("No results found")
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

        for (section_index, kind) in groups.into_iter().enumerate() {
            match kind {
                SearchKind::Emoji => {
                    let cells = state.emoji.filtered.iter().map(|&i| {
                        let cell = emoji_cell(state, i, key, true);
                        key += 1;
                        cell
                    });
                    sections = sections.push(
                        container(section_header("Emojis:"))
                            .id(section_id("search", section_index))
                            .width(Fill),
                    );
                    sections = sections.push(
                        iced::widget::grid(cells)
                            .columns(COLUMNS)
                            .spacing(SPACING)
                            .height(iced::widget::grid::Sizing::AspectRatio(1.0)),
                    );
                }
                SearchKind::Emoticon => {
                    let chips = state
                        .emoticon
                        .filtered
                        .iter()
                        .map(|&i| emoticon_cell(state, i, true));
                    sections = sections.push(
                        container(section_header("Emoticons:"))
                            .id(section_id("search", section_index))
                            .width(Fill),
                    );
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
                SearchKind::Gif => {
                    sections = sections.push(
                        container(section_header("Gifs:"))
                            .id(section_id("search", section_index))
                            .width(Fill),
                    );
                    if let Some(err) = state.gif.error.as_deref() {
                        sections =
                            sections.push(text(format!("Giphy error: {err}")).size(14).style(subtle));
                    } else if gif_pending {
                        sections = sections.push(text("Loading GIFs...").size(14).style(subtle));
                    } else {
                        sections = sections.push(gif_masonry(state, &state.gif.filtered, true));
                    }
                }
            }
        }

        sections.into()
    };

    let scroll = thin_scroll(grid_content, state.search_scroll_id.clone());
    let body = with_jump_rail(state, scroll);
    let preview = search_preview(state);

    column![search, body, preview]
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
        #[cfg(target_os = "linux")]
        if let Some(trigger) = state.portal_shortcut.as_deref().filter(|text| !text.is_empty()) {
            trigger.to_string()
        } else {
            shortcut_display_name(&state.config)
        }
        #[cfg(not(target_os = "linux"))]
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
