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
//!   user's original app.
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

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, InputFocus, KeyButMask,
    KEY_PRESS_EVENT, KEY_RELEASE_EVENT, PropMode, Window,
};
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
    // NOTE: real "paste a GIF file" on X11 requires owning the selection and
    // offering the `text/uri-list` target, which arboard cannot do. As a
    // best-effort first cut we drop the GIF in a temp file and paste its
    // file:// URI as text; apps that accept a pasted path/URL will pick it up.
    // Rich in-place GIF paste is a documented follow-up.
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

    let uri = format!("file://{}", path.to_string_lossy());
    if !set_clipboard_text(&uri) {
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

    // Clean up the temp file after a delay so the paste target can read it.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(15));
        let _ = std::fs::remove_file(&path);
    });
}
