//! Single-instance handoff.
//!
//! The first process owns a local socket. A later launch connects to that
//! socket, asks the running app to show the picker, and exits.

use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use tracing::{info, warn};

use crate::config::Config;

const SHOW_COMMAND: &[u8] = b"show\n";

static SHOW_RX: OnceLock<Mutex<Receiver<()>>> = OnceLock::new();

pub enum Claim {
    Primary,
    SignaledExisting,
}

/// Become the running instance, or ask the existing one to open the picker.
pub fn claim_or_signal() -> std::io::Result<Claim> {
    if signal_existing() {
        return Ok(Claim::SignaledExisting);
    }
    match start_server() {
        Ok(()) => Ok(Claim::Primary),
        Err(e) => {
            // Another launch may have bound the socket between our check and bind.
            if signal_existing() {
                Ok(Claim::SignaledExisting)
            } else {
                Err(e)
            }
        }
    }
}

/// Returns true when a second launch asked the picker to open.
pub fn take_show_request() -> bool {
    SHOW_RX
        .get()
        .and_then(|rx| rx.lock().ok())
        .is_some_and(|rx| rx.try_recv().is_ok())
}

fn signal_existing() -> bool {
    if !endpoint_exists() {
        return false;
    }
    for _ in 0..8 {
        if send_show().is_ok() {
            info!("instance: signaled the running Flemozi to show the picker");
            return true;
        }
        thread::sleep(Duration::from_millis(25));
    }
    false
}

fn start_server() -> std::io::Result<()> {
    let (tx, rx) = mpsc::channel();
    let _ = SHOW_RX.set(Mutex::new(rx));
    bind_and_listen(tx)
}

fn serve_client(mut stream: impl Read, tx: &mpsc::Sender<()>) {
    let mut buf = [0u8; 16];
    match stream.read(&mut buf) {
        Ok(n) if buf[..n].starts_with(b"show") => {
            let _ = tx.send(());
        }
        Ok(_) => {}
        Err(e) => warn!("instance: failed to read show request: {e}"),
    }
}

#[cfg(unix)]
fn endpoint_exists() -> bool {
    socket_path().exists()
}

#[cfg(windows)]
fn endpoint_exists() -> bool {
    port_path().exists()
}

#[cfg(unix)]
fn socket_path() -> std::path::PathBuf {
    #[cfg(target_os = "linux")]
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return std::path::PathBuf::from(dir).join("flemozi.sock");
    }
    let dir = Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join("flemozi.sock")
}

#[cfg(unix)]
fn send_show() -> std::io::Result<()> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket_path())?;
    stream.write_all(SHOW_COMMAND)?;
    stream.flush()
}

#[cfg(unix)]
fn bind_and_listen(tx: mpsc::Sender<()>) -> std::io::Result<()> {
    use std::os::unix::net::UnixListener;

    let path = socket_path();
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(false)?;
    info!("instance: listening on {}", path.display());

    thread::Builder::new()
        .name("flemozi-instance".into())
        .spawn(move || {
            for incoming in listener.incoming() {
                match incoming {
                    Ok(stream) => serve_client(stream, &tx),
                    Err(e) => warn!("instance: accept failed: {e}"),
                }
            }
        })?;
    Ok(())
}

#[cfg(windows)]
fn port_path() -> std::path::PathBuf {
    let dir = Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join("flemozi.port")
}

#[cfg(windows)]
fn send_show() -> std::io::Result<()> {
    let port: u16 = std::fs::read_to_string(port_path())?
        .trim()
        .parse()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port))?;
    stream.write_all(SHOW_COMMAND)?;
    stream.flush()
}

#[cfg(windows)]
fn bind_and_listen(tx: mpsc::Sender<()>) -> std::io::Result<()> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    std::fs::write(port_path(), port.to_string())?;
    info!("instance: listening on 127.0.0.1:{port}");

    thread::Builder::new()
        .name("flemozi-instance".into())
        .spawn(move || {
            for incoming in listener.incoming() {
                match incoming {
                    Ok(stream) => serve_client(stream, &tx),
                    Err(e) => warn!("instance: accept failed: {e}"),
                }
            }
        })?;
    Ok(())
}
