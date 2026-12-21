//! Linux (X11) platform layer.
//!
//! Mirrors the interface of [`crate::win32`] / [`crate::macos`] so `app.rs` can
//! alias whichever module matches the target OS as `platform`.
//!
//! Design notes (differs from Windows/macOS on purpose):
//!
//! * **Keyboard.** Windows/macOS install a *global* low-level hook and feed
//!   captured keys through an internal channel. On X11 we instead let the picker
//!   window take input focus and translate iced's own `keyboard::Event`s into
//!   [`HookKeyEvent`]s (see [`from_iced_key`], wired up in `app.rs`). This avoids
//!   a fragile global keyboard grab. Consequently [`init_keyboard_hook`] and
//!   [`try_recv_hook_key`] are intentionally no-ops here.
//! * **Show / hide.** The window is shown and hidden through iced's own `window`
//!   commands (`set_mode`, `move_to`, `gain_focus`) in `app.rs`, so winit maps
//!   *and renders* it. Mapping it directly via X11 leaves it unrendered and,
//!   because the window is transparent, invisible.
//! * **Focus / paste.** Because we take focus, we remember the previously-active
//!   window ([`foreground_window`]), restore focus to it via [`restore_focus`],
//!   and synthesise Ctrl+V via the XTEST extension so the paste lands in the
//!   user's original app. GIFs are placed on the clipboard as image data, not
//!   as a `file://` link.
//! * **No system tray** (see Cargo.toml): `tray-icon` pulls GTK on Linux, which
//!   does not integrate with the winit/iced event loop. The app lives in the
//!   background and is summoned with the global hotkey instead.
//!
//! Everything here is best-effort: if the X11 connection or any request fails we
//! log and degrade gracefully rather than panic.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tracing::{info, warn};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, CreateWindowAux,
    EventMask, InputFocus, KeyButMask, PropMode, Property, Window, WindowClass,
    KEY_PRESS_EVENT, KEY_RELEASE_EVENT, SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use iced::keyboard::{Key, Modifiers, key::Named};

// ── Shared key types (identical to win32/macos) ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKey {
    Char(char),
    Backspace,
    Delete,
    Home,
    End,
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookKeyEvent {
    pub key: HookKey,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

// ── Hook-active flag ──
//
// On X11 keyboard input arrives through iced (only while our window is focused),
// so this flag simply gates whether those events are turned into search input,
// preserving the same semantics the rest of `app.rs` expects.

static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
static PICKER_WINDOW: AtomicU32 = AtomicU32::new(0);
static SHOWN_AT_MS: AtomicU64 = AtomicU64::new(0);
static SEEN_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_BUTTONS: AtomicU32 = AtomicU32::new(0);
static DISMISS_REQUESTED: AtomicBool = AtomicBool::new(false);

const DISMISS_GRACE_MS: u64 = 280;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn set_picker_window(win: isize) {
    PICKER_WINDOW.store(win as u32, Ordering::SeqCst);
}

pub fn picker_shown() {
    SHOWN_AT_MS.store(now_ms(), Ordering::SeqCst);
    SEEN_ACTIVE.store(false, Ordering::SeqCst);
    LAST_BUTTONS.store(pointer_buttons(), Ordering::SeqCst);
    DISMISS_REQUESTED.store(false, Ordering::SeqCst);
    let win = PICKER_WINDOW.load(Ordering::SeqCst);
    if win != 0 {
        if let Some(x) = x11() {
            enable_blur(x, win);
            let _ = x.conn.flush();
        }
    }
}

pub fn picker_hidden() {
    SEEN_ACTIVE.store(false, Ordering::SeqCst);
    DISMISS_REQUESTED.store(false, Ordering::SeqCst);
}

pub fn take_dismiss_request() -> bool {
    poll_dismiss();
    DISMISS_REQUESTED.swap(false, Ordering::SeqCst)
}

fn request_dismiss() {
    DISMISS_REQUESTED.store(true, Ordering::SeqCst);
}

fn poll_dismiss() {
    if !HOOK_ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    let ours = PICKER_WINDOW.load(Ordering::SeqCst);
    if ours == 0 {
        return;
    }

    let buttons = pointer_buttons();
    let previous = LAST_BUTTONS.swap(buttons, Ordering::SeqCst);
    let pressed = buttons & !previous;
    let elapsed = now_ms().saturating_sub(SHOWN_AT_MS.load(Ordering::SeqCst));

    if pressed != 0 && elapsed >= DISMISS_GRACE_MS && !cursor_over_window(ours) {
        info!("dismiss: click outside picker");
        request_dismiss();
        return;
    }

    let active = active_window() as u32;
    if window_belongs_to_picker(active, ours) {
        SEEN_ACTIVE.store(true, Ordering::SeqCst);
        return;
    }
    if SEEN_ACTIVE.load(Ordering::SeqCst) && elapsed >= DISMISS_GRACE_MS {
        info!("dismiss: picker lost focus");
        request_dismiss();
    }
}

fn pointer_buttons() -> u32 {
    let Some(x) = x11() else { return 0 };
    x.conn
        .query_pointer(x.root)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|p| u32::from(p.mask))
        .unwrap_or(0)
        & u32::from(
            KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3,
        )
}

fn cursor_over_window(win: u32) -> bool {
    let Some((x, y, w, h)) = window_root_rect(win) else {
        return false;
    };
    let (cx, cy) = get_cursor_pos();
    cx >= x && cy >= y && cx < x + w && cy < y + h
}

fn window_root_rect(win: u32) -> Option<(i32, i32, i32, i32)> {
    let x11 = x11()?;
    let mut current = win;
    let mut x = 0i32;
    let mut y = 0i32;
    let mut width = 0i32;
    let mut height = 0i32;
    for _ in 0..8 {
        let geom = x11.conn.get_geometry(current).ok()?.reply().ok()?;
        if current == win {
            width = i32::from(geom.width);
            height = i32::from(geom.height);
        }
        x += i32::from(geom.x);
        y += i32::from(geom.y);
        let tree = x11.conn.query_tree(current).ok()?.reply().ok()?;
        if tree.parent == x11.root || tree.parent == 0 {
            return Some((x, y, width, height));
        }
        current = tree.parent;
    }
    Some((x, y, width, height))
}

fn window_belongs_to_picker(active: u32, ours: u32) -> bool {
    if active == 0 || ours == 0 {
        return false;
    }
    if active == ours {
        return true;
    }
    is_ancestor(ours, active) || is_ancestor(active, ours)
}

fn is_ancestor(mut win: u32, ancestor: u32) -> bool {
    let Some(x11) = x11() else { return false };
    for _ in 0..8 {
        let Ok(cookie) = x11.conn.query_tree(win) else {
            return false;
        };
        let Ok(tree) = cookie.reply() else {
            return false;
        };
        if tree.parent == ancestor {
            return true;
        }
        if tree.parent == x11.root || tree.parent == 0 {
            return false;
        }
        win = tree.parent;
    }
    false
}

pub fn active_window() -> isize {
    let Some(x) = x11() else { return 0 };
    x.conn
        .get_property(false, x.root, x.atoms.net_active_window, AtomEnum::WINDOW, 0, 1)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32().and_then(|mut v| v.next()))
        .unwrap_or(0) as isize
}

pub fn set_hook_active(active: bool) {
    HOOK_ACTIVE.store(active, Ordering::SeqCst);
}

pub fn is_hook_active() -> bool {
    HOOK_ACTIVE.load(Ordering::SeqCst)
}

/// No-op on X11 — keyboard events come from iced, not a channel.
pub fn try_recv_hook_key() -> Option<HookKeyEvent> {
    None
}

/// No-op on X11 — there is no global hook thread to spawn.
pub fn init_keyboard_hook() {
    info!("init_keyboard_hook: X11 uses iced keyboard events; nothing to do");
}

// ── iced keyboard → HookKeyEvent translation (X11 only) ──

fn key_char(key: &Key) -> Option<char> {
    match key {
        Key::Character(s) => s.chars().next(),
        _ => None,
    }
}

/// Translate an iced `KeyPressed` into a [`HookKeyEvent`].
///
/// `key` is the layout key without modifiers (used for Ctrl-combos like Ctrl+A),
/// while `modified_key` has Shift applied (used for the actual inserted glyph).
pub fn from_iced_key(
    key: &Key,
    modified_key: &Key,
    text: Option<&str>,
    modifiers: Modifiers,
) -> Option<HookKeyEvent> {
    let ctrl = modifiers.control();
    let shift = modifiers.shift();
    let alt = modifiers.alt();
    let super_key = modifiers.logo();

    let hook_key = match key {
        Key::Named(Named::Backspace) => HookKey::Backspace,
        Key::Named(Named::Delete) => HookKey::Delete,
        Key::Named(Named::Home) => HookKey::Home,
        Key::Named(Named::End) => HookKey::End,
        Key::Named(Named::ArrowUp) => HookKey::Up,
        Key::Named(Named::ArrowDown) => HookKey::Down,
        Key::Named(Named::ArrowLeft) => HookKey::Left,
        Key::Named(Named::ArrowRight) => HookKey::Right,
        Key::Named(Named::Enter) => HookKey::Enter,
        Key::Named(Named::Escape) => HookKey::Escape,
        Key::Named(Named::Space) => HookKey::Char(' '),
        Key::Character(_) => {
            let ch = if ctrl {
                // Ctrl held: use the base key so Ctrl+A / Ctrl+C match in app.rs.
                key_char(key)?
            } else {
                // Otherwise prefer the shift-applied glyph, then produced text.
                key_char(modified_key)
                    .or_else(|| text.and_then(|t| t.chars().next()))
                    .or_else(|| key_char(key))?
            };
            HookKey::Char(ch)
        }
        _ => return None,
    };

    Some(HookKeyEvent {
        key: hook_key,
        ctrl,
        shift,
        alt,
        super_key,
    })
}

// ── X11 connection state ──

struct Atoms {
    net_active_window: u32,
    net_wm_state: u32,
    net_wm_state_above: u32,
    net_wm_state_skip_taskbar: u32,
    net_wm_state_skip_pager: u32,
    net_wm_window_type: u32,
    net_wm_window_type_utility: u32,
    kde_blur_behind: u32,
}

struct X11 {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    ctrl_keycode: u8,
    v_keycode: u8,
}

// The previously-focused window, captured on `foreground_window()` and restored
// on `hide_window()` so the synthetic paste lands in the right place.
static LAST_ACTIVE: AtomicU32 = AtomicU32::new(0);

// X11 Keysyms.
const XK_CONTROL_L: u32 = 0xFFE3;
const XK_V: u32 = 0x0076;

fn intern(conn: &RustConnection, name: &[u8]) -> Option<u32> {
    conn.intern_atom(false, name).ok()?.reply().ok().map(|r| r.atom)
}

fn keycode_for(conn: &RustConnection, keysym: u32) -> Option<u8> {
    let setup = conn.setup();
    let min = setup.min_keycode;
    let max = setup.max_keycode;
    let count = max - min + 1;
    let mapping = conn.get_keyboard_mapping(min, count).ok()?.reply().ok()?;
    let per = mapping.keysyms_per_keycode.max(1) as usize;
    mapping
        .keysyms
        .chunks(per)
        .position(|chunk| chunk.contains(&keysym))
        .map(|i| min + i as u8)
}

fn init_x11() -> Option<X11> {
    let (conn, screen_num) = x11rb::connect(None)
        .inspect_err(|e| warn!("linux: failed to connect to X11: {e}"))
        .ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;

    let atoms = Atoms {
        net_active_window: intern(&conn, b"_NET_ACTIVE_WINDOW")?,
        net_wm_state: intern(&conn, b"_NET_WM_STATE")?,
        net_wm_state_above: intern(&conn, b"_NET_WM_STATE_ABOVE")?,
        net_wm_state_skip_taskbar: intern(&conn, b"_NET_WM_STATE_SKIP_TASKBAR")?,
        net_wm_state_skip_pager: intern(&conn, b"_NET_WM_STATE_SKIP_PAGER")?,
        net_wm_window_type: intern(&conn, b"_NET_WM_WINDOW_TYPE")?,
        net_wm_window_type_utility: intern(&conn, b"_NET_WM_WINDOW_TYPE_UTILITY")?,
        kde_blur_behind: intern(&conn, b"_KDE_NET_WM_BLUR_BEHIND_REGION")?,
    };

    let ctrl_keycode = keycode_for(&conn, XK_CONTROL_L).unwrap_or(37); // 37 = common Control_L
    let v_keycode = keycode_for(&conn, XK_V).unwrap_or(55); // 55 = common 'v'

    Some(X11 {
        conn,
        root,
        atoms,
        ctrl_keycode,
        v_keycode,
    })
}

fn x11() -> Option<&'static X11> {
    static STATE: OnceLock<Option<X11>> = OnceLock::new();
    STATE.get_or_init(init_x11).as_ref()
}

// ── Window / screen queries ──

pub fn foreground_window() -> isize {
    let active = active_window() as u32;
    info!("foreground_window: active=0x{active:x}");
    LAST_ACTIVE.store(active, Ordering::SeqCst);
    active as isize
}

pub fn get_cursor_pos() -> (i32, i32) {
    let Some(x) = x11() else { return (0, 0) };
    match x.conn.query_pointer(x.root).ok().and_then(|c| c.reply().ok()) {
        Some(p) => (p.root_x as i32, p.root_y as i32),
        None => (0, 0),
    }
}

pub fn get_screen_size() -> (i32, i32) {
    let Some(x) = x11() else { return (1920, 1080) };
    // Note: this is the whole X screen (all monitors combined). Per-monitor
    // placement via RandR is a future refinement.
    match x.conn.setup().roots.first() {
        Some(s) => (s.width_in_pixels as i32, s.height_in_pixels as i32),
        None => (1920, 1080),
    }
}

/// Identical geometry logic to the Windows path: top-left origin, y grows down.
pub fn clamp_window_position(mut cx: i32, mut cy: i32, win_w: i32, win_h: i32) -> (i32, i32) {
    let (sw, sh) = get_screen_size();
    cx -= win_w / 2;

    if cy + 24 + win_h <= sh {
        cy += 24;
    } else {
        cy = (cy - win_h - 24).max(0);
    }

    cx = cx.clamp(0, (sw - win_w).max(0));
    cy = cy.clamp(0, (sh - win_h).max(0));
    (cx, cy)
}

// ── Window management ──

pub unsafe fn set_window_style(win: isize) {
    let Some(x) = x11() else { return };
    let win = win as Window;
    if win == 0 {
        return;
    }

    // Mark as a utility overlay that skips the taskbar/pager and floats above.
    // Set as properties (window is still unmapped at this point, so the WM will
    // honour them on first map).
    let _ = x.conn.change_property32(
        PropMode::REPLACE,
        win,
        x.atoms.net_wm_window_type,
        AtomEnum::ATOM,
        &[x.atoms.net_wm_window_type_utility],
    );
    let _ = x.conn.change_property32(
        PropMode::REPLACE,
        win,
        x.atoms.net_wm_state,
        AtomEnum::ATOM,
        &[
            x.atoms.net_wm_state_above,
            x.atoms.net_wm_state_skip_taskbar,
            x.atoms.net_wm_state_skip_pager,
        ],
    );
    enable_blur(x, win);
    let _ = x.conn.flush();
    info!("set_window_style: applied EWMH hints to 0x{win:x}");
}

/// Ask KWin to blur whatever shows through the transparent picker, but only
/// when the user has blur enabled. KWin then applies their own blur strength.
///
/// The region is the full window rectangle. A zero-length property is treated
/// as "whole window" by KWin, but some reads treat that empty value as unset.
fn enable_blur(x: &X11, win: Window) {
    if !crate::system_theme::blur_enabled() {
        let _ = x.conn.delete_property(win, x.atoms.kde_blur_behind);
        return;
    }
    let (width, height) = x
        .conn
        .get_geometry(win)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|geom| (u32::from(geom.width), u32::from(geom.height)))
        .unwrap_or((720, 540));
    let _ = x.conn.change_property32(
        PropMode::REPLACE,
        win,
        x.atoms.kde_blur_behind,
        AtomEnum::CARDINAL,
        &[0, 0, width.max(1), height.max(1)],
    );
}

/// Give the picker keyboard focus so typing goes into search immediately.
pub fn focus_picker() {
    let Some(x) = x11() else { return };
    let target = PICKER_WINDOW.load(Ordering::SeqCst);
    if target == 0 {
        return;
    }
    info!("focus_picker: target=0x{target:x}");
    send_active_window(x, target);
    let _ = x
        .conn
        .set_input_focus(InputFocus::PARENT, target, x11rb::CURRENT_TIME);
    let _ = x.conn.flush();
}

/// Return input focus to the window that was active before the picker appeared.
///
/// Showing and hiding the picker window itself is driven through iced's `window`
/// commands (so winit maps *and renders* it — mapping it behind winit's back
/// leaves it unrendered and, since the window is transparent, invisible). This
/// only restores the paste target's focus, which iced has no knowledge of.
pub fn restore_focus() {
    let Some(x) = x11() else { return };
    let target = LAST_ACTIVE.load(Ordering::SeqCst);
    if target != 0 {
        info!("restore_focus: target=0x{target:x}");
        send_active_window(x, target);
        let _ = x
            .conn
            .set_input_focus(InputFocus::PARENT, target, x11rb::CURRENT_TIME);
        let _ = x.conn.flush();
    }
}

fn send_active_window(x: &X11, win: Window) {
    // _NET_ACTIVE_WINDOW client message: data[0]=source (2 = pager/app).
    let event = ClientMessageEvent::new(
        32,
        win,
        x.atoms.net_active_window,
        [2, x11rb::CURRENT_TIME, 0, 0, 0],
    );
    let _ = x.conn.send_event(
        false,
        x.root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    );
}

// ── Clipboard + synthetic paste ──

fn set_clipboard_text(text: &str) -> bool {
    // arboard serves the X11 selection from a background thread that lives as
    // long as the Clipboard instance, so we keep one alive for the whole process
    // instead of dropping it (which would clear the selection immediately).
    use std::sync::Mutex;
    static CLIPBOARD: OnceLock<Option<Mutex<arboard::Clipboard>>> = OnceLock::new();

    let Some(lock) = CLIPBOARD
        .get_or_init(|| arboard::Clipboard::new().ok().map(Mutex::new))
        .as_ref()
    else {
        warn!("set_clipboard_text: no clipboard available");
        return false;
    };

    match lock.lock() {
        Ok(mut cb) => match cb.set_text(text.to_owned()) {
            Ok(()) => true,
            Err(e) => {
                warn!("set_clipboard_text: set_text failed: {e}");
                false
            }
        },
        Err(e) => {
            warn!("set_clipboard_text: clipboard mutex poisoned: {e}");
            false
        }
    }
}

fn synth_paste(x: &X11) {
    let root = x.root;
    let ctrl = x.ctrl_keycode;
    let v = x.v_keycode;
    let seq = [
        (KEY_PRESS_EVENT, ctrl),
        (KEY_PRESS_EVENT, v),
        (KEY_RELEASE_EVENT, v),
        (KEY_RELEASE_EVENT, ctrl),
    ];
    for (ty, code) in seq {
        let _ = x.conn.xtest_fake_input(ty, code, 0, root, 0, 0, 0);
        let _ = x.conn.flush();
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

pub unsafe fn paste_emoji(text: &str) {
    info!("paste_emoji: text_len={}", text.len());
    let Some(x) = x11() else { return };

    if !set_clipboard_text(text) {
        return;
    }
    // Give the target a moment and make sure it has focus before pasting.
    std::thread::sleep(std::time::Duration::from_millis(60));
    let target = LAST_ACTIVE.load(Ordering::SeqCst);
    if target != 0 {
        let _ = x
            .conn
            .set_input_focus(InputFocus::PARENT, target, x11rb::CURRENT_TIME);
        let _ = x.conn.flush();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    synth_paste(x);
    info!("paste_emoji: done");
}

pub unsafe fn paste_gif_file(bytes: &[u8]) {
    info!("paste_gif_file: bytes={}", bytes.len());
    let Some(x) = x11() else { return };

    let dir = std::env::temp_dir().join("flemozi_gif");
    let _ = std::fs::create_dir_all(&dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = dir.join(format!("paste_{stamp}.gif"));
    if let Err(e) = std::fs::write(&path, bytes) {
        warn!("paste_gif_file: failed to write temp file: {e}");
        return;
    }

    let png = gif_first_frame_png(bytes);
    let uri_list = format!("file://{}\r\n", path.to_string_lossy()).into_bytes();
    if !set_gif_clipboard(bytes.to_vec(), png, uri_list) {
        warn!("paste_gif_file: failed to place the GIF on the clipboard");
        return;
    }
    std::thread::sleep(std::time::Duration::from_millis(60));
    let target = LAST_ACTIVE.load(Ordering::SeqCst);
    if target != 0 {
        let _ = x
            .conn
            .set_input_focus(InputFocus::PARENT, target, x11rb::CURRENT_TIME);
        let _ = x.conn.flush();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    synth_paste(x);

    // Keep the file around long enough for apps that paste the file itself.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let _ = std::fs::remove_file(&path);
    });
}

fn gif_first_frame_png(bytes: &[u8]) -> Vec<u8> {
    let Ok(image) = image::load_from_memory(bytes) else {
        return Vec::new();
    };
    let mut png = Vec::new();
    if image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .is_err()
    {
        return Vec::new();
    }
    png
}

#[derive(Clone, Default)]
struct GifClipboardData {
    gif: Vec<u8>,
    png: Vec<u8>,
    uri_list: Vec<u8>,
}

struct GifClipboardAtoms {
    clipboard: u32,
    targets: u32,
    image_gif: u32,
    image_png: u32,
    uri_list: u32,
    incr: u32,
}

struct IncrTransfer {
    requestor: Window,
    property: u32,
    target: u32,
    data: Vec<u8>,
    offset: usize,
    chunk: usize,
}

fn gif_clipboard_payload() -> &'static std::sync::Mutex<GifClipboardData> {
    static PAYLOAD: OnceLock<std::sync::Mutex<GifClipboardData>> = OnceLock::new();
    PAYLOAD.get_or_init(|| std::sync::Mutex::new(GifClipboardData::default()))
}

fn set_gif_clipboard(gif: Vec<u8>, png: Vec<u8>, uri_list: Vec<u8>) -> bool {
    if let Ok(mut payload) = gif_clipboard_payload().lock() {
        *payload = GifClipboardData { gif, png, uri_list };
    } else {
        return false;
    }

    static CLAIM: OnceLock<Option<std::sync::mpsc::Sender<std::sync::mpsc::Sender<bool>>>> =
        OnceLock::new();
    let Some(tx) = CLAIM.get_or_init(start_gif_clipboard).as_ref() else {
        return false;
    };
    let (ack_tx, ack_rx) = std::sync::mpsc::channel();
    if tx.send(ack_tx).is_err() {
        return false;
    }
    ack_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap_or(false)
}

fn start_gif_clipboard() -> Option<std::sync::mpsc::Sender<std::sync::mpsc::Sender<bool>>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || gif_clipboard_thread(rx, ready_tx));
    match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(true) => Some(tx),
        _ => None,
    }
}

fn gif_clipboard_thread(
    rx: std::sync::mpsc::Receiver<std::sync::mpsc::Sender<bool>>,
    ready: std::sync::mpsc::Sender<bool>,
) {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        let _ = ready.send(false);
        return;
    };
    let Some(root) = conn.setup().roots.get(screen_num).map(|screen| screen.root) else {
        let _ = ready.send(false);
        return;
    };
    let Some(atoms) = gif_clipboard_atoms(&conn) else {
        let _ = ready.send(false);
        return;
    };
    let Ok(window) = conn.generate_id() else {
        let _ = ready.send(false);
        return;
    };
    if conn
        .create_window(
            x11rb::COPY_FROM_PARENT as u8,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .is_err()
    {
        let _ = ready.send(false);
        return;
    }
    let _ = conn.flush();
    let _ = ready.send(true);

    let mut transfers: Vec<IncrTransfer> = Vec::new();
    loop {
        while let Ok(ack) = rx.try_recv() {
            let claimed = conn
                .set_selection_owner(window, atoms.clipboard, x11rb::CURRENT_TIME)
                .ok()
                .and_then(|_| conn.flush().ok())
                .and_then(|_| conn.get_selection_owner(atoms.clipboard).ok())
                .and_then(|cookie| cookie.reply().ok())
                .is_some_and(|reply| reply.owner == window);
            let _ = ack.send(claimed);
        }

        match conn.poll_for_event() {
            Ok(Some(Event::SelectionRequest(request))) => {
                serve_gif_selection(&conn, &atoms, window, request, &mut transfers);
            }
            Ok(Some(Event::PropertyNotify(notify)))
                if notify.state == Property::DELETE =>
            {
                advance_incr(&conn, &atoms, notify.window, notify.atom, &mut transfers);
            }
            Ok(Some(_)) | Ok(None) => {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Err(e) => {
                warn!("gif clipboard: X11 event loop stopped: {e}");
                break;
            }
        }
    }
}

fn gif_clipboard_atoms(conn: &RustConnection) -> Option<GifClipboardAtoms> {
    Some(GifClipboardAtoms {
        clipboard: intern(conn, b"CLIPBOARD")?,
        targets: intern(conn, b"TARGETS")?,
        image_gif: intern(conn, b"image/gif")?,
        image_png: intern(conn, b"image/png")?,
        uri_list: intern(conn, b"text/uri-list")?,
        incr: intern(conn, b"INCR")?,
    })
}

fn serve_gif_selection(
    conn: &RustConnection,
    atoms: &GifClipboardAtoms,
    owner: Window,
    request: x11rb::protocol::xproto::SelectionRequestEvent,
    transfers: &mut Vec<IncrTransfer>,
) {
    let property = if request.property == 0 {
        request.target
    } else {
        request.property
    };
    let payload = gif_clipboard_payload()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();

    let mut written = false;
    if request.target == atoms.targets {
        let mut targets = vec![atoms.targets, atoms.image_gif, atoms.uri_list];
        if !payload.png.is_empty() {
            targets.push(atoms.image_png);
        }
        written = conn
            .change_property32(
                PropMode::REPLACE,
                request.requestor,
                property,
                AtomEnum::ATOM,
                &targets,
            )
            .is_ok();
    } else if let Some((bytes, kind)) = gif_target_bytes(atoms, &payload, request.target) {
        written = write_selection_bytes(
            conn,
            atoms,
            request.requestor,
            property,
            kind,
            bytes,
            transfers,
        );
    }

    let notify = x11rb::protocol::xproto::SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: request.requestor,
        selection: request.selection,
        target: request.target,
        property: if written { property } else { 0 },
    };
    let _ = conn.send_event(false, request.requestor, EventMask::NO_EVENT, notify);
    let _ = conn.flush();
    let _ = owner;
}

fn gif_target_bytes<'a>(
    atoms: &GifClipboardAtoms,
    payload: &'a GifClipboardData,
    target: u32,
) -> Option<(&'a [u8], u32)> {
    if target == atoms.image_gif && !payload.gif.is_empty() {
        Some((&payload.gif, atoms.image_gif))
    } else if target == atoms.image_png && !payload.png.is_empty() {
        Some((&payload.png, atoms.image_png))
    } else if target == atoms.uri_list && !payload.uri_list.is_empty() {
        Some((&payload.uri_list, atoms.uri_list))
    } else {
        None
    }
}

fn write_selection_bytes(
    conn: &RustConnection,
    atoms: &GifClipboardAtoms,
    requestor: Window,
    property: u32,
    kind: u32,
    bytes: &[u8],
    transfers: &mut Vec<IncrTransfer>,
) -> bool {
    let chunk = conn.maximum_request_bytes().saturating_sub(64).max(1024);
    if bytes.len() <= chunk {
        return conn
            .change_property8(PropMode::REPLACE, requestor, property, kind, bytes)
            .is_ok();
    }

    if conn
        .change_property32(PropMode::REPLACE, requestor, property, atoms.incr, &[bytes.len() as u32])
        .is_err()
    {
        return false;
    }
    let _ = conn.change_window_attributes(
        requestor,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    );
    transfers.push(IncrTransfer {
        requestor,
        property,
        target: kind,
        data: bytes.to_vec(),
        offset: 0,
        chunk,
    });
    true
}

fn advance_incr(
    conn: &RustConnection,
    atoms: &GifClipboardAtoms,
    requestor: Window,
    property: u32,
    transfers: &mut Vec<IncrTransfer>,
) {
    let Some(index) = transfers
        .iter()
        .position(|transfer| transfer.requestor == requestor && transfer.property == property)
    else {
        return;
    };
    let transfer = &mut transfers[index];
    let end = (transfer.offset + transfer.chunk).min(transfer.data.len());
    let chunk = &transfer.data[transfer.offset..end];
    let _ = conn.change_property8(
        PropMode::REPLACE,
        requestor,
        property,
        transfer.target,
        chunk,
    );
    transfer.offset = end;
    if chunk.is_empty() {
        transfers.remove(index);
    }
    let _ = atoms;
    let _ = conn.flush();
}
