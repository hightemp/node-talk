//! Main window and titlebar (T-604, FR-U3). The pure decision functions
//! are unit tested; platform calls are thin.

use serde::{Deserialize, Serialize};

/// User preference for the titlebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum TitlebarMode {
    Auto,
    Custom,
    System,
}

impl TitlebarMode {
    pub fn parse(s: &str) -> Self {
        match s {
            "custom" => Self::Custom,
            "system" => Self::System,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Custom => "custom",
            Self::System => "system",
        }
    }
}

/// What the UI needs to lay out its titlebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TitlebarInfo {
    pub mode: TitlebarMode,
    /// The app draws its own titlebar (window controls included, except
    /// macOS where the native traffic lights stay).
    pub custom: bool,
    pub platform: String,
}

/// Tiling compositors/WMs where client-side decorations are unwelcome.
pub fn is_tiling_wm(env: impl Fn(&str) -> Option<String>) -> bool {
    const SOCKETS: [&str; 4] = [
        "SWAYSOCK",
        "HYPRLAND_INSTANCE_SIGNATURE",
        "I3SOCK",
        "NIRI_SOCKET",
    ];
    const DESKTOPS: [&str; 8] = [
        "sway", "hyprland", "i3", "niri", "bspwm", "qtile", "awesome", "river",
    ];
    if SOCKETS
        .iter()
        .any(|v| env(v).is_some_and(|s| !s.is_empty()))
    {
        return true;
    }
    env("XDG_CURRENT_DESKTOP")
        .map(|d| d.to_ascii_lowercase())
        .is_some_and(|d| d.split(':').any(|part| DESKTOPS.contains(&part)))
}

/// Whether the app draws its own titlebar.
pub fn resolve_custom(mode: TitlebarMode, os: &str, tiling: bool) -> bool {
    if matches!(os, "android" | "ios") {
        return false; // no window chrome on mobile
    }
    match mode {
        TitlebarMode::Custom => true,
        TitlebarMode::System => false,
        TitlebarMode::Auto => !(os == "linux" && tiling),
    }
}

/// Parses `#rrggbb`.
pub fn parse_hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

/// Decided once at startup.
#[derive(Debug, Clone, Copy, Default)]
pub struct StartupFlags {
    pub start_hidden: bool,
    #[cfg_attr(any(test, mobile), allow(dead_code))]
    pub tray_available: bool,
}

pub fn current_tiling() -> bool {
    is_tiling_wm(|k| std::env::var(k).ok())
}

/// Applies the titlebar choice to a window at runtime.
pub fn apply_titlebar<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, custom: bool) {
    #[cfg(target_os = "macos")]
    {
        use tauri::TitleBarStyle;
        let _ = window.set_title_bar_style(if custom {
            TitleBarStyle::Overlay
        } else {
            TitleBarStyle::Visible
        });
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let _ = window.set_decorations(!custom);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (window, custom);
    }
}

pub fn apply_background<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, hex: &str) {
    if let Some((r, g, b)) = parse_hex_color(hex) {
        let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn tiling_window_managers_are_detected() {
        assert!(is_tiling_wm(env(&[("SWAYSOCK", "/run/sway.sock")])));
        assert!(is_tiling_wm(env(&[("HYPRLAND_INSTANCE_SIGNATURE", "abc")])));
        assert!(is_tiling_wm(env(&[("XDG_CURRENT_DESKTOP", "Hyprland")])));
        assert!(is_tiling_wm(env(&[(
            "XDG_CURRENT_DESKTOP",
            "sway:wlroots"
        )])));
        assert!(!is_tiling_wm(env(&[(
            "XDG_CURRENT_DESKTOP",
            "ubuntu:GNOME"
        )])));
        assert!(!is_tiling_wm(env(&[
            ("XDG_CURRENT_DESKTOP", "KDE"),
            ("SWAYSOCK", "")
        ])));
        assert!(!is_tiling_wm(env(&[])));
    }

    #[test]
    fn auto_mode_picks_system_decorations_only_on_tiling_linux() {
        assert!(resolve_custom(TitlebarMode::Auto, "linux", false));
        assert!(!resolve_custom(TitlebarMode::Auto, "linux", true));
        assert!(resolve_custom(TitlebarMode::Auto, "windows", true));
        assert!(resolve_custom(TitlebarMode::Auto, "macos", false));
        assert!(
            resolve_custom(TitlebarMode::Custom, "linux", true),
            "explicit choice wins"
        );
        assert!(!resolve_custom(TitlebarMode::System, "windows", false));
        assert!(
            !resolve_custom(TitlebarMode::Custom, "android", false),
            "no titlebar on mobile"
        );
    }

    #[test]
    fn modes_round_trip_and_unknown_means_auto() {
        for m in [
            TitlebarMode::Auto,
            TitlebarMode::Custom,
            TitlebarMode::System,
        ] {
            assert_eq!(TitlebarMode::parse(m.as_str()), m);
        }
        assert_eq!(TitlebarMode::parse("fancy"), TitlebarMode::Auto);
    }

    #[test]
    fn hex_colors() {
        assert_eq!(parse_hex_color("#1b1d21"), Some((0x1b, 0x1d, 0x21)));
        assert_eq!(parse_hex_color("#FFFFFF"), Some((255, 255, 255)));
        assert_eq!(parse_hex_color("1b1d21"), None);
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#gg0000"), None);
    }
}
