use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, UNIX_EPOCH};

#[cfg(target_os = "linux")]
fn config_dir() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".config"))
}

#[cfg(target_os = "linux")]
fn detect_portal_dark() -> Option<bool> {
    let out = Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply=literal",
            "--dest=org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings.Read",
            "string:org.freedesktop.appearance",
            "string:color-scheme",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // FreeDesktop portal color-scheme: 1 = prefer-dark, 2 = prefer-light, 0 = no preference.
    if text.contains("uint32 1") {
        Some(true)
    } else if text.contains("uint32 2") {
        Some(false)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn detect_gsettings_dark() -> Option<bool> {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).to_lowercase();
    if s.contains("prefer-dark") {
        Some(true)
    } else if s.contains("prefer-light") {
        Some(false)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn detect_config_files_dark() -> Option<bool> {
    let cfg = config_dir()?;
    for rel in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
        if let Ok(raw) = fs::read_to_string(cfg.join(rel)) {
            let mut theme_dark_hint: Option<bool> = None;
            for line in raw.lines() {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                let k = k.trim();
                let v = v.trim().to_lowercase();
                if k == "gtk-application-prefer-dark-theme" {
                    if v == "1" || v == "true" {
                        return Some(true);
                    }
                    if v == "0" || v == "false" {
                        return Some(false);
                    }
                } else if k == "gtk-theme-name" {
                    theme_dark_hint = Some(v.contains("dark"));
                }
            }
            if let Some(d) = theme_dark_hint {
                return Some(d);
            }
        }
    }
    if let Ok(raw) = fs::read_to_string(cfg.join("kdeglobals")) {
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "ColorScheme" {
                    return Some(v.to_lowercase().contains("dark"));
                }
            }
        }
    }
    None
}

pub fn detect_system_dark() -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Some(d) = detect_portal_dark() {
            return d;
        }
        if let Some(d) = detect_gsettings_dark() {
            return d;
        }
        if let Some(d) = detect_config_files_dark() {
            return d;
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .ok()
            .map(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout)
                        .to_lowercase()
                        .contains("dark")
            })
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
            .ok()
            .map(|o| {
                o.status.success() && String::from_utf8_lossy(&o.stdout).contains("0x0")
            })
            .unwrap_or(false)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
fn theme_config_stamp() -> u128 {
    let Some(cfg) = config_dir() else {
        return 0;
    };
    let mut acc = 0u128;
    for rel in [
        "dconf/user",
        "gtk-4.0/settings.ini",
        "gtk-3.0/settings.ini",
        "kdeglobals",
    ] {
        if let Ok(md) = fs::metadata(cfg.join(rel)) {
            if let Ok(t) = md.modified() {
                if let Ok(d) = t.duration_since(UNIX_EPOCH) {
                    acc = acc.wrapping_mul(131).wrapping_add(d.as_nanos());
                }
            }
        }
    }
    acc
}

#[cfg(target_os = "linux")]
pub fn detect_on_battery() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if let Ok(ty) = fs::read_to_string(p.join("type")) {
            if ty.trim() == "Battery" {
                if let Ok(st) = fs::read_to_string(p.join("status")) {
                    if st.trim() == "Discharging" {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg(not(target_os = "linux"))]
pub fn detect_on_battery() -> bool {
    false
}

/// Zero-fork watcher for system color-scheme and AC/battery power state.
pub struct SystemThemeWatcher {
    last_check: Instant,
    last_power_check: Instant,
    on_battery: bool,
    #[cfg(target_os = "linux")]
    last_stamp: u128,
}

impl SystemThemeWatcher {
    pub fn new() -> (Self, bool) {
        let dark = detect_system_dark();
        let now = Instant::now();
        let watcher = Self {
            last_check: now,
            last_power_check: now,
            on_battery: detect_on_battery(),
            #[cfg(target_os = "linux")]
            last_stamp: theme_config_stamp(),
        };
        (watcher, dark)
    }

    pub fn on_battery(&self) -> bool {
        self.on_battery
    }

    pub fn poll_on_battery(&mut self) -> bool {
        if self.last_power_check.elapsed() >= Duration::from_secs(15) {
            self.last_power_check = Instant::now();
            self.on_battery = detect_on_battery();
        }
        self.on_battery
    }

    pub fn poll(&mut self) -> Option<bool> {
        if self.last_check.elapsed() < Duration::from_secs(3) {
            return None;
        }
        self.last_check = Instant::now();
        #[cfg(target_os = "linux")]
        {
            let stamp = theme_config_stamp();
            if stamp != self.last_stamp {
                self.last_stamp = stamp;
                return Some(detect_system_dark());
            }
            None
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }
}
