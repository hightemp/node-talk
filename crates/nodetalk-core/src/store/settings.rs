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
numeric!(u16, u32, u64, i64);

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
    /// Chunk size for v2 (encrypted) peers, up to 1 MiB (T-911); v1 peers
    /// get at most 64 KiB, like 0.1.9.
    CHUNK_SIZE: u32 = "net.chunk_size", 262_144;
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
    /// Write and show Markdown (FR-C9); off shows raw text and sends plain.
    CHAT_MARKDOWN: bool = "chat.markdown", true;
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
    /// A trusted v1 peer first seen with a v2 key: `"auto"` binds it and
    /// keeps trust (TOFU), `"ask"` asks the user again (FR-I6).
    TRUST_V1_UPGRADE: String = "trust.v1_upgrade", "auto".to_owned();
    // Shared folders (1.2, PRD §5.4.1)
    /// Master switch; nothing is served while off (FR-SH9).
    SHARING_ENABLED: bool = "share.enabled", false;
    /// Thumbnails of pictures in the Files section (T-1509): off, no
    /// `share_thumb` is sent and no local thumbnail is made.
    FILES_THUMBS: bool = "files.thumbs", true;
    /// JSON of the last 0.1.x import report (T-1001); empty = never.
    IMPORT_LAST: String = "import.last", String::new();
    // Updates (T-1203, PRD §5.12)
    /// `off`, `notify` or `auto` (FR-UP4).
    UPDATE_MODE: String = "update.mode", "notify".to_owned();
    /// `stable` or `beta` (FR-UP1).
    UPDATE_CHANNEL: String = "update.channel", "stable".to_owned();
    /// A version the user chose to skip; empty = none.
    UPDATE_SKIPPED: String = "update.skipped", String::new();
    /// Unix time of the last successful check; 0 = never.
    UPDATE_LAST_CHECK: u64 = "update.last_check", 0;
    /// JSON list of successor signing keys accepted by rotation (FR-UP3).
    UPDATE_KEYS: String = "update.keys", String::new();
    /// The app version that last ran (FR-UP8 backup, FR-UP10 "What's new").
    APP_VERSION: String = "app.version", String::new();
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

/// Checks a raw value for a key the core understands before it is stored
/// through the API (FR-S: the settings screen validates as well). Unknown
/// keys (UI preferences) are accepted as they are.
pub fn validate(key: &str, value: &str) -> Result<(), String> {
    fn range<T: SettingValue + PartialOrd + std::fmt::Display>(
        value: &str,
        min: T,
        max: T,
    ) -> Result<(), String> {
        match T::parse(value) {
            Some(v) if v >= min && v <= max => Ok(()),
            _ => Err(format!("expected a number from {min} to {max}")),
        }
    }
    fn one_of(value: &str, allowed: &[&str]) -> Result<(), String> {
        if allowed.contains(&value) {
            Ok(())
        } else {
            Err(format!("expected one of: {}", allowed.join(", ")))
        }
    }
    const BOOLS: [&str; 13] = [
        CHAT_MARKDOWN.name,
        START_IN_TRAY.name,
        MINIMIZE_TO_TRAY.name,
        CLOSE_TO_TRAY.name,
        NOTIFICATIONS_ENABLED.name,
        NOTIFICATIONS_DND.name,
        NOTIFICATIONS_PREVIEW.name,
        NOTIFICATIONS_WHEN_FOCUSED.name,
        FILES_AUTO_ACCEPT.name,
        CHAT_READ_RECEIPTS.name,
        COMPAT_V1_ENABLED.name,
        SHARING_ENABLED.name,
        FILES_THUMBS.name,
    ];
    match key {
        k if k == DISCOVERY_PORT.name || k == MULTICAST_PORT.name => range(value, 1u16, u16::MAX),
        k if k == TCP_PORT.name => range(value, 0u16, u16::MAX),
        k if k == UPDATE_MODE.name => one_of(value, &["off", "notify", "auto"]),
        k if k == UPDATE_CHANNEL.name => one_of(value, &["stable", "beta"]),
        k if k == PEER_TIMEOUT_SECS.name => range(value, 5u32, 600),
        k if k == MAX_PARALLEL_TRANSFERS.name => range(value, 1u32, 10),
        k if k == CHUNK_SIZE.name => range(value, 4_096u32, 1 << 20),
        k if k == FILES_AUTO_ACCEPT_MAX_MB.name => range(value, 1u32, 1_000_000),
        k if k == CHAT_QUEUE_TTL_SECS.name => range(value, 0u32, u32::MAX),
        k if k == MULTICAST_GROUP.name => match value.parse::<std::net::Ipv4Addr>() {
            Ok(ip) if ip.is_multicast() => Ok(()),
            _ => Err("expected an IPv4 multicast address (224.0.0.0 to 239.255.255.255)".into()),
        },
        k if k == TRUST_V1_UPGRADE.name => match value {
            "auto" | "ask" => Ok(()),
            _ => Err("expected auto or ask".into()),
        },
        k if k == UI_TITLEBAR.name => match value {
            "auto" | "custom" | "system" => Ok(()),
            _ => Err("expected auto, custom or system".into()),
        },
        k if BOOLS.contains(&k) || k == COMPAT_REJECT_DOWNGRADE.name => match value {
            "0" | "1" => Ok(()),
            _ => Err("expected 0 or 1".into()),
        },
        _ => Ok(()),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_known_keys() {
        assert!(validate(DISCOVERY_PORT.name, "45821").is_ok());
        assert!(validate(DISCOVERY_PORT.name, "0").is_err());
        assert!(validate(DISCOVERY_PORT.name, "70000").is_err());
        assert!(validate(DISCOVERY_PORT.name, "abc").is_err());
        assert!(validate(TCP_PORT.name, "0").is_ok());
        assert!(validate(PEER_TIMEOUT_SECS.name, "4").is_err());
        assert!(validate(PEER_TIMEOUT_SECS.name, "600").is_ok());
        assert!(validate(MAX_PARALLEL_TRANSFERS.name, "0").is_err());
        assert!(validate(MAX_PARALLEL_TRANSFERS.name, "10").is_ok());
        assert!(validate(MULTICAST_GROUP.name, "239.255.42.99").is_ok());
        assert!(validate(MULTICAST_GROUP.name, "192.168.1.1").is_err());
        assert!(validate(MULTICAST_GROUP.name, "ff02::1").is_err());
        assert!(validate(FILES_AUTO_ACCEPT.name, "1").is_ok());
        assert!(validate(FILES_AUTO_ACCEPT.name, "yes").is_err());
        assert!(validate(FILES_AUTO_ACCEPT_MAX_MB.name, "0").is_err());
        assert!(validate(UI_TITLEBAR.name, "system").is_ok());
        assert!(validate(UI_TITLEBAR.name, "fancy").is_err());
        assert!(validate(CHAT_QUEUE_TTL_SECS.name, "0").is_ok());
        assert!(validate(TRUST_V1_UPGRADE.name, "ask").is_ok());
        assert!(validate(TRUST_V1_UPGRADE.name, "never").is_err());
        // Keys the core does not know (UI preferences) are free-form.
        assert!(validate("ui.list_width", "anything").is_ok());
    }
}
