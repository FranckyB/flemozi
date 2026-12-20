use iced::widget::{button, container, scrollable, text};
use iced::{Background, Color, Theme, border};
use iced::theme::Palette;

/// Teal accent from the old Flutter picker.
pub const ACCENT: Color = Color::from_rgb8(0x2e, 0xc4, 0xb6);
/// Lighter chrome for the titlebar and sidebar.
pub const CHROME: Color = Color::from_rgb8(0x3c, 0x40, 0x48);
/// Darker fill for the main content container.
pub const CONTENT: Color = Color::from_rgb8(0x10, 0x11, 0x14);
/// Outer window corner radius.
pub const CORNER: f32 = 12.0;

/// Near-black picker chrome, darker than iced's default Discord-like gray.
pub fn app_theme() -> Theme {
    Theme::custom(
        "Flemozi Dark",
        Palette {
            background: CONTENT,
            text: Color::from_rgb8(0xee, 0xee, 0xee),
            primary: ACCENT,
            success: Color::from_rgb8(0x2e, 0x7d, 0x32),
            warning: Color::from_rgb8(0xb7, 0x7e, 0x33),
            danger: Color::from_rgb8(0xc3, 0x42, 0x3f),
        },
    )
}

/// Window clear color. Alpha lets the compositor show the desktop through the
/// picker when the platform supports it; otherwise this reads as a solid dark fill.
pub fn app_style(theme: &Theme) -> iced::theme::Style {
    iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: theme.palette().text,
    }
}

pub fn window_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: None,
        border: border::rounded(CORNER),
        ..container::Style::default()
    }
}

pub fn titlebar_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CHROME.scale_alpha(0.78))),
        border: border::rounded(border::Radius {
            top_left: CORNER,
            top_right: CORNER,
            bottom_right: 0.0,
            bottom_left: 0.0,
        }),
        ..container::Style::default()
    }
}

pub fn sidebar_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CHROME.scale_alpha(0.78))),
        border: border::rounded(border::Radius {
            top_left: 0.0,
            top_right: 0.0,
            bottom_right: 0.0,
            bottom_left: CORNER,
        }),
        ..container::Style::default()
    }
}

pub fn content_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CONTENT.scale_alpha(0.70))),
        border: border::rounded(border::Radius {
            top_left: 0.0,
            top_right: 0.0,
            bottom_right: CORNER,
            bottom_left: 0.0,
        }),
        ..container::Style::default()
    }
}

pub fn thin_scrollbar_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let scroller = Color::from_rgba(1.0, 1.0, 1.0, 0.42);
    style.vertical_rail.background = None;
    style.vertical_rail.border = border::rounded(2);
    style.vertical_rail.scroller.background = scroller.into();
    style.vertical_rail.scroller.border = border::rounded(2);
    style.horizontal_rail.background = None;
    style.horizontal_rail.scroller.background = scroller.into();
    style
}

pub fn selected_text_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette().background;
    let accent = palette.strong.color;
    container::Style {
        background: Some(Background::Color(accent)),
        text_color: Some(palette.strong.text),
        ..container::Style::default()
    }
}

pub fn subtle(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(theme.palette().text.scale_alpha(0.5)),
    }
}

pub fn copied_style(_theme: &Theme) -> text::Style {
    text::Style {
        color: Some(ACCENT),
    }
}

pub fn preview_style(theme: &Theme) -> container::Style {
    let pair = theme.extended_palette().background.weak;

    container::Style {
        background: Some(Background::from(pair.color)),
        border: iced::border::rounded(8),
        text_color: Some(pair.text),
        ..container::Style::default()
    }
}

pub fn sidebar_active_style(_theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        background: None,
        text_color: ACCENT,
        border: border::rounded(0),
        ..button::Style::default()
    }
}

pub fn sidebar_settings_style(theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => Some(Background::Color(
            theme.palette().text.scale_alpha(0.08),
        )),
        _ => None,
    };
    button::Style {
        background: bg,
        border: border::rounded(0),
        text_color: ACCENT,
        ..button::Style::default()
    }
}

pub fn close_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(0x3a, 0xd4, 0xc6),
        _ => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: Color::from_rgb8(0x12, 0x13, 0x16),
        border: border::rounded(10),
        ..button::Style::default()
    }
}

pub fn search_bar_active_style(theme: &Theme) -> container::Style {
    container::Style {
        background: None,
        border: border::rounded(0)
            .width(0.0)
            .color(Color::TRANSPARENT),
        text_color: Some(theme.palette().text),
        ..container::Style::default()
    }
}

pub fn search_bar_inactive_style(theme: &Theme) -> container::Style {
    container::Style {
        background: None,
        border: border::rounded(0)
            .width(0.0)
            .color(Color::TRANSPARENT),
        text_color: Some(theme.palette().text),
        ..container::Style::default()
    }
}

pub fn search_underline_style(active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(if active {
            ACCENT
        } else {
            ACCENT.scale_alpha(0.55)
        })),
        ..container::Style::default()
    }
}

pub fn emoticon_chip_style(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let palette = theme.extended_palette();
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => palette.background.strong.color,
            _ => palette.background.weak.color,
        };
        let border_color = if selected {
            ACCENT
        } else {
            palette.background.weak.text.scale_alpha(0.18)
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: theme.palette().text,
            border: border::rounded(8)
                .width(if selected { 2.0 } else { 1.0 })
                .color(border_color),
            ..button::Style::default()
        }
    }
}

pub fn gif_tile_style(selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let border_color = if selected {
            ACCENT
        } else {
            theme.extended_palette().background.weak.text.scale_alpha(0.08)
        };
        container::Style {
            background: Some(Background::Color(
                theme.extended_palette().background.weak.color,
            )),
            border: border::rounded(8)
                .width(if selected { 2.0 } else { 1.0 })
                .color(border_color),
            ..container::Style::default()
        }
    }
}

pub fn sidebar_inactive_style(theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(
            theme.palette().text.scale_alpha(0.08),
        )),
        _ => None,
    };
    button::Style {
        background: bg,
        border: border::rounded(0),
        text_color: theme.palette().text.scale_alpha(0.72),
        ..button::Style::default()
    }
}
