//! Android specifics of the mobile layout (T-1106): the default display
//! name comes from the device name (phones have no useful host name), and
//! the system bar strips follow the UI theme background.

/// Longest default name taken from the device; people can type more.
const NAME_MAX: usize = 40;

/// The core's last-resort name; saved by earlier versions (onboarding)
/// before phones had a device name, so it counts as "not chosen".
const FALLBACK_NAME: &str = "user";

/// The display name to set at start: only when none was chosen yet.
pub fn name_to_set(stored: Option<&str>, device: Option<&str>) -> Option<String> {
    if stored.is_some_and(|s| s.trim() != FALLBACK_NAME) {
        return None;
    }
    let name: String = device?.trim().chars().take(NAME_MAX).collect();
    let name = name.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// Whether a `#rrggbb` background is dark (light status bar icons on it).
pub fn is_dark(color: &str) -> Option<bool> {
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    // Rec. 601 luma; below the middle reads as dark.
    Some(0.299 * r + 0.587 * g + 0.114 * b < 128.0)
}

/// Colors the system bars for a theme background; ignores bad values.
#[cfg_attr(desktop, allow(dead_code))]
pub fn apply_bars(app: &tauri::AppHandle<crate::AppRuntime>, color: &str) {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    if let Some(dark) = is_dark(color)
        && let Err(e) = app.nodetalk_android().set_bars(color, dark)
    {
        tracing::debug!(error = %e, "system bars not colored");
    }
}

/// Start-up defaults on Android: device name, bar colors.
#[cfg(mobile)]
pub fn apply_defaults(app: &tauri::AppHandle<crate::AppRuntime>, state: &crate::state::AppState) {
    use nodetalk_core::store::settings as keys;
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    let node = &state.node;
    tauri::async_runtime::block_on(async {
        let stored = node.setting(keys::DISPLAY_NAME.name).await.ok().flatten();
        let device = app.nodetalk_android().device_name().ok();
        if let Some(name) = name_to_set(stored.as_deref(), device.as_deref())
            && let Err(e) = node.set_display_name(&name).await
        {
            tracing::warn!(error = %e, "device name not used");
        }
        if let Some(bg) = node.setting(keys::UI_WINDOW_BG.name).await.ok().flatten() {
            apply_bars(app, &bg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_name_is_used_until_one_is_chosen() {
        assert_eq!(
            name_to_set(None, Some(" Galaxy A16 ")).as_deref(),
            Some("Galaxy A16")
        );
        assert_eq!(name_to_set(Some("Anna"), Some("Galaxy A16")), None);
        assert_eq!(
            name_to_set(Some("user"), Some("Galaxy A16")).as_deref(),
            Some("Galaxy A16"),
            "the old fallback was never chosen"
        );
        assert_eq!(name_to_set(None, Some("  ")), None);
        assert_eq!(name_to_set(None, None), None);
        let long = "x".repeat(100);
        assert_eq!(
            name_to_set(None, Some(&long)).map(|n| n.chars().count()),
            Some(NAME_MAX)
        );
    }

    #[test]
    fn bar_icons_follow_the_background_brightness() {
        assert_eq!(is_dark("#0f1115"), Some(true));
        assert_eq!(is_dark("#f6f7f9"), Some(false));
        assert_eq!(is_dark("#FFFFFF"), Some(false));
        assert_eq!(is_dark("white"), None);
        assert_eq!(is_dark("#fff"), None);
        assert_eq!(is_dark("#gg0000"), None);
    }
}
