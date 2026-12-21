//! Wayland global shortcut via the official XDG GlobalShortcuts portal.
//!
//! X11 key grabs can observe a shortcut on a Wayland session, but they do not
//! consume it, so the focused app still receives the key. The portal registers
//! the shortcut with the compositor, which keeps the key from leaking.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use tracing::{info, warn};
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

use crate::config::Config;

const APP_ID: &str = "dev.krtirtho.flemozi";
const SHORTCUT_ID: &str = "toggle";
const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

static STARTED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ACTIVATED: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<String>> = Mutex::new(None);
static CONN: Mutex<Option<Connection>> = Mutex::new(None);
static TRIGGER: Mutex<Option<String>> = Mutex::new(None);
static TRIGGER_RX: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();
static TRIGGER_TX: OnceLock<Sender<String>> = OnceLock::new();
static TOKEN: AtomicU32 = AtomicU32::new(1);

static WAYLAND_SESSION: AtomicBool = AtomicBool::new(false);

/// Remember whether this process started in a Wayland session.
///
/// Call this before `WAYLAND_DISPLAY` is unset for the X11 backend.
pub fn remember_session() {
    WAYLAND_SESSION.store(detect_wayland_session(), Ordering::SeqCst);
}

/// True when this process is running under a Wayland session.
pub fn session_is_wayland() -> bool {
    WAYLAND_SESSION.load(Ordering::SeqCst) || detect_wayland_session()
}

fn detect_wayland_session() -> bool {
    std::env::var("XDG_SESSION_TYPE").ok().as_deref() == Some("wayland")
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

pub fn take_activated() -> bool {
    ACTIVATED.swap(false, Ordering::SeqCst)
}

pub fn take_trigger_update() -> Option<String> {
    TRIGGER_RX
        .get()
        .and_then(|rx| rx.lock().ok())
        .and_then(|rx| rx.try_recv().ok())
}

/// Start the portal session and bind the configured shortcut.
///
/// Returns true when the portal path is in use. Binding may still be waiting
/// on the desktop's shortcut dialog.
pub fn start(config: &Config) -> bool {
    if STARTED.swap(true, Ordering::SeqCst) {
        return ACTIVE.load(Ordering::SeqCst);
    }
    if !session_is_wayland() {
        STARTED.store(false, Ordering::SeqCst);
        return false;
    }

    if let Err(e) = ensure_desktop_file() {
        warn!("wayland shortcut: could not install desktop file: {e}");
    }

    let preferred = preferred_trigger(config);
    let (trigger_tx, trigger_rx) = mpsc::channel();
    let _ = TRIGGER_RX.set(Mutex::new(trigger_rx));
    let _ = TRIGGER_TX.set(trigger_tx.clone());

    match begin_session() {
        Ok((conn, session)) => {
            if let Ok(mut slot) = SESSION.lock() {
                *slot = Some(session.clone());
            }
            if let Ok(mut slot) = CONN.lock() {
                *slot = Some(conn.clone());
            }
            ACTIVE.store(true, Ordering::SeqCst);
            thread::Builder::new()
                .name("flemozi-wayland-hotkey".into())
                .spawn(move || {
                    if let Err(e) = bind_and_listen(conn, session, preferred, trigger_tx) {
                        warn!("wayland shortcut: {e}");
                        ACTIVE.store(false, Ordering::SeqCst);
                    }
                })
                .ok();
            info!("wayland shortcut: using GlobalShortcuts portal");
            true
        }
        Err(e) => {
            warn!("wayland shortcut: portal unavailable: {e}");
            STARTED.store(false, Ordering::SeqCst);
            false
        }
    }
}

/// Apply a newly recorded shortcut as the global Wayland binding.
pub fn rebind(config: &Config) {
    if !ACTIVE.load(Ordering::SeqCst) {
        let _ = start(config);
        return;
    }
    let preferred = preferred_trigger(config);
    let config = config.clone();
    thread::spawn(move || {
        if let Err(e) = rebind_now(&preferred, &config) {
            warn!("wayland shortcut: could not update global shortcut: {e}");
        }
    });
}

fn begin_session() -> Result<(Connection, String), String> {
    let conn = Connection::session().map_err(|e| e.to_string())?;
    register_app_id(&conn)?;
    let session = create_session(&conn)?;
    Ok((conn, session))
}

fn register_app_id(conn: &Connection) -> Result<(), String> {
    let proxy = Proxy::new(
        conn,
        PORTAL_DEST,
        PORTAL_PATH,
        "org.freedesktop.host.portal.Registry",
    )
    .map_err(|e| e.to_string())?;
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    match proxy.call::<_, _, ()>("Register", &(APP_ID, options)) {
        Ok(()) => {
            info!("wayland shortcut: registered app id {APP_ID}");
            Ok(())
        }
        Err(e) => {
            // Older portals have no Registry interface. CreateSession may still work.
            warn!("wayland shortcut: Registry.Register failed: {e}");
            Ok(())
        }
    }
}

fn next_token(prefix: &str) -> String {
    format!("{prefix}_{}", TOKEN.fetch_add(1, Ordering::SeqCst))
}

fn create_session(conn: &Connection) -> Result<String, String> {
    let token = next_token("flemozi_create");
    let session_token = next_token("flemozi_session");
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("session_handle_token", Value::from(session_token.as_str()));

    let results = portal_request(conn, &token, || {
        let proxy = Proxy::new(
            conn,
            PORTAL_DEST,
            PORTAL_PATH,
            "org.freedesktop.portal.GlobalShortcuts",
        )
        .map_err(|e| e.to_string())?;
        proxy
            .call::<_, _, OwnedObjectPath>("CreateSession", &options)
            .map_err(|e| e.to_string())?;
        Ok(())
    })?;

    owned_string(&results, "session_handle").ok_or_else(|| "portal session handle missing".into())
}

fn bind_and_listen(
    conn: Connection,
    session: String,
    preferred: String,
    trigger_tx: Sender<String>,
) -> Result<(), String> {
    let token = next_token("flemozi_bind");
    let mut shortcut: HashMap<&str, Value<'_>> = HashMap::new();
    shortcut.insert("description", Value::from("Open Flemozi"));
    shortcut.insert("preferred_trigger", Value::from(preferred.as_str()));
    let shortcuts = vec![(SHORTCUT_ID, shortcut)];
    let options: HashMap<&str, Value<'_>> = {
        let mut options = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options
    };

    info!("wayland shortcut: binding preferred trigger {preferred}");
    let results = portal_request(&conn, &token, || {
        let proxy = Proxy::new(
            &conn,
            PORTAL_DEST,
            PORTAL_PATH,
            "org.freedesktop.portal.GlobalShortcuts",
        )
        .map_err(|e| e.to_string())?;
        let session_path = ObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;
        proxy
            .call::<_, _, OwnedObjectPath>(
                "BindShortcuts",
                &(session_path, shortcuts, "", options),
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    })?;

    if let Some(trigger) = bound_trigger(&results) {
        publish_trigger(&trigger_tx, trigger);
    } else {
        warn!("wayland shortcut: portal bound the shortcut without an active trigger");
    }

    listen_for_shortcuts(conn, session, trigger_tx)
}

fn listen_for_shortcuts(
    conn: Connection,
    _session: String,
    trigger_tx: Sender<String>,
) -> Result<(), String> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(PORTAL_DEST)
        .map_err(|e| e.to_string())?
        .interface("org.freedesktop.portal.GlobalShortcuts")
        .map_err(|e| e.to_string())?
        .build();
    let iter = MessageIterator::for_match_rule(rule, &conn, Some(16)).map_err(|e| e.to_string())?;

    for message in iter {
        let message = message.map_err(|e| e.to_string())?;
        let header = message.header();
        let Some(member) = header.member() else {
            continue;
        };
        match member.as_str() {
            "Activated" => {
                let body = message.body();
                let Ok((session_handle, shortcut_id, _timestamp, _options)) =
                    body.deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
                else {
                    continue;
                };
                if current_session().as_deref() == Some(session_handle.as_str())
                    && shortcut_id == SHORTCUT_ID
                {
                    info!("wayland shortcut: activated");
                    ACTIVATED.store(true, Ordering::SeqCst);
                }
            }
            "ShortcutsChanged" => {
                let body = message.body();
                let Ok((session_handle, shortcuts)) = body.deserialize::<(
                    OwnedObjectPath,
                    Vec<(String, HashMap<String, OwnedValue>)>,
                )>() else {
                    continue;
                };
                if current_session().as_deref() != Some(session_handle.as_str()) {
                    continue;
                }
                if let Some(trigger) = trigger_from_shortcuts(&shortcuts) {
                    publish_trigger(&trigger_tx, trigger);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn current_session() -> Option<String> {
    SESSION.lock().ok().and_then(|guard| guard.clone())
}

fn current_conn() -> Option<Connection> {
    CONN.lock().ok().and_then(|guard| guard.clone())
}

fn rebind_now(preferred: &str, config: &Config) -> Result<(), String> {
    info!("wayland shortcut: replacing global shortcut with {preferred}");
    // Keep the existing portal session. Closing it and binding again makes KDE
    // restore the previously approved key, so the old shortcut stays active.
    if replace_kde_shortcut(config)? {
        return Ok(());
    }

    let conn = current_conn().ok_or_else(|| "portal connection missing".to_string())?;
    if let Some(session) = current_session() {
        close_session(&conn, &session)?;
    }

    let session = create_session(&conn)?;
    if let Ok(mut slot) = SESSION.lock() {
        *slot = Some(session.clone());
    }

    let token = next_token("flemozi_bind");
    let mut shortcut: HashMap<&str, Value<'_>> = HashMap::new();
    shortcut.insert("description", Value::from("Open Flemozi"));
    shortcut.insert("preferred_trigger", Value::from(preferred));
    let shortcuts = vec![(SHORTCUT_ID, shortcut)];
    let options: HashMap<&str, Value<'_>> = {
        let mut options = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options
    };

    info!("wayland shortcut: rebinding preferred trigger {preferred}");
    let results = portal_request(&conn, &token, || {
        let proxy = Proxy::new(
            &conn,
            PORTAL_DEST,
            PORTAL_PATH,
            "org.freedesktop.portal.GlobalShortcuts",
        )
        .map_err(|e| e.to_string())?;
        let session_path = ObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;
        proxy
            .call::<_, _, OwnedObjectPath>("BindShortcuts", &(session_path, shortcuts, "", options))
            .map_err(|e| e.to_string())?;
        Ok(())
    })?;

    if let Some(trigger) = bound_trigger(&results) {
        if let Some(tx) = TRIGGER_TX.get() {
            publish_trigger(tx, trigger);
        }
    } else if let Some(tx) = TRIGGER_TX.get() {
        publish_trigger(tx, display_trigger(config));
    }
    Ok(())
}

fn close_session(conn: &Connection, session: &str) -> Result<(), String> {
    let proxy = Proxy::new(
        conn,
        PORTAL_DEST,
        session,
        "org.freedesktop.portal.Session",
    )
    .map_err(|e| e.to_string())?;
    proxy
        .call::<_, _, ()>("Close", &())
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Replace the compositor shortcut with the recorded combo.
///
/// Returns false when KDE's shortcut service is unavailable, so the caller can
/// fall back to a new portal bind.
fn replace_kde_shortcut(config: &Config) -> Result<bool, String> {
    let conn = current_conn().ok_or_else(|| "portal connection missing".to_string())?;
    let proxy = match Proxy::new(
        &conn,
        "org.kde.kglobalaccel",
        "/kglobalaccel",
        "org.kde.KGlobalAccel",
    ) {
        Ok(proxy) => proxy,
        Err(e) => {
            warn!("wayland shortcut: KGlobalAccel unavailable: {e}");
            return Ok(false);
        }
    };

    let action = vec![
        APP_ID.to_string(),
        SHORTCUT_ID.to_string(),
        "Flemozi".to_string(),
        "Open Flemozi".to_string(),
    ];
    let _ = proxy.call::<_, _, ()>("doRegister", &action);
    let key = qt_shortcut(config);
    // SetPresent | NoAutoloading replaces the active key instead of keeping the old one.
    const SET_PRESENT: u32 = 2;
    const NO_AUTOLOADING: u32 = 4;
    const IS_DEFAULT: u32 = 8;
    let assigned = proxy
        .call::<_, _, Vec<i32>>(
            "setShortcut",
            &(action.clone(), vec![key], SET_PRESENT | NO_AUTOLOADING),
        )
        .map_err(|e| format!("KDE could not assign shortcut: {e}"))?;
    // Keep the default in sync so a later bind cannot restore the previous key.
    let _ = proxy.call::<_, _, Vec<i32>>(
        "setShortcut",
        &(action.clone(), vec![key], IS_DEFAULT | NO_AUTOLOADING),
    );

    let current = proxy
        .call::<_, _, Vec<i32>>("shortcut", &action)
        .unwrap_or(assigned);
    let default = proxy
        .call::<_, _, Vec<i32>>("defaultShortcut", &action)
        .unwrap_or_default();
    info!("wayland shortcut: KDE shortcut is now {current:?}, default {default:?}");
    if current.as_slice() != [key] {
        return Err(format!(
            "KDE kept {current:?} instead of replacing it with {key}"
        ));
    }
    if default.as_slice() != [key] {
        return Err(format!(
            "KDE kept default {default:?} instead of replacing it with {key}"
        ));
    }
    if let Some(tx) = TRIGGER_TX.get() {
        publish_trigger(tx, display_trigger(config));
    }
    Ok(true)
}

fn portal_request(
    conn: &Connection,
    token: &str,
    call: impl FnOnce() -> Result<(), String>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let sender = conn
        .unique_name()
        .ok_or_else(|| "no D-Bus unique name".to_string())?
        .trim_start_matches(':')
        .replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(PORTAL_DEST)
        .map_err(|e| e.to_string())?
        .interface("org.freedesktop.portal.Request")
        .map_err(|e| e.to_string())?
        .member("Response")
        .map_err(|e| e.to_string())?
        .path(path.as_str())
        .map_err(|e| e.to_string())?
        .build();
    let mut iter =
        MessageIterator::for_match_rule(rule, conn, Some(4)).map_err(|e| e.to_string())?;
    call()?;

    let Some(message) = iter.next() else {
        return Err("portal request closed".into());
    };
    let message = message.map_err(|e| e.to_string())?;
    let body = message.body();
    let (response, results) = body
        .deserialize::<(u32, HashMap<String, OwnedValue>)>()
        .map_err(|e| e.to_string())?;
    match response {
        0 => Ok(results),
        1 => Err("portal request cancelled".into()),
        other => Err(format!("portal request failed with code {other}")),
    }
}

fn bound_trigger(results: &HashMap<String, OwnedValue>) -> Option<String> {
    let shortcuts = results.get("shortcuts")?;
    let parsed =
        Vec::<(String, HashMap<String, OwnedValue>)>::try_from(shortcuts.try_clone().ok()?).ok()?;
    trigger_from_shortcuts(&parsed)
}

fn trigger_from_shortcuts(shortcuts: &[(String, HashMap<String, OwnedValue>)]) -> Option<String> {
    shortcuts.iter().find_map(|(id, props)| {
        if id != SHORTCUT_ID {
            return None;
        }
        props
            .get("trigger_description")
            .and_then(owned_value_string)
            .filter(|text| !text.is_empty())
    })
}

fn owned_string(results: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    results.get(key).and_then(owned_value_string)
}

fn owned_value_string(value: &OwnedValue) -> Option<String> {
    String::try_from(value.try_clone().ok()?)
        .ok()
        .or_else(|| {
            OwnedObjectPath::try_from(value.try_clone().ok()?)
                .ok()
                .map(|path| path.to_string())
        })
}

fn publish_trigger(tx: &Sender<String>, trigger: String) {
    info!("wayland shortcut: trigger is {trigger}");
    if let Ok(mut slot) = TRIGGER.lock() {
        *slot = Some(trigger.clone());
    }
    let _ = tx.send(trigger);
}

fn display_trigger(config: &Config) -> String {
    let mut parts = Vec::new();
    if config.shortcut_ctrl {
        parts.push("Ctrl");
    }
    if config.shortcut_alt {
        parts.push("Alt");
    }
    if config.shortcut_shift {
        parts.push("Shift");
    }
    if config.shortcut_super {
        parts.push("Meta");
    }
    parts.push(match config.shortcut_code.as_str() {
        "Semicolon" => ";",
        "Period" => ".",
        "Comma" => ",",
        "Space" => "Space",
        other => other.strip_prefix("Key").or_else(|| other.strip_prefix("Digit")).unwrap_or(other),
    });
    parts.join("+")
}

fn qt_shortcut(config: &Config) -> i32 {
    let mut key = qt_key(&config.shortcut_code);
    if config.shortcut_ctrl {
        key |= 0x0400_0000;
    }
    if config.shortcut_alt {
        key |= 0x0800_0000;
    }
    if config.shortcut_shift {
        key |= 0x0200_0000;
    }
    if config.shortcut_super {
        key |= 0x1000_0000;
    }
    key
}

fn qt_key(code: &str) -> i32 {
    match code {
        "Period" => 0x2e,
        "Comma" => 0x2c,
        "Space" => 0x20,
        "Enter" => 0x0100_0004,
        "Escape" => 0x0100_0000,
        "Backspace" => 0x0100_0003,
        "Delete" => 0x0100_0007,
        "Home" => 0x0100_0010,
        "End" => 0x0100_0011,
        "ArrowUp" => 0x0100_0013,
        "ArrowDown" => 0x0100_0015,
        "ArrowLeft" => 0x0100_0012,
        "ArrowRight" => 0x0100_0014,
        "Minus" => 0x2d,
        "Equal" => 0x3d,
        "Backquote" => 0x60,
        "Semicolon" => 0x3b,
        "Quote" => 0x27,
        "Slash" => 0x2f,
        "Backslash" => 0x5c,
        "BracketLeft" => 0x5b,
        "BracketRight" => 0x5d,
        "Digit0" => 0x30,
        "Digit1" => 0x31,
        "Digit2" => 0x32,
        "Digit3" => 0x33,
        "Digit4" => 0x34,
        "Digit5" => 0x35,
        "Digit6" => 0x36,
        "Digit7" => 0x37,
        "Digit8" => 0x38,
        "Digit9" => 0x39,
        other if other.starts_with("Key") && other.len() == 4 => {
            other.as_bytes()[3].to_ascii_uppercase() as i32
        }
        _ => 0x3b,
    }
}

fn preferred_trigger(config: &Config) -> String {
    let mut parts = Vec::new();
    if config.shortcut_ctrl {
        parts.push("CTRL");
    }
    if config.shortcut_alt {
        parts.push("ALT");
    }
    if config.shortcut_shift {
        parts.push("SHIFT");
    }
    if config.shortcut_super {
        parts.push("LOGO");
    }
    parts.push(xdg_key(&config.shortcut_code));
    parts.join("+")
}

fn xdg_key(code: &str) -> &'static str {
    match code {
        "Period" => "period",
        "Comma" => "comma",
        "Space" => "space",
        "Enter" => "Return",
        "Escape" => "Escape",
        "Backspace" => "BackSpace",
        "Delete" => "Delete",
        "Home" => "Home",
        "End" => "End",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "Minus" => "minus",
        "Equal" => "equal",
        "Backquote" => "grave",
        "Semicolon" => "semicolon",
        "Quote" => "apostrophe",
        "Slash" => "slash",
        "Backslash" => "backslash",
        "BracketLeft" => "bracketleft",
        "BracketRight" => "bracketright",
        "KeyA" => "a",
        "KeyB" => "b",
        "KeyC" => "c",
        "KeyD" => "d",
        "KeyE" => "e",
        "KeyF" => "f",
        "KeyG" => "g",
        "KeyH" => "h",
        "KeyI" => "i",
        "KeyJ" => "j",
        "KeyK" => "k",
        "KeyL" => "l",
        "KeyM" => "m",
        "KeyN" => "n",
        "KeyO" => "o",
        "KeyP" => "p",
        "KeyQ" => "q",
        "KeyR" => "r",
        "KeyS" => "s",
        "KeyT" => "t",
        "KeyU" => "u",
        "KeyV" => "v",
        "KeyW" => "w",
        "KeyX" => "x",
        "KeyY" => "y",
        "KeyZ" => "z",
        "Digit0" => "0",
        "Digit1" => "1",
        "Digit2" => "2",
        "Digit3" => "3",
        "Digit4" => "4",
        "Digit5" => "5",
        "Digit6" => "6",
        "Digit7" => "7",
        "Digit8" => "8",
        "Digit9" => "9",
        _ => "semicolon",
    }
}

fn ensure_desktop_file() -> std::io::Result<()> {
    if desktop_file_installed() {
        return Ok(());
    }
    let dir = data_home().join("applications");
    fs::create_dir_all(&dir)?;
    let exec = std::env::var("APPIMAGE")
        .ok()
        .filter(|path| path.to_ascii_lowercase().contains("flemozi"))
        .or_else(|| {
            std::env::current_exe().ok().and_then(|path| {
                let name = path.file_name()?.to_string_lossy();
                name.to_ascii_lowercase()
                    .contains("flemozi")
                    .then(|| path.to_string_lossy().into_owned())
            })
        })
        .unwrap_or_else(|| "flemozi".to_string());
    let contents = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Flemozi\n\
         Comment=Emoji picker for the desktop\n\
         Exec=\"{exec}\"\n\
         Icon=flemozi\n\
         Terminal=false\n\
         Categories=Utility;\n\
         NoDisplay=true\n"
    );
    fs::write(dir.join(format!("{APP_ID}.desktop")), contents)
}

fn desktop_file_installed() -> bool {
    let name = format!("{APP_ID}.desktop");
    desktop_search_dirs()
        .into_iter()
        .any(|dir| dir.join(&name).is_file())
}

fn desktop_search_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![data_home().join("applications")];
    if let Ok(extra) = std::env::var("XDG_DATA_DIRS") {
        for dir in extra.split(':').filter(|dir| !dir.is_empty()) {
            dirs.push(PathBuf::from(dir).join("applications"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/local/share/applications"));
        dirs.push(PathBuf::from("/usr/share/applications"));
    }
    dirs
}

fn data_home() -> PathBuf {
    std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".local/share")
        })
}
