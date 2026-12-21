#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod assets;
mod config;
mod emoji;
mod emoticon;
mod env;
mod instance;
mod recents;
mod search;
mod system_theme;
mod tabs;

mod ui;
#[cfg(target_os = "windows")]
mod win32;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod wayland_hotkey;

use app::{Flemozi, WINDOW_HEIGHT, WINDOW_WIDTH};

pub fn main() -> iced::Result {
    tracing_subscriber::fmt::init();

    // The Linux port talks to X11 for window handles, hide/show, and paste.
    // winit prefers Wayland when WAYLAND_DISPLAY is set, and Wayland ignores
    // window visibility changes, so the picker cannot hide after a selection.
    // Prefer X11/XWayland whenever an X display is available.
    #[cfg(target_os = "linux")]
    {
        wayland_hotkey::remember_session();
        prefer_x11_backend();
    }

    #[cfg(target_os = "macos")]
    unsafe {
        macos::set_activation_policy_accessory();
    }

    match instance::claim_or_signal() {
        Ok(instance::Claim::SignaledExisting) => {
            tracing::info!("Flemozi is already running; opening the picker");
            return Ok(());
        }
        Ok(instance::Claim::Primary) => {}
        Err(e) => tracing::warn!("single-instance check failed: {e}"),
    }

    application().run()
}

#[cfg(target_os = "linux")]
fn prefer_x11_backend() {
    if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
        // SAFETY: this runs at process start, before any threads are spawned.
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("WAYLAND_SOCKET");
        }
    }
}

fn application() -> iced::Application<impl iced::Program<Message = app::Message, Theme = iced::Theme>> {
    use iced::window;

    let settings = window::Settings {
        size: iced::Size::new(WINDOW_WIDTH, WINDOW_HEIGHT),
        position: window::Position::Default,
        min_size: None,
        max_size: None,
        visible: false,
        resizable: false,
        closeable: false,
        minimizable: false,
        decorations: false,
        transparent: true,
        level: window::Level::AlwaysOnTop,
        ..Default::default()
    };

    iced::application(Flemozi::new, Flemozi::update, Flemozi::view)
        .subscription(Flemozi::subscription)
        .title(Flemozi::title)
        .theme(|_: &Flemozi| ui::app_theme())
        .style(|_, theme| ui::app_style(theme))
        .window(settings)
        .font(include_bytes!("../assets/fonts/FlemoziKaomoji.ttf").as_slice())
        .exit_on_close_request(false)
}
