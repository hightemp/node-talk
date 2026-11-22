//! Typed settings over the key/value `settings` table. Keys and value
//! encodings are those of 0.1.x (`"1"`/`"0"` booleans, decimal numbers),
//! so imported databases keep their configuration. Unparsable values fall
//! back to the default rather than failing.

use crate::store::StoreError;
use rusqlite::{Connection, OptionalExtension, params};

/// A value that can be stored as text.
pub trait SettingValue: Sized {
    fn parse(raw: &str) -> Option<Self>;
    fn render(&self) -> String;
}

impl SettingValue for bool {
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        }
    }
    fn render(&self) -> String {
        if *self { "1" } else { "0" }.to_owned()
    }
}

impl SettingValue for String {
    fn parse(raw: &str) -> Option<Self> {
        Some(raw.to_owned())
    }
    fn render(&self) -> String {
        self.clone()
    }
}

macro_rules! numeric {
    ($($t:ty),+) => {$(
        impl SettingValue for $t {
            fn parse(raw: &str) -> Option<Self> { raw.trim().parse().ok() }
            fn render(&self) -> String { self.to_string() }
        }
    )+};
}
numeric!(u16, u32, i64);

/// A typed setting key with its default.
#[derive(Debug, Clone, Copy)]
pub struct Key<T> {
    pub name: &'static str,
    pub default: fn() -> T,
}

macro_rules! keys {
    ($($(#[$m:meta])* $id:ident: $t:ty = $name:literal, $default:expr;)+) => {$(
        $(#[$m])*
        pub const $id: Key<$t> = Key {
            name: $name,
            default: { fn d() -> $t { $default } d },
        };
    )+};
}

keys! {
    // Identity (0.1.x)
    PEER_ID: String = "peer_id", String::new();
    FINGERPRINT: String = "fingerprint", String::new();
    /// Local nickname; defaults to the host name like 0.1.x.
    DISPLAY_NAME: String = "display_name", default_display_name();
    // Network (0.1.x)
    DISCOVERY_PORT: u16 = "net.discovery_port", 45_821;
    MULTICAST_PORT: u16 = "net.multicast_port", 45_822;
    MULTICAST_GROUP: String = "net.multicast_group", "239.255.42.99".to_owned();
    /// `0` = pick a free port.
    TCP_PORT: u16 = "net.tcp_port", 0;
    PEER_TIMEOUT_SECS: u32 = "net.peer_timeout", 20;
    MAX_PARALLEL_TRANSFERS: u32 = "net.max_parallel_transfers", 3;
    CHUNK_SIZE: u32 = "net.chunk_size", 65_536;
    // Storage / UX (0.1.x)
    /// Empty = platform default downloads folder.
    DOWNLOADS_DIR: String = "downloads_dir", String::new();
    START_IN_TRAY: bool = "tray.start_in_tray", false;
    MINIMIZE_TO_TRAY: bool = "tray.minimize_to_tray", true;
    CLOSE_TO_TRAY: bool = "tray.close_to_tray", true;
    NOTIFICATIONS_ENABLED: bool = "notifications.enabled", true;
    /// Do not disturb: no notifications, DND tray icon (1.0).
    NOTIFICATIONS_DND: bool = "notifications.dnd", false;
    /// Show message text in notifications (privacy switch).
    NOTIFICATIONS_PREVIEW: bool = "notifications.preview", true;
    /// Notify even while the window is focused.
    NOTIFICATIONS_WHEN_FOCUSED: bool = "notifications.when_focused", false;
    /// `"en"` (default, FR-L1), `"ru"` or `"system"`.
    LANGUAGE: String = "i18n.language", "en".to_owned();
    // Files (1.0, PRD §5.4)
    /// Accept offers from trusted peers automatically (FR-F8).
    FILES_AUTO_ACCEPT: bool = "files.auto_accept", false;
    /// Size limit for auto-accept, MiB.
    FILES_AUTO_ACCEPT_MAX_MB: u32 = "files.auto_accept_max_mb", 100;
    // Chat (1.0, PRD §5.3)
    /// Send `read` acknowledgements (FR-C14).
    CHAT_READ_RECEIPTS: bool = "chat.read_receipts", true;
    /// Offline queue lifetime; `0` = unlimited (FR-C5).
    CHAT_QUEUE_TTL_SECS: u32 = "chat.queue_ttl_secs", 0;
    // UI shell (1.0, PRD §5.5)
    /// Titlebar: `"auto"`, `"custom"` or `"system"` (FR-U3).
    UI_TITLEBAR: String = "ui.titlebar", "auto".to_owned();
    /// Window background `#rrggbb` written by the theme engine (no flash).
    UI_WINDOW_BG: String = "ui.window_bg", String::new();
    // Compatibility (1.0, PRD §5.10)
    COMPAT_V1_ENABLED: bool = "compat.v1_enabled", true;
    COMPAT_REJECT_DOWNGRADE: bool = "compat.reject_downgrade", true;
}

fn default_display_name() -> String {
    ["HOSTNAME", "COMPUTERNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "user".to_owned())
}

pub fn get_raw(c: &Connection, key: &str) -> Result<Option<String>, StoreError> {
    Ok(
        c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
            r.get(0)
        })
        .optional()?,
    )
}

pub fn set_raw(c: &Connection, key: &str, value: &str) -> Result<(), StoreError> {
    c.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn get<T: SettingValue>(c: &Connection, key: &Key<T>) -> Result<T, StoreError> {
    Ok(get_raw(c, key.name)?
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| T::parse(&raw))
        .unwrap_or_else(key.default))
}

pub fn set<T: SettingValue>(c: &Connection, key: &Key<T>, value: &T) -> Result<(), StoreError> {
    set_raw(c, key.name, &value.render())
}
