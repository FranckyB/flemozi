use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub launch_at_startup: bool,
    pub shortcut_ctrl: bool,
    pub shortcut_alt: bool,
    pub shortcut_shift: bool,
    #[serde(default = "default_shortcut_super")]
    pub shortcut_super: bool,
    #[serde(default = "default_shortcut_code")]
    pub shortcut_code: String,
}

fn default_shortcut_super() -> bool {
    true
}

fn default_shortcut_code() -> String {
    "Semicolon".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            launch_at_startup: false,
            shortcut_ctrl: false,
            shortcut_alt: false,
            shortcut_shift: false,
            shortcut_super: true,
            shortcut_code: "Semicolon".to_string(),
        }
    }
}

impl Config {
    /// Per-user configuration directory, following each platform's convention:
    /// * Windows — `%APPDATA%\flemozi`
    /// * macOS   — `~/Library/Application Support/flemozi`
    /// * Linux   — `$XDG_CONFIG_HOME/flemozi` (falling back to `~/.config/flemozi`)
    pub(crate) fn config_dir() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(base).join("flemozi")
        }
        #[cfg(target_os = "macos")]
        {
            std::env::var("HOME")
                .map(|h| {
                    PathBuf::from(h)
                        .join("Library")
                        .join("Application Support")
                })
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("flemozi")
        }
        #[cfg(target_os = "linux")]
        {
            Self::xdg_config_home().join("flemozi")
        }
    }

    /// `$XDG_CONFIG_HOME`, or `~/.config` when it is unset/empty.
    #[cfg(target_os = "linux")]
    fn xdg_config_home() -> PathBuf {
        std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
                PathBuf::from(home).join(".config")
            })
    }

    fn path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::path();
        let mut config: Self = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if config.shortcut_code.trim().is_empty() {
            config.shortcut_super = true;
            config.shortcut_ctrl = false;
            config.shortcut_alt = false;
            config.shortcut_shift = false;
            config.shortcut_code = default_shortcut_code();
        }
        config
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, s);
        }
    }

    pub fn apply_launch_at_startup(&self) {
        #[cfg(target_os = "windows")]
        self.apply_launch_at_startup_windows();
        #[cfg(target_os = "linux")]
        self.apply_launch_at_startup_linux();
        #[cfg(target_os = "macos")]
        {
            // Launch-at-login on macOS needs a LaunchAgent / SMAppService, which
            // is not implemented yet. The preference is still persisted so it can
            // take effect once that lands.
            let _ = self.launch_at_startup;
        }
    }

    #[cfg(target_os = "windows")]
    fn apply_launch_at_startup_windows(&self) {
        let startup = std::env::var("APPDATA")
            .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
            .unwrap_or_default();
        let lnk = startup.join("Flemozi.lnk");

        if self.launch_at_startup {
            if let Ok(exe) = std::env::current_exe() {
                let _ = fs::create_dir_all(&startup);
                let script = format!(
                    "$ws=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');\
                     $ws.TargetPath='{}';\
                     $ws.Save()",
                    lnk.to_string_lossy().replace('\'', "''"),
                    exe.to_string_lossy().replace('\'', "''"),
                );
                let _ = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-Command", &script])
                    .output();
            }
        } else {
            let _ = fs::remove_file(&lnk);
        }
    }

    /// XDG autostart: create/remove `$XDG_CONFIG_HOME/autostart/flemozi.desktop`.
    #[cfg(target_os = "linux")]
    fn apply_launch_at_startup_linux(&self) {
        let autostart_dir = Self::xdg_config_home().join("autostart");
        let entry = autostart_dir.join("flemozi.desktop");

        if self.launch_at_startup {
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            if fs::create_dir_all(&autostart_dir).is_err() {
                return;
            }
            // Exec is double-quoted so paths containing spaces stay a single arg,
            // per the Desktop Entry spec.
            let contents = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=Flemozi\n\
                 GenericName=Emoji Picker\n\
                 Comment=Emoji picker for the desktop\n\
                 Exec=\"{}\"\n\
                 Icon=flemozi\n\
                 Terminal=false\n\
                 Categories=Utility;\n\
                 X-GNOME-Autostart-enabled=true\n",
                exe.to_string_lossy(),
            );
            let _ = fs::write(&entry, contents);
        } else {
            let _ = fs::remove_file(&entry);
        }
    }
}
