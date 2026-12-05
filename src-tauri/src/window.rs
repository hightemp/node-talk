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

/// A window rectangle (position and size, physical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// T-1305: the default 1200×780 window did not fit a 1024×768 screen and
/// the composer ended up under the taskbar. Shrinks the window to the
/// monitor's work area and moves it inside; `None` when it already fits.
pub fn fit_into(win: Rect, area: Rect) -> Option<Rect> {
    let w = win.w.min(area.w);
    let h = win.h.min(area.h);
    let max_x = area.x + (area.w - w) as i32;
    let max_y = area.y + (area.h - h) as i32;
    let fitted = Rect {
        x: win.x.clamp(area.x, max_x),
        y: win.y.clamp(area.y, max_y),
        w,
        h,
    };
    (fitted != win).then_some(fitted)
}

/// The window size to fit: the outer size when it is plausible, else the
/// inner one. On Linux a window that is not shown yet reports its position
/// as its outer size (2280×172 on a second monitor), which made the fit
/// stretch the window over the screen at 480 px high.
pub fn frame_size(outer: (u32, u32), inner: (u32, u32)) -> (u32, u32) {
    const MAX_FRAME: u32 = 200;
    let plausible = outer.0 >= inner.0
        && outer.1 >= inner.1
        && outer.0 - inner.0 <= MAX_FRAME
        && outer.1 - inner.1 <= MAX_FRAME;
    if plausible { outer } else { inner }
}

/// Applies [`fit_into`] to a window on its current monitor.
#[cfg(desktop)]
#[cfg_attr(test, allow(dead_code))]
pub fn fit_to_screen<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    let (Ok(Some(monitor)), Ok(pos), Ok(outer), Ok(inner)) = (
        window.current_monitor(),
        window.outer_position(),
        window.outer_size(),
        window.inner_size(),
    ) else {
        return;
    };
    let (w, h) = frame_size((outer.width, outer.height), (inner.width, inner.height));
    let a = monitor.work_area();
    let area = Rect {
        x: a.position.x,
        y: a.position.y,
        w: a.size.width,
        h: a.size.height,
    };
    let win = Rect {
        x: pos.x,
        y: pos.y,
        w,
        h,
    };
    if let Some(r) = fit_into(win, area) {
        let _ = window.set_size(tauri::PhysicalSize::new(r.w, r.h));
        let _ = window.set_position(tauri::PhysicalPosition::new(r.x, r.y));
    }
}

/// WebView2 honours `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` and
/// `WEBVIEW2_USER_DATA_FOLDER` only when the app sets no options of its
/// own, and wry always sets them. A driver (msedgedriver asks for a
/// DevTools port this way) then never reached the webview (T-1304), so
/// the app forwards them itself. wry's default arguments stay first.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn webview2_overrides(
    get: impl Fn(&str) -> Option<String>,
) -> (Option<String>, Option<std::path::PathBuf>) {
    const WRY_DEFAULT: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
    let set = |k| get(k).filter(|v| !v.trim().is_empty());
    let args = set("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").map(|a| format!("{WRY_DEFAULT} {a}"));
    let dir = set("WEBVIEW2_USER_DATA_FOLDER").map(std::path::PathBuf::from);
    (args, dir)
}

#[cfg(test)]
mod tests {
    #[test]
    fn webview2_environment_overrides_reach_the_webview() {
        use std::collections::HashMap;
        let env = HashMap::from([
            (
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                "--remote-debugging-port=0",
            ),
            ("WEBVIEW2_USER_DATA_FOLDER", "C:\\tmp\\driver"),
        ]);
        let (args, dir) = super::webview2_overrides(|k| env.get(k).map(|v| v.to_string()));
        let args = args.unwrap();
        // wry's own defaults stay, the driver's arguments come last.
        assert!(
            args.starts_with("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection ")
        );
        assert!(args.ends_with(" --remote-debugging-port=0"));
        assert_eq!(dir, Some(std::path::PathBuf::from("C:\\tmp\\driver")));

        assert_eq!(super::webview2_overrides(|_| None), (None, None));
        assert_eq!(
            super::webview2_overrides(|_| Some(String::new())),
            (None, None)
        );
    }

    #[test]
    fn a_window_larger_than_the_work_area_is_shrunk_and_moved_inside() {
        let area = Rect {
            x: 0,
            y: 0,
            w: 1024,
            h: 728,
        };
        let win = Rect {
            x: -88,
            y: -6,
            w: 1200,
            h: 780,
        };
        assert_eq!(
            fit_into(win, area),
            Some(Rect {
                x: 0,
                y: 0,
                w: 1024,
                h: 728
            })
        );
    }

    #[test]
    fn a_bogus_outer_size_falls_back_to_the_inner_one() {
        // Seen on KDE X11 with three monitors: the hidden window reported
        // its position (2280, 172) as its outer size.
        assert_eq!(frame_size((2280, 172), (1200, 780)), (1200, 780));
        assert_eq!(frame_size((1200, 820), (1200, 780)), (1200, 820));
        assert_eq!(frame_size((1200, 780), (1200, 780)), (1200, 780));
        assert_eq!(frame_size((5000, 5000), (1200, 780)), (1200, 780));
    }

    #[test]
    fn a_window_that_fits_is_left_alone_and_one_off_screen_comes_back() {
        let area = Rect {
            x: 1920,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let ok = Rect {
            x: 2000,
            y: 100,
            w: 1200,
            h: 780,
        };
        assert_eq!(fit_into(ok, area), None);
        let off = Rect {
            x: 3500,
            y: 900,
            w: 1200,
            h: 780,
        };
        assert_eq!(
            fit_into(off, area),
            Some(Rect {
                x: 2640,
                y: 260,
                w: 1200,
                h: 780
            })
        );
    }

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
