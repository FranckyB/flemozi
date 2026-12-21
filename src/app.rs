use std::sync::Mutex;

use iced::event;
use iced::mouse;
use iced::stream;
use iced::widget::{operation, scrollable};
use iced::{clipboard, window, Element, Point, Subscription, Task as Command};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};
use tracing::{info, warn};
#[cfg(not(target_os = "linux"))]
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
#[cfg(not(target_os = "linux"))]
use tray_icon::TrayIconBuilder;

use crate::config::Config;
use crate::recents::Recents;
use crate::tabs::emoji::EmojiTab;
use crate::tabs::emoticon::EmoticonTab;
use crate::tabs::gif::GifTab;
use crate::ui::main_view;

#[cfg(target_os = "windows")]
use crate::win32::{self as platform, HookKeyEvent};
#[cfg(target_os = "macos")]
use crate::macos::{self as platform, HookKeyEvent};
#[cfg(target_os = "linux")]
use crate::linux::{self as platform, HookKeyEvent};

pub const WINDOW_WIDTH: f32 = 720.0;
pub const WINDOW_HEIGHT: f32 = 540.0;
pub(crate) const SIDEBAR_WIDTH: f32 = 42.0;
pub(crate) const JUMP_WIDTH: f32 = 34.0;
pub(crate) const JUMP_GAP: f32 = 6.0;
pub(crate) const CONTENT_PAD: f32 = 12.0;
pub(crate) const COLUMNS: usize = 12;
pub(crate) const SPACING: f32 = 2.0;
pub(crate) const SCROLLBAR_WIDTH: f32 = 4.0;
pub(crate) const SCROLLBAR_GAP: f32 = 10.0;
pub(crate) const EMOTICON_NAV_COLUMNS: usize = 4;

pub(crate) fn content_width() -> f32 {
    WINDOW_WIDTH
        - SIDEBAR_WIDTH
        - JUMP_WIDTH
        - JUMP_GAP
        - CONTENT_PAD * 2.0
        - SCROLLBAR_WIDTH
        - SCROLLBAR_GAP
}

static LAST_CURSOR: Mutex<Option<Point>> = Mutex::new(None);
#[cfg(not(target_os = "linux"))]
static LOGO_BYTES: &[u8] = include_bytes!("../assets/logo.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Emojis,
    Emoticons,
    Gifs,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    Emoji,
    Emoticon,
    Gif,
}

#[derive(Debug, Clone)]
pub struct SearchState {
    pub query: String,
    pub cursor: usize,
    pub selection: Option<(usize, usize)>,
    pub search_focused: bool,
}

impl SearchState {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            cursor: 0,
            selection: None,
            search_focused: true,
        }
    }
}

pub enum Flemozi {
    Loaded(State),
}

pub struct State {
    pub query: String,
    pub cursor: usize,
    pub selection: Option<(usize, usize)>,
    pub search_focused: bool,
    pub config: Config,
    pub recents: Recents,
    pub capturing_shortcut: bool,
    #[cfg(target_os = "linux")]
    pub portal_shortcut: Option<String>,
    pub copied: Option<String>,
    pub emoji: EmojiTab,
    pub emoticon: EmoticonTab,
    pub gif: GifTab,
    pub tab: Tab,
    pub jump_index: usize,
    pub pending_jump: Option<usize>,
    pub search_pick: Option<(SearchKind, usize)>,
    pub search_scroll_id: iced::widget::Id,
    pub window_id: Option<window::Id>,
    pub our_hwnd: Option<isize>,
    pub last_foreground: Option<isize>,
    picker_focused: bool,
    hotkey_manager: Option<GlobalHotKeyManager>,
    registered_hotkey: Option<HotKey>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Selected(usize),
    SelectedHit(SearchKind, usize),
    Hovered(usize),
    HoveredHit(SearchKind, usize),
    GifShown(usize),
    #[allow(dead_code)]
    MoveSelection(Move),
    #[allow(dead_code)]
    CopySelected,
    #[allow(dead_code)]
    ClearSearch,
    Shown(usize),
    TabSelected(Tab),
    TitleBarDrag,
    TitleBarClose,
    HotkeyPressed(GlobalHotKeyEvent),
    #[cfg(target_os = "linux")]
    PortalHotkeyPressed,
    #[cfg(target_os = "linux")]
    PortalShortcutChanged(String),
    ShowRequested,
    #[cfg(not(target_os = "linux"))]
    MenuActivated(MenuEvent),
    #[cfg(target_os = "linux")]
    Quit,
    Init(Option<window::Id>),
    Setup(isize),
    DoType(String),
    HookKeyEvent(HookKeyEvent),
    ToggleLaunchAtStartup,
    ToggleCaptureShortcut,
    GifFetched(Result<Vec<crate::tabs::gif::GifEntry>, String>),
    GifSearchResult(String, Result<Vec<crate::tabs::gif::GifEntry>, String>),
    GifSearchDebounce(String),
    GifThumbnail(usize, String, Vec<u8>),
    GifPaste(Vec<u8>),
    FontLoaded(Result<(), iced::font::Error>),
    WindowFocused,
    WindowUnfocused,
    DismissPicker,
    FocusSearch,
    EnsureFocus,
    JumpCategory(usize),
    ApplyJump,
    GifCategories(Result<Vec<String>, String>),
    GifCategoryFetched(String, Result<Vec<crate::tabs::gif::GifEntry>, String>),
    SearchPaste(Option<String>),
}

#[derive(Debug, Clone, Copy)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
}

impl Flemozi {
    pub fn new() -> (Self, Command<Message>) {
        let config = Config::load();
        let recents = Recents::load();

        let mut state = State {
            query: String::new(),
            cursor: 0,
            selection: None,
            search_focused: true,
            config,
            recents: recents.clone(),
            capturing_shortcut: false,
            #[cfg(target_os = "linux")]
            portal_shortcut: None,
            copied: None,
            emoji: EmojiTab::new(recents.emojis),
            emoticon: EmoticonTab::new(recents.emoticons),
            gif: GifTab::new(),
            tab: Tab::Emojis,
            jump_index: 0,
            pending_jump: None,
            search_pick: None,
            search_scroll_id: iced::widget::Id::new("search-scroll"),
            window_id: None,
            our_hwnd: None,
            last_foreground: None,
            picker_focused: false,
            hotkey_manager: None,
            registered_hotkey: None,
        };

        let cmd = window::latest().map(Message::Init);
        let font_bytes: &[u8] = include_bytes!("../assets/NotoColorEmoji.ttf");
        let font_cmd = iced::font::load(font_bytes).map(Message::FontLoaded);
        let gif_cmd = if state.tab == Tab::Gifs {
            load_default_gifs(&mut state)
        } else {
            Command::none()
        };

        (Self::Loaded(state), Command::batch([cmd, font_cmd, gif_cmd]))
    }

    pub fn title(&self) -> String {
        "Flemozi".to_owned()
    }

    pub fn update(&mut self, message: Message) -> Command<Message> {
        let Flemozi::Loaded(state) = self;

        match message {
            Message::Init(id) => {
                state.window_id = id;
                if let Some(wid) = id {
                    return window::run(wid, |w| {
                        let hwnd = w
                            .window_handle()
                            .inspect_err(|e| warn!("Failed to get window handle: {e}"))
                            .ok()
                            .and_then(|h| match h.as_raw() {
                                #[cfg(target_os = "windows")]
                                raw_window_handle::RawWindowHandle::Win32(h) => {
                                    Some(h.hwnd.get() as isize)
                                }
                                #[cfg(target_os = "macos")]
                                raw_window_handle::RawWindowHandle::AppKit(h) => {
                                    Some(h.ns_view.as_ptr() as isize)
                                }
                                #[cfg(target_os = "linux")]
                                raw_window_handle::RawWindowHandle::Xlib(h) => {
                                    Some(h.window as isize)
                                }
                                #[cfg(target_os = "linux")]
                                raw_window_handle::RawWindowHandle::Xcb(h) => {
                                    Some(h.window.get() as isize)
                                }
                                _ => {
                                    warn!("Unknown raw window handle type on this platform");
                                    None
                                }
                            })
                            .unwrap_or(0);
                        Message::Setup(hwnd)
                    });
                }
                Command::none()
            }
            Message::Setup(hwnd) => {
                state.our_hwnd = Some(hwnd);
                platform::set_picker_window(hwnd);
                if hwnd != 0 {
                    unsafe { platform::set_window_style(hwnd); }
                } else {
                    warn!("Window handle is 0 — platform window functions will be disabled");
                }

                platform::init_keyboard_hook();
                state.register_hotkey();

                // The system tray is Windows/macOS only. On Linux the app is
                // summoned via the global hotkey and quit from the Settings tab.
                #[cfg(not(target_os = "linux"))]
                {
                    let icon = {
                        let img = image::load_from_memory(LOGO_BYTES).expect("Failed to load logo");
                        let rgba = img.to_rgba8();
                        tray_icon::Icon::from_rgba(rgba.into_raw(), img.width(), img.height())
                            .expect("Failed to create tray icon")
                    };

                    let show = MenuItem::with_id(MenuId::new("show-window"), "Show Window", true, None);
                    let exit = MenuItem::with_id(MenuId::new("exit"), "Exit", true, None);
                    if let Ok(menu) = Menu::with_items(&[&show, &PredefinedMenuItem::separator(), &exit]) {
                        if let Ok(tray) = TrayIconBuilder::new()
                            .with_icon(icon)
                            .with_tooltip("Flemozi")
                            .with_menu(Box::new(menu))
                            .build()
                        {
                            std::mem::forget(tray);
                        }
                    }
                }

                Command::none()
            }
            Message::GifFetched(result) => {
                match result {
                    Ok(entries) => {
                        state.gif.set_trending(entries);
                        if state.query.trim().is_empty() && !state.gif.searching {
                            return prefetch_gif_thumbnails(state);
                        }
                    }
                    Err(msg) => {
                        if state.query.trim().is_empty() {
                            if state.gif.entries.is_empty() {
                                state.gif.set_error(msg);
                            } else {
                                state.gif.loading = false;
                            }
                        }
                    }
                }
                Command::none()
            }
            Message::GifSearchResult(query, result) => {
                if state.query != query || state.query.trim().is_empty() {
                    return Command::none();
                }
                match result {
                    Ok(entries) => {
                        state.gif.set_entries(entries);
                        if state.tab == Tab::Gifs {
                            if let Some(&index) = state.gif.filtered.first() {
                                let _ = state.select_search_hit(SearchKind::Gif, index);
                            } else {
                                state.refresh_search_pick();
                            }
                        } else {
                            state.refresh_search_pick();
                        }
                        return prefetch_gif_thumbnails(state);
                    }
                    Err(msg) => state.gif.set_error(msg),
                }
                Command::none()
            }
            Message::GifSearchDebounce(query) => {
                if state.query == query && !state.query.trim().is_empty() {
                    return search_gifs_command(query);
                }
                Command::none()
            }
            Message::GifThumbnail(index, url, bytes) => {
                let still_current = state
                    .gif
                    .entries
                    .get(index)
                    .is_some_and(|entry| entry.preview_url == url);
                if !still_current {
                    return Command::none();
                }
                state.gif.loading_frames.remove(&index);
                if bytes.is_empty() {
                    return Command::none();
                }
                if let Some((width, height)) = crate::tabs::gif::gif_dimensions(&bytes) {
                    if let Some(entry) = state.gif.entries.get_mut(index) {
                        if entry.width == 0 || entry.height == 0 {
                            entry.width = width;
                            entry.height = height;
                        }
                    }
                }
                if let Ok(frames) = iced_gif::Frames::from_bytes(bytes) {
                    state.gif.frames.insert(index, frames);
                }
                Command::none()
            }
            Message::TabSelected(tab) => {
                if state.tab != Tab::Settings
                    && tab != Tab::Settings
                    && !state.query.trim().is_empty()
                {
                    state.tab = tab;
                    state.jump_index = 0;
                    state.pending_jump = None;
                    state.search_pick = None;
                    return Command::batch([
                        state.apply_search_edit(),
                        scroll_content_to_top(state),
                    ]);
                }

                let s = &mut state.query;
                let c = &mut state.cursor;
                let sel = &mut state.selection;
                let sf = &mut state.search_focused;
                match state.tab {
                    Tab::Emojis => {
                        state.emoji.saved_search.query = std::mem::take(s);
                        state.emoji.saved_search.cursor = *c;
                        state.emoji.saved_search.selection = sel.take();
                        state.emoji.saved_search.search_focused = *sf;
                    }
                    Tab::Emoticons => {
                        state.emoticon.saved_search.query = std::mem::take(s);
                        state.emoticon.saved_search.cursor = *c;
                        state.emoticon.saved_search.selection = sel.take();
                        state.emoticon.saved_search.search_focused = *sf;
                    }
                    Tab::Gifs => {
                        state.gif.saved_search.query = std::mem::take(s);
                        state.gif.saved_search.cursor = *c;
                        state.gif.saved_search.selection = sel.take();
                        state.gif.saved_search.search_focused = *sf;
                    }
                    Tab::Settings => {}
                }

                state.tab = tab;
                state.jump_index = 0;
                state.pending_jump = None;

                match tab {
                    Tab::Emojis => {
                        state.query = state.emoji.saved_search.query.clone();
                        state.cursor = state.emoji.saved_search.cursor;
                        state.selection = state.emoji.saved_search.selection;
                        state.search_focused = state.emoji.saved_search.search_focused;
                        state.emoji.apply_search(&state.query);
                    }
                    Tab::Emoticons => {
                        state.query = state.emoticon.saved_search.query.clone();
                        state.cursor = state.emoticon.saved_search.cursor;
                        state.selection = state.emoticon.saved_search.selection;
                        state.search_focused = state.emoticon.saved_search.search_focused;
                        state.emoticon.apply_search(&state.query);
                    }
                    Tab::Gifs => {
                        state.query = state.gif.saved_search.query.clone();
                        state.cursor = state.gif.saved_search.cursor;
                        state.selection = state.gif.saved_search.selection;
                        state.search_focused = state.gif.saved_search.search_focused;
                        if state.query.trim().is_empty() {
                            return Command::batch([
                                load_default_gifs(state),
                                scroll_content_to_top(state),
                            ]);
                        }
                    }
                    Tab::Settings => {
                        state.query.clear();
                        state.cursor = 0;
                        state.selection = None;
                        state.search_focused = true;
                        state.search_pick = None;
                        state.emoji.reset_search();
                        state.emoticon.reset_search();
                        state.gif.apply_search("");
                    }
                }
                if tab != Tab::Settings && !state.query.trim().is_empty() {
                    return Command::batch([
                        state.apply_search_edit(),
                        scroll_content_to_top(state),
                    ]);
                }
                scroll_content_to_top(state)
            }
            Message::JumpCategory(index) => jump_to_category(state, index),
            Message::ApplyJump => {
                let Some(index) = state.pending_jump.take() else {
                    return Command::none();
                };
                scroll_to_jump(state, index)
            }
            Message::GifCategories(result) => {
                match result {
                    Ok(categories) => state.gif.categories = categories,
                    Err(err) => warn!("Giphy categories failed: {err}"),
                }
                Command::none()
            }
            Message::GifCategoryFetched(category, result) => {
                if state.gif.active_category.as_deref() != Some(category.as_str()) {
                    return Command::none();
                }
                match result {
                    Ok(entries) => {
                        state.gif.set_category_entries(category, entries);
                        return Command::batch([
                            prefetch_gif_thumbnails(state),
                            scroll_gif_to_top(state),
                        ]);
                    }
                    Err(msg) => state.gif.set_error(msg),
                }
                Command::none()
            }
            Message::EnsureFocus => {
                if platform::is_hook_active() {
                    #[cfg(target_os = "linux")]
                    platform::focus_picker();
                    if let Some(id) = state.window_id {
                        return window::gain_focus(id);
                    }
                }
                Command::none()
            }
            Message::FocusSearch => {
                state.search_focused = true;
                if state.selection.is_none() {
                    state.cursor = state.query.len();
                }
                Command::none()
            }
            Message::ToggleLaunchAtStartup => {
                state.config.launch_at_startup = !state.config.launch_at_startup;
                state.config.apply_launch_at_startup();
                state.config.save();
                Command::none()
            }
            Message::ToggleCaptureShortcut => {
                state.capturing_shortcut = !state.capturing_shortcut;
                Command::none()
            }
            Message::TitleBarDrag => {
                if let Some(id) = state.window_id {
                    window::drag::<Message>(id)
                } else {
                    Command::none()
                }
            }
            Message::TitleBarClose => {
                info!("TitleBarClose: disabling hook");
                platform::set_hook_active(false);
                platform::picker_hidden();
                state.picker_focused = false;
                state.hide()
            }
            Message::WindowFocused => {
                if platform::is_hook_active() {
                    state.picker_focused = true;
                }
                Command::none()
            }
            Message::WindowUnfocused => {
                if platform::is_hook_active() && state.picker_focused {
                    info!("WindowUnfocused: hiding picker");
                    return state.dismiss();
                }
                Command::none()
            }
            Message::DismissPicker => {
                if platform::is_hook_active() {
                    info!("DismissPicker: hiding picker");
                    return state.dismiss();
                }
                Command::none()
            }
            Message::HotkeyPressed(_event) => {
                if platform::is_hook_active() {
                    return Command::none();
                }
                state.show_picker()
            }
            #[cfg(target_os = "linux")]
            Message::PortalHotkeyPressed => {
                if platform::is_hook_active() {
                    return Command::none();
                }
                state.show_picker()
            }
            #[cfg(target_os = "linux")]
            Message::PortalShortcutChanged(trigger) => {
                state.portal_shortcut = Some(trigger);
                Command::none()
            }
            Message::ShowRequested => {
                info!("ShowRequested: opening picker from a second launch");
                state.show_picker()
            }
            #[cfg(target_os = "linux")]
            Message::Quit => {
                info!("Quit requested");
                if let Some(id) = state.window_id {
                    window::close::<Message>(id)
                } else {
                    Command::none()
                }
            }
            #[cfg(not(target_os = "linux"))]
            Message::MenuActivated(event) => {
                info!("MenuActivated: id={}", event.id().0);
                if event.id().0 == "exit" {
                    if let Some(id) = state.window_id {
                        window::close::<Message>(id)
                    } else {
                        Command::none()
                    }
                } else if event.id().0 == "show-window" {
                    state.last_foreground = Some(platform::foreground_window());
                    platform::set_hook_active(true);
                    platform::picker_shown();
                    state.picker_focused = false;
                    let hwnd = state.our_hwnd.unwrap_or(0);
                    if hwnd != 0 {
                        let (cx, cy) = platform::get_cursor_pos();
                        let (wx, wy) = platform::clamp_window_position(
                            cx,
                            cy,
                            WINDOW_WIDTH as i32,
                            WINDOW_HEIGHT as i32,
                        );
                        info!("MenuActivated: showing window at ({wx},{wy})");
                        unsafe { platform::show_no_activate(hwnd, wx, wy); }
                        return state.reset_for_open();
                    }
                    Command::none()
                } else {
                    Command::none()
                }
            }
            Message::DoType(emoji) => {
                info!("DoType: emoji_len={}", emoji.len());
                unsafe { platform::paste_emoji(&emoji); }
                info!("DoType: paste_emoji returned");
                Command::none()
            }
            Message::GifPaste(bytes) => {
                info!("GifPaste: bytes={}", bytes.len());
                unsafe { platform::paste_gif_file(&bytes); }
                info!("GifPaste: paste_gif_file returned");
                Command::none()
            }
            Message::FontLoaded(result) => {
                match result {
                    Ok(()) => info!("Noto Color Emoji font loaded"),
                    Err(e) => warn!("Failed to load Noto Color Emoji: {e:?}"),
                }
                Command::none()
            }
            Message::Selected(i) => {
                info!("Selected: index={i}");
                let ok = match state.tab {
                    Tab::Emojis => {
                        if state.emoji.filtered.contains(&i) {
                            state.emoji.select_entry(i);
                            true
                        } else {
                            false
                        }
                    }
                    Tab::Emoticons => {
                        if state.emoticon.filtered.contains(&i) {
                            state.emoticon.select_entry(i);
                            true
                        } else {
                            false
                        }
                    }
                    Tab::Gifs => {
                        if state.gif.filtered.contains(&i) {
                            state.gif.selected = i;
                            true
                        } else {
                            false
                        }
                    }
                    Tab::Settings => false,
                };
                if ok {
                    platform::set_hook_active(false);
                    state.copy()
                } else {
                    Command::none()
                }
            }
            Message::SelectedHit(kind, i) => {
                if !state.select_search_hit(kind, i) {
                    return Command::none();
                }
                platform::set_hook_active(false);
                state.copy()
            }
            Message::Hovered(i) => {
                match state.tab {
                    Tab::Emojis if state.emoji.filtered.contains(&i) => {
                        state.emoji.select_entry(i);
                    }
                    Tab::Emoticons if state.emoticon.filtered.contains(&i) => {
                        state.emoticon.select_entry(i);
                    }
                    _ => {}
                }
                Command::none()
            }
            Message::HoveredHit(kind, i) => {
                let _ = state.select_search_hit(kind, i);
                Command::none()
            }
            Message::MoveSelection(mv) => {
                info!("MoveSelection: {mv:?}");
                if state.move_selection(mv) {
                    state.scroll_to_selected()
                } else {
                    Command::none()
                }
            }
            Message::CopySelected => {
                info!("CopySelected: disabling hook");
                platform::set_hook_active(false);
                state.copy()
            }
            Message::ClearSearch => {
                state.query.clear();
                state.cursor = 0;
                state.selection = None;
                state.apply_search_edit()
            }
            Message::Shown(i) => {
                if state.combined_search() {
                    state.emoji.visible.insert(i);
                    state.emoticon.visible.insert(i);
                    return Command::none();
                }
                match state.tab {
                    Tab::Emojis => {
                        state.emoji.visible.insert(i);
                    }
                    Tab::Emoticons => {
                        state.emoticon.visible.insert(i);
                    }
                    Tab::Gifs => {
                        return state.show_gif(i);
                    }
                    Tab::Settings => {}
                }
                Command::none()
            }
            Message::GifShown(i) => state.show_gif(i),
            Message::HookKeyEvent(ev) => {
                let HookKeyEvent { key, ctrl, shift, alt, super_key } = ev;
                info!("HookKeyEvent: key={key:?} ctrl={ctrl} shift={shift} alt={alt} super={super_key}");

                if state.capturing_shortcut && (ctrl || alt || shift || super_key || !matches!(key, platform::HookKey::Char(_))) {
                    state.capturing_shortcut = false;
                    state.config.shortcut_ctrl = ctrl;
                    state.config.shortcut_alt = alt;
                    state.config.shortcut_shift = shift;
                    state.config.shortcut_super = super_key;
                    state.config.shortcut_code = hookkey_to_code_name(&key);
                    #[cfg(target_os = "linux")]
                    {
                        // Drop the portal label so Settings shows the newly recorded combo
                        // while the compositor default is being replaced.
                        state.portal_shortcut = None;
                    }
                    #[cfg(target_os = "linux")]
                    if crate::wayland_hotkey::is_active() {
                        crate::wayland_hotkey::rebind(&state.config);
                    } else {
                        state.register_hotkey();
                    }
                    #[cfg(not(target_os = "linux"))]
                    state.register_hotkey();
                    state.config.save();
                    return Command::none();
                }

                let mut re_filter = true;
                let mut clipboard_cmd = Command::none();
                let clipboard_mod = ctrl || (cfg!(target_os = "macos") && super_key);
                match key {
                    platform::HookKey::Char(ch) if ctrl && ch.eq_ignore_ascii_case(&'a') => {
                        state.search_focused = true;
                        state.cursor = state.query.len();
                        state.selection = Some((0, state.query.len()));
                        re_filter = false;
                    }
                    platform::HookKey::Char(ch)
                        if clipboard_mod && ch.eq_ignore_ascii_case(&'c') =>
                    {
                        state.search_focused = true;
                        re_filter = false;
                        if let Some(text) = state.search_copy_text() {
                            clipboard_cmd = clipboard::write(text);
                        }
                    }
                    platform::HookKey::Char(ch)
                        if clipboard_mod && ch.eq_ignore_ascii_case(&'x') =>
                    {
                        state.search_focused = true;
                        if let Some(text) = state.search_cut_text() {
                            clipboard_cmd = clipboard::write(text);
                        } else {
                            re_filter = false;
                        }
                    }
                    platform::HookKey::Char(ch)
                        if clipboard_mod && ch.eq_ignore_ascii_case(&'v') =>
                    {
                        state.search_focused = true;
                        return clipboard::read().map(Message::SearchPaste);
                    }
                    platform::HookKey::Char(_) if clipboard_mod => {
                        // Other Ctrl shortcuts must not type the letter into search.
                        state.search_focused = true;
                        re_filter = false;
                    }
                    platform::HookKey::Char(ch) => {
                        state.search_focused = true;
                        if let Some((a, b)) = state.selection.take() {
                            let lo = a.min(b);
                            let hi = a.max(b);
                            state.query.replace_range(lo..hi, "");
                            state.cursor = lo;
                        }
                        state.query.insert(state.cursor, ch);
                        state.cursor += 1;
                    }
                    platform::HookKey::Backspace if ctrl => {
                        state.search_focused = true;
                        state.selection = None;
                        let before = &state.query[..state.cursor];
                        let word_start = before
                            .rfind(|c: char| c == ' ')
                            .map(|i| i + 1)
                            .unwrap_or(0);
                        state.query.replace_range(word_start..state.cursor, "");
                        state.cursor = word_start;
                    }
                    platform::HookKey::Backspace => {
                        state.search_focused = true;
                        if let Some((a, b)) = state.selection.take() {
                            let lo = a.min(b);
                            let hi = a.max(b);
                            state.query.replace_range(lo..hi, "");
                            state.cursor = lo;
                        } else if state.cursor > 0 {
                            let lo = state.cursor - 1;
                            state.query.remove(lo);
                            state.cursor = lo;
                        }
                    }
                    platform::HookKey::Delete if ctrl => {
                        state.search_focused = true;
                        state.selection = None;
                        let after = &state.query[state.cursor..];
                        let word_end = after
                            .find(|c: char| c == ' ')
                            .map(|i| state.cursor + i + 1)
                            .unwrap_or(state.query.len());
                        state.query.replace_range(state.cursor..word_end, "");
                    }
                    platform::HookKey::Delete => {
                        state.search_focused = true;
                        if let Some((a, b)) = state.selection.take() {
                            let lo = a.min(b);
                            let hi = a.max(b);
                            state.query.replace_range(lo..hi, "");
                            state.cursor = lo;
                        } else if state.cursor < state.query.len() {
                            state.query.remove(state.cursor);
                        }
                    }
                    platform::HookKey::Left if state.search_focused => {
                        if ctrl {
                            let word_start = state
                                .query[..state.cursor]
                                .rfind(|c: char| c == ' ')
                                .map(|i| i + 1)
                                .unwrap_or(0);
                            if shift {
                                let anchor = state.selection.map_or(state.cursor, |(a, _)| a);
                                state.selection = Some((anchor, word_start));
                            } else {
                                state.selection = None;
                            }
                            state.cursor = word_start;
                        } else if shift {
                            let anchor = state.selection.map_or(state.cursor, |(a, _)| a);
                            if state.cursor > 0 {
                                state.cursor -= 1;
                            }
                            state.selection = Some((anchor, state.cursor));
                        } else {
                            state.selection = None;
                            if state.cursor > 0 {
                                state.cursor -= 1;
                            }
                        }
                        re_filter = false;
                    }
                    platform::HookKey::Left => {
                        state.move_selection(Move::Left);
                        return Command::none();
                    }
                    platform::HookKey::Right if state.search_focused => {
                        if ctrl {
                            let after = &state.query[state.cursor..];
                            let word_end = after
                                .find(|c: char| c == ' ')
                                .map(|i| state.cursor + i + 1)
                                .unwrap_or(state.query.len());
                            if shift {
                                let anchor = state.selection.map_or(state.cursor, |(_, b)| b);
                                state.selection = Some((anchor, word_end));
                            } else {
                                state.selection = None;
                            }
                            state.cursor = word_end;
                        } else if shift {
                            let anchor = state.selection.map_or(state.cursor, |(_, b)| b);
                            if state.cursor < state.query.len() {
                                state.cursor += 1;
                            }
                            state.selection = Some((anchor, state.cursor));
                        } else {
                            state.selection = None;
                            if state.cursor < state.query.len() {
                                state.cursor += 1;
                            }
                        }
                        re_filter = false;
                    }
                    platform::HookKey::Right => {
                        state.move_selection(Move::Right);
                        return Command::none();
                    }
                    platform::HookKey::Home if state.search_focused => {
                        if shift {
                            let anchor = state.selection.map_or(state.cursor, |(a, _)| a);
                            state.selection = Some((anchor, 0));
                        } else {
                            state.selection = None;
                        }
                        state.cursor = 0;
                        re_filter = false;
                    }
                    platform::HookKey::End if state.search_focused => {
                        let len = state.query.len();
                        if shift {
                            let anchor = state.selection.map_or(state.cursor, |(_, b)| b);
                            state.selection = Some((anchor, len));
                        } else {
                            state.selection = None;
                        }
                        state.cursor = len;
                        re_filter = false;
                    }
                    platform::HookKey::Home | platform::HookKey::End => {
                        re_filter = false;
                    }
                    platform::HookKey::Up if state.search_focused => {
                        state.search_focused = false;
                    }
                    platform::HookKey::Up => {
                        let at_top = if state.combined_search() {
                            state.search_hits().first().copied() == state.search_pick
                        } else {
                            match state.tab {
                                Tab::Emojis => state.emoji.filtered.first().is_some_and(|&f| f == state.emoji.selected),
                                Tab::Emoticons => state.emoticon.filtered.first().is_some_and(|&f| f == state.emoticon.selected),
                                Tab::Gifs => state.gif.filtered.first().is_some_and(|&f| f == state.gif.selected),
                                Tab::Settings => true,
                            }
                        };
                        if at_top {
                            state.search_focused = true;
                        } else if state.move_selection(Move::Up) {
                            return state.scroll_to_selected();
                        }
                        re_filter = false;
                    }
                    platform::HookKey::Down if state.search_focused => {
                        state.search_focused = false;
                        re_filter = false;
                    }
                    platform::HookKey::Down => {
                        if state.move_selection(Move::Down) {
                            return state.scroll_to_selected();
                        }
                        re_filter = false;
                    }
                    platform::HookKey::Enter if state.search_focused => {
                        state.search_focused = false;
                        re_filter = false;
                    }
                    platform::HookKey::Enter => {
                        platform::set_hook_active(false);
                        platform::picker_hidden();
                        state.picker_focused = false;
                        return state.copy();
                    }
                    platform::HookKey::Escape => {
                        if state.query.is_empty() {
                            platform::set_hook_active(false);
                            platform::picker_hidden();
                            state.picker_focused = false;
                            return state.hide();
                        } else {
                            state.query.clear();
                            state.cursor = 0;
                            state.selection = None;
                        }
                    }
                }
                info!("HookKeyEvent: handled, re_filter={re_filter}");
                if re_filter {
                    Command::batch([clipboard_cmd, state.apply_search_edit()])
                } else {
                    clipboard_cmd
                }
            }
            Message::SearchPaste(text) => {
                let Some(text) = text else {
                    return Command::none();
                };
                if !state.insert_search_paste(&text) {
                    return Command::none();
                }
                state.apply_search_edit()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let Flemozi::Loaded(state) = self;
        main_view(state)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            window::close_requests().map(|_id| Message::TitleBarClose),
            window_focus_subscription(),
            titlebar_drag_subscription(),
            Subscription::run(external_events),
            // On X11 there is no global keyboard hook: while the picker is
            // focused, translate iced's own keyboard events into the same
            // HookKeyEvent stream the other platforms feed through a channel.
            #[cfg(target_os = "linux")]
            linux_keyboard_subscription(),
        ])
    }
}

#[cfg(target_os = "linux")]
fn linux_keyboard_subscription() -> Subscription<Message> {
    use iced::keyboard;
    event::listen_raw(|event, _status, _window| {
        if !platform::is_hook_active() {
            return None;
        }
        match event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modified_key,
                text,
                modifiers,
                ..
            }) => crate::linux::from_iced_key(&key, &modified_key, text.as_deref(), modifiers)
                .map(Message::HookKeyEvent),
            _ => None,
        }
    })
}

fn cursor_pos() -> Option<Point> {
    LAST_CURSOR
        .lock()
        .inspect_err(|e| warn!("Cursor mutex poisoned: {e}"))
        .ok()
        .and_then(|guard| *guard)
}

fn window_focus_subscription() -> Subscription<Message> {
    event::listen_raw(|event, _status, _window| match event {
        iced::Event::Window(window::Event::Focused) => Some(Message::WindowFocused),
        iced::Event::Window(window::Event::Unfocused) => Some(Message::WindowUnfocused),
        _ => None,
    })
}

fn titlebar_drag_subscription() -> Subscription<Message> {
    event::listen_raw(|event, _status, _window| match event {
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
            if let Ok(mut pos) = LAST_CURSOR.lock() {
                *pos = Some(position);
            }
            None
        }
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            if let Some(pos) = cursor_pos() {
                if pos.y > 0.0 && pos.y < 24.0 && pos.x < WINDOW_WIDTH - 36.0 {
                    return Some(Message::TitleBarDrag);
                }
            }
            None
        }
        _ => None,
    })
}

fn external_events() -> impl iced::futures::Stream<Item = Message> {
    stream::channel(64, async move |mut output| {
        let hotkey_rx = GlobalHotKeyEvent::receiver();
        #[cfg(not(target_os = "linux"))]
        let menu_rx = MenuEvent::receiver();

        loop {
            while let Ok(event) = hotkey_rx.try_recv() {
                info!("external_events: hotkey received");
                if output.try_send(Message::HotkeyPressed(event)).is_err() {
                    warn!("Hotkey event channel closed");
                }
            }
            #[cfg(not(target_os = "linux"))]
            while let Ok(event) = menu_rx.try_recv() {
                info!("external_events: menu received");
                if output.try_send(Message::MenuActivated(event)).is_err() {
                    warn!("Menu event channel closed");
                }
            }
            while let Some(key) = platform::try_recv_hook_key() {
                info!("external_events: hook key received");
                if output.try_send(Message::HookKeyEvent(key)).is_err() {
                    warn!("Hook key channel closed");
                }
            }
            if platform::take_dismiss_request()
                && output.try_send(Message::DismissPicker).is_err()
            {
                warn!("Dismiss channel closed");
            }
            if crate::instance::take_show_request()
                && output.try_send(Message::ShowRequested).is_err()
            {
                warn!("Show request channel closed");
            }
            #[cfg(target_os = "linux")]
            if crate::wayland_hotkey::take_activated()
                && output.try_send(Message::PortalHotkeyPressed).is_err()
            {
                warn!("Portal hotkey channel closed");
            }
            #[cfg(target_os = "linux")]
            if let Some(trigger) = crate::wayland_hotkey::take_trigger_update()
                && output
                    .try_send(Message::PortalShortcutChanged(trigger))
                    .is_err()
            {
                warn!("Portal shortcut channel closed");
            }
            tokio::time::sleep(std::time::Duration::from_millis(4)).await;
        }
    })
}

fn hookkey_to_code_name(key: &platform::HookKey) -> String {
    match key {
        platform::HookKey::Char(ch) => match ch {
            'a'..='z' => format!("Key{}", ch.to_ascii_uppercase()),
            '0'..='9' => format!("Digit{}", ch),
            '.' => "Period".to_string(),
            ',' => "Comma".to_string(),
            ' ' => "Space".to_string(),
            '-' => "Minus".to_string(),
            '=' => "Equal".to_string(),
            ';' => "Semicolon".to_string(),
            '\'' => "Quote".to_string(),
            '/' => "Slash".to_string(),
            '\\' => "Backslash".to_string(),
            '[' => "BracketLeft".to_string(),
            ']' => "BracketRight".to_string(),
            '`' => "Backquote".to_string(),
            _ => format!("Key{:?}", ch),
        },
        platform::HookKey::Up => "ArrowUp".to_string(),
        platform::HookKey::Down => "ArrowDown".to_string(),
        platform::HookKey::Left => "ArrowLeft".to_string(),
        platform::HookKey::Right => "ArrowRight".to_string(),
        platform::HookKey::Enter => "Enter".to_string(),
        platform::HookKey::Escape => "Escape".to_string(),
        platform::HookKey::Backspace => "Backspace".to_string(),
        platform::HookKey::Delete => "Delete".to_string(),
        platform::HookKey::Home => "Home".to_string(),
        platform::HookKey::End => "End".to_string(),
    }
}

fn code_name_to_code(name: &str) -> Option<Code> {
    Some(match name {
        "Period" => Code::Period,
        "Comma" => Code::Comma,
        "Space" => Code::Space,
        "Enter" => Code::Enter,
        "Escape" => Code::Escape,
        "Backspace" => Code::Backspace,
        "Delete" => Code::Delete,
        "Home" => Code::Home,
        "End" => Code::End,
        "ArrowUp" => Code::ArrowUp,
        "ArrowDown" => Code::ArrowDown,
        "ArrowLeft" => Code::ArrowLeft,
        "ArrowRight" => Code::ArrowRight,
        "Minus" => Code::Minus,
        "Equal" => Code::Equal,
        "Backquote" => Code::Backquote,
        "Semicolon" => Code::Semicolon,
        "Quote" => Code::Quote,
        "Slash" => Code::Slash,
        "Backslash" => Code::Backslash,
        "BracketLeft" => Code::BracketLeft,
        "BracketRight" => Code::BracketRight,
        "KeyA" => Code::KeyA,
        "KeyB" => Code::KeyB,
        "KeyC" => Code::KeyC,
        "KeyD" => Code::KeyD,
        "KeyE" => Code::KeyE,
        "KeyF" => Code::KeyF,
        "KeyG" => Code::KeyG,
        "KeyH" => Code::KeyH,
        "KeyI" => Code::KeyI,
        "KeyJ" => Code::KeyJ,
        "KeyK" => Code::KeyK,
        "KeyL" => Code::KeyL,
        "KeyM" => Code::KeyM,
        "KeyN" => Code::KeyN,
        "KeyO" => Code::KeyO,
        "KeyP" => Code::KeyP,
        "KeyQ" => Code::KeyQ,
        "KeyR" => Code::KeyR,
        "KeyS" => Code::KeyS,
        "KeyT" => Code::KeyT,
        "KeyU" => Code::KeyU,
        "KeyV" => Code::KeyV,
        "KeyW" => Code::KeyW,
        "KeyX" => Code::KeyX,
        "KeyY" => Code::KeyY,
        "KeyZ" => Code::KeyZ,
        "Digit0" => Code::Digit0,
        "Digit1" => Code::Digit1,
        "Digit2" => Code::Digit2,
        "Digit3" => Code::Digit3,
        "Digit4" => Code::Digit4,
        "Digit5" => Code::Digit5,
        "Digit6" => Code::Digit6,
        "Digit7" => Code::Digit7,
        "Digit8" => Code::Digit8,
        "Digit9" => Code::Digit9,
        _ => return None,
    })
}

pub fn shortcut_display_name(config: &Config) -> String {
    let mut parts: Vec<String> = Vec::new();
    if config.shortcut_ctrl {
        parts.push("Ctrl".to_string());
    }
    if config.shortcut_alt {
        parts.push("Alt".to_string());
    }
    if config.shortcut_shift {
        parts.push("Shift".to_string());
    }
    if config.shortcut_super {
        parts.push("Super".to_string());
    }
    let key = config.shortcut_code.as_str();
    let key_name = key
        .strip_prefix("Key")
        .or_else(|| key.strip_prefix("Digit"))
        .map(|s| s.to_string())
        .unwrap_or_else(|| match key {
            "Period" => ".".to_string(),
            "Comma" => ",".to_string(),
            "Space" => "Space".to_string(),
            "ArrowUp" => "↑".to_string(),
            "ArrowDown" => "↓".to_string(),
            "ArrowLeft" => "←".to_string(),
            "ArrowRight" => "→".to_string(),
            "Minus" => "-".to_string(),
            "Equal" => "=".to_string(),
            "Semicolon" => ";".to_string(),
            "Quote" => "'".to_string(),
            "Slash" => "/".to_string(),
            "Backslash" => "\\".to_string(),
            "BracketLeft" => "[".to_string(),
            "BracketRight" => "]".to_string(),
            "Backquote" => "`".to_string(),
            _ => key.to_string(),
        });
    parts.push(key_name);
    parts.join("+")
}

impl State {
    fn show_picker(&mut self) -> Command<Message> {
        info!("show_picker: capturing foreground window");
        self.last_foreground = Some(platform::foreground_window());
        info!("show_picker: activating hook");
        platform::set_hook_active(true);
        platform::picker_shown();
        self.picker_focused = false;
        let (cx, cy) = platform::get_cursor_pos();
        info!("show_picker: cursor=({cx},{cy})");
        let (wx, wy) = platform::clamp_window_position(
            cx,
            cy,
            WINDOW_WIDTH as i32,
            WINDOW_HEIGHT as i32,
        );
        info!("show_picker: showing window at ({wx},{wy})");
        let reset = self.reset_for_open();
        let focus_later = Command::perform(
            async {
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            },
            |_| Message::EnsureFocus,
        );
        Command::batch([reset, self.show_at(wx, wy), focus_later])
    }

    fn search_selection_range(&self) -> Option<(usize, usize)> {
        let (a, b) = self.selection?;
        let mut lo = a.min(b).min(self.query.len());
        let mut hi = a.max(b).min(self.query.len());
        while lo > 0 && !self.query.is_char_boundary(lo) {
            lo -= 1;
        }
        while hi < self.query.len() && !self.query.is_char_boundary(hi) {
            hi += 1;
        }
        (lo < hi).then_some((lo, hi))
    }

    fn search_copy_text(&self) -> Option<String> {
        if let Some((lo, hi)) = self.search_selection_range() {
            Some(self.query[lo..hi].to_string())
        } else if self.query.is_empty() {
            None
        } else {
            Some(self.query.clone())
        }
    }

    fn search_cut_text(&mut self) -> Option<String> {
        let (lo, hi) = self.search_selection_range()?;
        let text = self.query[lo..hi].to_string();
        self.query.replace_range(lo..hi, "");
        self.cursor = lo;
        self.selection = None;
        Some(text)
    }

    fn insert_search_paste(&mut self, text: &str) -> bool {
        let cleaned: String = text
            .chars()
            .map(|ch| {
                if ch == '\n' || ch == '\r' || ch == '\t' {
                    ' '
                } else {
                    ch
                }
            })
            .filter(|ch| !ch.is_control())
            .collect();
        if cleaned.is_empty() {
            return false;
        }

        self.search_focused = true;
        if let Some((lo, hi)) = self.search_selection_range() {
            self.query.replace_range(lo..hi, "");
            self.cursor = lo;
            self.selection = None;
        }
        if self.cursor > self.query.len() {
            self.cursor = self.query.len();
        }
        while self.cursor > 0 && !self.query.is_char_boundary(self.cursor) {
            self.cursor -= 1;
        }
        self.query.insert_str(self.cursor, &cleaned);
        self.cursor += cleaned.len();
        true
    }

    pub fn combined_search(&self) -> bool {
        self.tab != Tab::Settings && !self.query.trim().is_empty()
    }

    pub fn search_group_visible(&self, kind: SearchKind) -> bool {
        match kind {
            SearchKind::Emoji => !self.emoji.filtered.is_empty(),
            SearchKind::Emoticon => !self.emoticon.filtered.is_empty(),
            SearchKind::Gif => {
                let pending =
                    self.gif.loading && self.gif.filtered.is_empty() && self.gif.error.is_none();
                !self.gif.filtered.is_empty() || pending || self.gif.error.is_some()
            }
        }
    }

    pub fn search_groups(&self) -> Vec<SearchKind> {
        let preferred = match self.tab {
            Tab::Emoticons => SearchKind::Emoticon,
            Tab::Gifs => SearchKind::Gif,
            _ => SearchKind::Emoji,
        };
        let mut groups = Vec::new();
        if self.search_group_visible(preferred) {
            groups.push(preferred);
        }
        for kind in [SearchKind::Emoji, SearchKind::Emoticon, SearchKind::Gif] {
            if kind != preferred && self.search_group_visible(kind) {
                groups.push(kind);
            }
        }
        groups
    }

    fn refresh_search_pick(&mut self) {
        if let Some((kind, index)) = self.search_pick {
            let still_there = match kind {
                SearchKind::Emoji => self.emoji.filtered.contains(&index),
                SearchKind::Emoticon => self.emoticon.filtered.contains(&index),
                SearchKind::Gif => self.gif.filtered.contains(&index),
            };
            if still_there {
                return;
            }
        }
        self.search_pick = self.search_hits().first().copied();
        if let Some((kind, index)) = self.search_pick {
            let _ = self.select_search_hit(kind, index);
        }
    }

    fn select_search_hit(&mut self, kind: SearchKind, index: usize) -> bool {
        let ok = match kind {
            SearchKind::Emoji => self.emoji.filtered.contains(&index),
            SearchKind::Emoticon => self.emoticon.filtered.contains(&index),
            SearchKind::Gif => self.gif.filtered.contains(&index),
        };
        if !ok {
            return false;
        }
        self.search_pick = Some((kind, index));
        match kind {
            SearchKind::Emoji => self.emoji.select_entry(index),
            SearchKind::Emoticon => self.emoticon.select_entry(index),
            SearchKind::Gif => self.gif.selected = index,
        }
        true
    }

    fn search_hits(&self) -> Vec<(SearchKind, usize)> {
        let mut hits = Vec::new();
        for kind in self.search_groups() {
            let indices = match kind {
                SearchKind::Emoji => self.emoji.filtered.as_slice(),
                SearchKind::Emoticon => self.emoticon.filtered.as_slice(),
                SearchKind::Gif => self.gif.filtered.as_slice(),
            };
            hits.extend(indices.iter().copied().map(|index| (kind, index)));
        }
        hits
    }

    fn show_gif(&mut self, index: usize) -> Command<Message> {
        self.gif.visible.insert(index);
        if !self.gif.frames.contains_key(&index) && !self.gif.loading_frames.contains(&index) {
            if let Some(entry) = self.gif.entries.get(index) {
                if !entry.preview_url.is_empty() {
                    self.gif.loading_frames.insert(index);
                    let url = entry.preview_url.clone();
                    return Command::perform(
                        crate::tabs::gif::download_image(url.clone()),
                        move |bytes| Message::GifThumbnail(index, url, bytes),
                    );
                }
            }
        }
        Command::none()
    }

    fn apply_search_edit(&mut self) -> Command<Message> {
        if self.tab == Tab::Settings {
            return Command::none();
        }

        if self.query.trim().is_empty() {
            self.search_pick = None;
            self.emoji.apply_search("");
            self.emoticon.apply_search("");
            if self.tab == Tab::Gifs {
                return load_default_gifs(self);
            }
            self.gif.apply_search("");
            let sid = match self.tab {
                Tab::Emoticons => self.emoticon.scroll_id.clone(),
                Tab::Gifs => self.gif.scroll_id.clone(),
                _ => self.emoji.scroll_id.clone(),
            };
            return operation::scroll_to(sid, scrollable::AbsoluteOffset { x: 0.0, y: 0.0 });
        }

        self.emoji.apply_search(&self.query);
        self.emoticon.apply_search(&self.query);
        let needs_gif_search = self.gif.apply_search(&self.query);
        self.refresh_search_pick();
        self.jump_index = 0;

        let scroll = operation::scroll_to(
            self.search_scroll_id.clone(),
            scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        );
        if needs_gif_search {
            let q = self.query.clone();
            return Command::batch([
                scroll,
                Command::perform(
                    async {
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        q
                    },
                    Message::GifSearchDebounce,
                ),
            ]);
        }
        scroll
    }

    fn reset_for_open(&mut self) -> Command<Message> {
        self.query.clear();
        self.cursor = 0;
        self.selection = None;
        self.search_focused = true;
        self.copied = None;
        self.search_pick = None;
        self.emoji.saved_search = SearchState::new();
        self.emoticon.saved_search = SearchState::new();
        self.gif.saved_search = SearchState::new();
        self.emoji.reset_search();
        self.emoticon.reset_search();
        if self.tab == Tab::Gifs {
            load_default_gifs(self)
        } else {
            self.gif.apply_search("");
            Command::none()
        }
    }

    fn register_hotkey(&mut self) {
        info!("register_hotkey: called");
        #[cfg(target_os = "linux")]
        if crate::wayland_hotkey::session_is_wayland() && crate::wayland_hotkey::start(&self.config)
        {
            info!("register_hotkey: using Wayland GlobalShortcuts portal");
            return;
        }
        if self.hotkey_manager.is_none() {
            match GlobalHotKeyManager::new() {
                Ok(manager) => self.hotkey_manager = Some(manager),
                Err(e) => {
                    warn!("Failed to create global hotkey manager: {e}");
                    return;
                }
            }
        }
        if let Some(previous) = self.registered_hotkey.take() {
            if let Some(manager) = self.hotkey_manager.as_ref() {
                if let Err(e) = manager.unregister(previous) {
                    warn!("Failed to unregister previous global hotkey: {e}");
                } else {
                    info!("register_hotkey: unregistered previous shortcut");
                }
            }
        }
        let shortcut_ctrl = self.config.shortcut_ctrl;
        let shortcut_alt = self.config.shortcut_alt;
        let shortcut_shift = self.config.shortcut_shift;
        let shortcut_super = self.config.shortcut_super;
        let shortcut_code = self.config.shortcut_code.clone();
        let mut modifiers = Modifiers::empty();
        if shortcut_ctrl {
            modifiers |= Modifiers::CONTROL;
        }
        if shortcut_alt {
            modifiers |= Modifiers::ALT;
        }
        if shortcut_shift {
            modifiers |= Modifiers::SHIFT;
        }
        if shortcut_super {
            modifiers |= Modifiers::SUPER;
        }
        let Some(code) = code_name_to_code(&shortcut_code) else {
            warn!("register_hotkey: unknown code {:?}", shortcut_code);
            return;
        };
        let hotkey = HotKey::new(Some(modifiers), code);
        info!("register_hotkey: registering {:?}", shortcut_code);
        let Some(manager) = self.hotkey_manager.as_ref() else {
            return;
        };
        match manager.register(hotkey) {
            Ok(()) => {
                info!("register_hotkey: success");
                self.registered_hotkey = Some(hotkey);
            }
            Err(e) => warn!("Failed to register global hotkey: {e}"),
        }
    }

    fn move_selection(&mut self, mv: Move) -> bool {
        if self.combined_search() {
            let hits = self.search_hits();
            if hits.is_empty() {
                return false;
            }
            let current = self
                .search_pick
                .and_then(|pick| hits.iter().position(|&hit| hit == pick))
                .unwrap_or(0);
            let next = match mv {
                Move::Left | Move::Up => current.saturating_sub(1),
                Move::Right | Move::Down => (current + 1).min(hits.len() - 1),
            };
            if next == current && self.search_pick == Some(hits[current]) {
                return false;
            }
            let (kind, index) = hits[next];
            return self.select_search_hit(kind, index);
        }
        match self.tab {
            Tab::Emojis => self.emoji.move_selection(mv),
            Tab::Emoticons => self.emoticon.move_selection(mv),
            Tab::Gifs => self.gif.move_selection(mv),
            Tab::Settings => false,
        }
    }

    fn scroll_to_selected(&self) -> Command<Message> {
        if self.combined_search() {
            let Some((kind, _)) = self.search_pick else {
                return Command::none();
            };
            let section = self.search_group_index(kind);
            return crate::ui::scroll_section_into_view(
                self.search_scroll_id.clone(),
                crate::ui::section_id("search", section),
            );
        }
        match self.tab {
            Tab::Emojis => self.emoji.scroll_to_selected(),
            Tab::Emoticons => self.emoticon.scroll_to_selected(),
            Tab::Gifs => self.gif.scroll_to_selected(),
            Tab::Settings => Command::none(),
        }
    }

    pub fn search_group_index(&self, kind: SearchKind) -> usize {
        self.search_groups()
            .iter()
            .position(|&group| group == kind)
            .unwrap_or(0)
    }

    /// Show the picker at screen coordinates `(x, y)` and give it input focus.
    ///
    /// On Linux this drives iced's window commands (so winit renders the window);
    /// on Windows/macOS it calls the raw non-activating show.
    fn show_at(&self, x: i32, y: i32) -> Command<Message> {
        #[cfg(target_os = "linux")]
        {
            use iced::window::Mode;
            match self.window_id {
                Some(id) => {
                    platform::focus_picker();
                    Command::batch([
                        window::move_to(id, Point::new(x as f32, y as f32)),
                        window::set_mode(id, Mode::Windowed),
                        window::gain_focus(id),
                    ])
                }
                None => Command::none(),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let hwnd = self.our_hwnd.unwrap_or(0);
            if hwnd != 0 {
                unsafe { platform::show_no_activate(hwnd, x, y); }
            }
            Command::none()
        }
    }

    /// Hide the picker after an outside click or focus loss.
    ///
    /// Focus is left with whatever the user clicked, so dismissing the picker
    /// does not yank them back to the previous app.
    fn dismiss(&mut self) -> Command<Message> {
        platform::set_hook_active(false);
        platform::picker_hidden();
        self.picker_focused = false;
        self.hide_window_only()
    }

    /// Hide the picker, returning input focus to the previously-active window.
    fn hide(&self) -> Command<Message> {
        platform::picker_hidden();
        #[cfg(target_os = "linux")]
        {
            platform::restore_focus();
        }
        self.hide_window_only()
    }

    fn hide_window_only(&self) -> Command<Message> {
        #[cfg(target_os = "linux")]
        {
            use iced::window::Mode;
            match self.window_id {
                Some(id) => window::set_mode(id, Mode::Hidden),
                None => Command::none(),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let hwnd = self.our_hwnd.unwrap_or(0);
            if hwnd != 0 {
                unsafe { platform::hide_window(hwnd); }
            }
            Command::none()
        }
    }

    fn copy(&mut self) -> Command<Message> {
        if self.combined_search() {
            let Some((kind, index)) = self.search_pick else {
                return Command::none();
            };
            if !self.select_search_hit(kind, index) {
                return Command::none();
            }
        }
        let copy_tab = if self.combined_search() {
            match self.search_pick {
                Some((SearchKind::Emoji, _)) => Tab::Emojis,
                Some((SearchKind::Emoticon, _)) => Tab::Emoticons,
                Some((SearchKind::Gif, _)) => Tab::Gifs,
                None => return Command::none(),
            }
        } else {
            self.tab
        };
        let text = match copy_tab {
            Tab::Emojis => self.emoji.copy_text(),
            Tab::Emoticons => self.emoticon.copy_text(),
            Tab::Gifs => self.gif.copy_text(),
            Tab::Settings => return Command::none(),
        };
        let Some(text) = text else {
            return Command::none();
        };

        match copy_tab {
            Tab::Emojis => {
                self.recents.promote_emoji(&text);
                self.recents.save();
                self.emoji
                    .remember_used(self.recents.emojis.clone(), &self.query);
            }
            Tab::Emoticons => {
                self.recents.promote_emoticon(&text);
                self.recents.save();
                self.emoticon
                    .remember_used(self.recents.emoticons.clone(), &self.query);
            }
            Tab::Gifs => {
                if let Some(entry) = self.gif.entries.get(self.gif.selected).cloned() {
                    self.recents.record_gif(&entry);
                    self.recents.save();
                }
            }
            Tab::Settings => {}
        }

        self.copied = Some(text.clone());

        if copy_tab == Tab::Gifs {
            let hide_cmd = self.hide();
            if let Some(entry) = self.gif.entries.get(self.gif.selected) {
                if !entry.gif_url.is_empty() {
                    let url = entry.gif_url.clone();
                    return Command::batch([
                        hide_cmd,
                        Command::perform(
                            async move { crate::tabs::gif::download_image(url).await },
                            |bytes| {
                                if bytes.is_empty() {
                                    Message::TitleBarClose
                                } else {
                                    Message::GifPaste(bytes)
                                }
                            },
                        ),
                    ]);
                }
            }
            return hide_cmd;
        }

        if self.window_id.is_some() {
            Command::batch([
                self.hide(),
                Command::future(async move { Message::DoType(text) }),
            ])
        } else {
            clipboard::write::<Message>(text)
        }
    }
}

fn prefetch_gif_thumbnails(state: &mut State) -> Command<Message> {
    let count = 30.min(state.gif.entries.len());
    let mut cmds = Vec::with_capacity(count);
    for i in 0..count {
        state.gif.visible.insert(i);
        if state.gif.frames.contains_key(&i) || state.gif.loading_frames.contains(&i) {
            continue;
        }
        if let Some(entry) = state.gif.entries.get(i) {
            if !entry.preview_url.is_empty() {
                state.gif.loading_frames.insert(i);
                let url = entry.preview_url.clone();
                cmds.push(Command::perform(
                    crate::tabs::gif::download_image(url.clone()),
                    move |bytes| Message::GifThumbnail(i, url, bytes),
                ));
            }
        }
    }
    Command::batch(cmds)
}

fn search_gifs_command(query: String) -> Command<Message> {
    Command::perform(
        async move {
            let result = crate::tabs::gif::search_gifs(query.clone()).await;
            (query, result)
        },
        |(query, result)| Message::GifSearchResult(query, result),
    )
}

fn load_default_gifs(state: &mut State) -> Command<Message> {
    let history = state.recents.gif_entries();
    state.gif.set_recent(history);
    state.gif.loading = state.gif.entries.is_empty();
    state.gif.error = None;
    let recent_cmd = prefetch_gif_thumbnails(state);
    let mut cmds = vec![
        recent_cmd,
        Command::perform(
            crate::tabs::gif::fetch_trending_gifs(),
            Message::GifFetched,
        ),
    ];
    if state.gif.categories.is_empty() {
        cmds.push(Command::perform(
            crate::tabs::gif::fetch_gif_categories(),
            Message::GifCategories,
        ));
    }
    Command::batch(cmds)
}

fn jump_to_category(state: &mut State, index: usize) -> Command<Message> {
    state.jump_index = index;
    state.search_focused = false;

    if state.combined_search() {
        return scroll_to_jump(state, index);
    }

    if state.tab == Tab::Gifs {
        let browse_count = gif_browse_jumps(state);
        if index >= browse_count {
            let Some(category) = state.gif.categories.get(index - browse_count).cloned() else {
                return Command::none();
            };
            state.query.clear();
            state.cursor = 0;
            state.selection = None;
            state.gif.active_category = Some(category.clone());
            state.gif.loading = true;
            state.gif.error = None;
            state.gif.entries.clear();
            state.gif.filtered.clear();
            return Command::batch([
                scroll_gif_to_top(state),
                Command::perform(
                    crate::tabs::gif::search_gifs(category.clone()),
                    move |result| Message::GifCategoryFetched(category.clone(), result),
                ),
            ]);
        }

        let needs_browse = state.gif.searching || !state.query.is_empty();
        if needs_browse {
            state.query.clear();
            state.cursor = 0;
            state.selection = None;
            state.gif.apply_search("");
            state.pending_jump = Some(index);
            let thumbs = prefetch_gif_thumbnails(state);
            return Command::batch([
                thumbs,
                Command::perform(async {}, |_| Message::ApplyJump),
            ]);
        }
    } else if !state.query.is_empty() {
        state.query.clear();
        state.cursor = 0;
        state.selection = None;
        match state.tab {
            Tab::Emojis => state.emoji.apply_search(""),
            Tab::Emoticons => state.emoticon.apply_search(""),
            _ => {}
        }
        state.pending_jump = Some(index);
        return Command::perform(async {}, |_| Message::ApplyJump);
    }

    scroll_to_jump(state, index)
}

fn gif_browse_jumps(state: &State) -> usize {
    let mut count = 0;
    if state.gif.has_recent() {
        count += 1;
    }
    count += 1; // Trending is always offered.
    count
}

fn scroll_gif_to_top(state: &State) -> Command<Message> {
    operation::scroll_to(
        state.gif.scroll_id.clone(),
        scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
    )
}

fn scroll_content_to_top(state: &State) -> Command<Message> {
    let scroll_id = if state.combined_search() {
        state.search_scroll_id.clone()
    } else {
        match state.tab {
            Tab::Emojis => state.emoji.scroll_id.clone(),
            Tab::Emoticons => state.emoticon.scroll_id.clone(),
            Tab::Gifs => state.gif.scroll_id.clone(),
            Tab::Settings => return Command::none(),
        }
    };
    operation::scroll_to(scroll_id, scrollable::AbsoluteOffset { x: 0.0, y: 0.0 })
}

fn scroll_to_jump(state: &State, index: usize) -> Command<Message> {
    if state.combined_search() {
        return crate::ui::scroll_section_into_view(
            state.search_scroll_id.clone(),
            crate::ui::section_id("search", index),
        );
    }
    let (scroll_id, section_id) = match state.tab {
        Tab::Emojis => (
            state.emoji.scroll_id.clone(),
            crate::ui::section_id("emoji", index),
        ),
        Tab::Emoticons => (
            state.emoticon.scroll_id.clone(),
            crate::ui::section_id("emoticon", index),
        ),
        Tab::Gifs => (
            state.gif.scroll_id.clone(),
            crate::ui::section_id("gif", index),
        ),
        Tab::Settings => return Command::none(),
    };
    crate::ui::scroll_section_into_view(scroll_id, section_id)
}

