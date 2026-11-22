//! System tray (T-606, FR-N1/N2): toggle window, do-not-disturb, quit;
//! icon reflects unread / DND. Decisions are pure and unit-tested.

/// Which tray icon to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayIconState {
    Normal,
    Unread,
    Dnd,
}

pub fn icon_state(unread: u32, dnd: bool) -> TrayIconState {
    if dnd {
        TrayIconState::Dnd
    } else if unread > 0 {
        TrayIconState::Unread
    } else {
        TrayIconState::Normal
    }
}

/// Close button hides to tray only when a tray actually exists.
pub fn hide_on_close(close_to_tray: bool, tray_available: bool) -> bool {
    close_to_tray && tray_available
}

/// Start without showing the window (autostart `--minimized` or the
/// "start in tray" setting) — only if the user can bring it back.
pub fn start_hidden(args: &[String], start_in_tray: bool, tray_available: bool) -> bool {
    tray_available && (start_in_tray || args.iter().any(|a| a == "--minimized"))
}

pub fn tooltip(locale: &str, unread: u32, dnd: bool) -> String {
    use crate::i18n::tr;
    match (unread, dnd) {
        (_, true) => tr(locale, "tray.tooltip_dnd", &[]),
        (0, _) => tr(locale, "app.name", &[]),
        (n, _) => tr(locale, "tray.tooltip_unread", &[("count", n.to_string())]),
    }
}

#[cfg(all(desktop, not(test)))]
pub use imp::*;

#[cfg(all(desktop, not(test)))]
mod imp {
    use super::{TrayIconState, icon_state, tooltip};
    use crate::state::AppState;
    use nodetalk_core::CoreEvent;
    use nodetalk_core::store::settings as keys;
    use tauri::image::Image;
    use tauri::menu::{CheckMenuItem, Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use tauri::{AppHandle, Manager, Wry};

    /// UI locale from the saved preference (`i18n.language`).
    pub async fn locale(state: &AppState) -> &'static str {
        let pref = state.node.setting("i18n.language").await.ok().flatten();
        crate::i18n::resolve(pref.as_deref(), crate::i18n::system_locale().as_deref())
    }

    fn menu(app: &AppHandle, locale: &str, dnd_on: bool) -> tauri::Result<Menu<Wry>> {
        use crate::i18n::tr;
        let toggle = MenuItem::with_id(
            app,
            "toggle",
            tr(locale, "tray.toggle", &[]),
            true,
            None::<&str>,
        )?;
        let dnd = CheckMenuItem::with_id(
            app,
            "dnd",
            tr(locale, "tray.dnd", &[]),
            true,
            dnd_on,
            None::<&str>,
        )?;
        let quit = MenuItem::with_id(
            app,
            "quit",
            tr(locale, "tray.quit", &[]),
            true,
            None::<&str>,
        )?;
        Menu::with_items(app, &[&toggle, &dnd, &quit])
    }

    fn image(state: TrayIconState) -> Option<Image<'static>> {
        let bytes: &'static [u8] = if cfg!(target_os = "macos") {
            include_bytes!("../icons/tray/template/32x32.png")
        } else {
            match state {
                TrayIconState::Normal => include_bytes!("../icons/tray/normal/32x32.png"),
                TrayIconState::Unread => include_bytes!("../icons/tray/unread/32x32.png"),
                TrayIconState::Dnd => include_bytes!("../icons/tray/dnd/32x32.png"),
            }
        };
        Image::from_bytes(bytes).ok()
    }

    pub fn toggle_window(app: &AppHandle) {
        if let Some(w) = app.get_webview_window("main") {
            if w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) {
                let _ = w.hide();
            } else {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
    }

    /// Creates the tray. Returns `None` where the platform has no tray
    /// (e.g. GNOME without the AppIndicator extension).
    pub fn create(app: &AppHandle, state: &AppState) -> Option<TrayIcon> {
        let dnd_on =
            tauri::async_runtime::block_on(state.node.setting(keys::NOTIFICATIONS_DND.name))
                .ok()
                .flatten()
                .is_some_and(|v| v == "1");
        let loc = tauri::async_runtime::block_on(locale(state));
        let build = || -> tauri::Result<TrayIcon> {
            let menu = menu(app, loc, dnd_on)?;
            let mut builder = TrayIconBuilder::with_id("main")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip(tooltip(loc, 0, dnd_on))
                .icon_as_template(cfg!(target_os = "macos"))
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle" => toggle_window(app),
                    "quit" => app.exit(0),
                    "dnd" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Some(state) = app.try_state::<AppState>() {
                                let on = state
                                    .node
                                    .setting(keys::NOTIFICATIONS_DND.name)
                                    .await
                                    .ok()
                                    .flatten()
                                    .is_some_and(|v| v == "1");
                                let _ = state
                                    .node
                                    .set_setting(
                                        keys::NOTIFICATIONS_DND.name,
                                        if on { "0" } else { "1" },
                                    )
                                    .await;
                                refresh(&app, &state).await;
                            }
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_window(tray.app_handle());
                    }
                });
            if let Some(img) = image(icon_state(0, dnd_on)) {
                builder = builder.icon(img);
            }
            builder.build(app)
        };
        match build() {
            Ok(tray) => Some(tray),
            Err(e) => {
                tracing::warn!(error = %e, "system tray unavailable");
                None
            }
        }
    }

    /// Updates tray icon, tooltip and window badge from the unread count
    /// and the DND setting (the badge also works without a tray).
    pub async fn refresh(app: &AppHandle<Wry>, state: &AppState) {
        let unread = state.node.unread_count(None).await.unwrap_or(0);
        let dnd = state
            .node
            .setting(keys::NOTIFICATIONS_DND.name)
            .await
            .ok()
            .flatten()
            .is_some_and(|v| v == "1");
        let Some(tray) = app.tray_by_id("main") else {
            if let Some(w) = app.get_webview_window("main") {
                set_badge(&w, unread);
            }
            return;
        };
        if let Some(img) = image(icon_state(unread, dnd)) {
            let _ = tray.set_icon(Some(img));
            let _ = tray.set_icon_as_template(cfg!(target_os = "macos"));
        }
        let loc = locale(state).await;
        let _ = tray.set_tooltip(Some(tooltip(loc, unread, dnd)));
        if let Ok(m) = menu(app, loc, dnd) {
            let _ = tray.set_menu(Some(m));
        }
        if let Some(w) = app.get_webview_window("main") {
            set_badge(&w, unread);
        }
    }

    /// Unread badge (FR-N4): Dock/launcher count on macOS and Linux, taskbar
    /// overlay icon on Windows. Unsupported desktops ignore it.
    fn set_badge(window: &tauri::WebviewWindow, unread: u32) {
        #[cfg(target_os = "windows")]
        {
            let overlay = (unread > 0).then(|| image(TrayIconState::Unread)).flatten();
            let _ = window.set_overlay_icon(overlay);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = window.set_badge_count((unread > 0).then(|| i64::from(unread)));
        }
    }

    /// Keeps the tray in sync with incoming messages and settings.
    pub fn spawn_updater(app: AppHandle<Wry>, state: &AppState) {
        let mut rx = state.node.subscribe();
        tauri::async_runtime::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(CoreEvent::MessageUpserted { .. }) => {
                        if let Some(state) = app.try_state::<AppState>() {
                            refresh(&app, &state).await;
                        }
                    }
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => break,
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_reflects_dnd_first_then_unread() {
        assert_eq!(icon_state(0, false), TrayIconState::Normal);
        assert_eq!(icon_state(3, false), TrayIconState::Unread);
        assert_eq!(icon_state(3, true), TrayIconState::Dnd);
        assert_eq!(tooltip("en", 0, false), "NodeTalk");
        assert_eq!(tooltip("en", 2, false), "NodeTalk — 2 unread");
        assert_eq!(tooltip("en", 2, true), "NodeTalk — do not disturb");
        assert_eq!(tooltip("ru", 5, false), "NodeTalk — 5 непрочитанных");
    }

    #[test]
    fn hiding_requires_a_tray() {
        assert!(hide_on_close(true, true));
        assert!(
            !hide_on_close(true, false),
            "without a tray, closing must quit"
        );
        assert!(!hide_on_close(false, true));
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(start_hidden(
            &args(&["nodetalk", "--minimized"]),
            false,
            true
        ));
        assert!(start_hidden(&args(&["nodetalk"]), true, true));
        assert!(
            !start_hidden(&args(&["nodetalk", "--minimized"]), true, false),
            "never start invisible without a tray"
        );
        assert!(!start_hidden(&args(&["nodetalk"]), false, true));
    }
}
