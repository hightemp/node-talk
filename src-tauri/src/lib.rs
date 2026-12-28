//! Tauri shell: wires `nodetalk-core` to the WebView (commands, events,
//! window, tray). No business logic lives here.

// The macOS menu bar; its labels are tested on every host.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod app_menu;
mod camera;
mod commands;
mod external;
mod i18n;
// The DMA-BUF workaround runs on Linux; its rule is tested on every host.
#[cfg_attr(any(not(target_os = "linux"), test), allow(dead_code))]
mod host_env;
#[cfg_attr(any(not(target_os = "linux"), test), allow(dead_code))]
mod linux_webkit;
#[cfg_attr(desktop, allow(dead_code))]
mod mobile;
mod notify;
mod platform;
mod security;
// The foreground service exists on Android; its texts are tested on the host.
#[cfg_attr(desktop, allow(dead_code))]
mod service;
mod share;
mod startup;
mod state;
mod updates;
// Tray helpers are pure and tested on the host; mobile has no tray.
#[cfg_attr(mobile, allow(dead_code))]
mod tray;
mod window;

pub use state::{AppState, CoreEventPayload};

use tauri_specta::{ErrorHandlingMode, collect_commands, collect_events};

/// Runtime the commands are compiled for: the real webview in the app,
/// Tauri's mock runtime in unit tests (specta needs concrete types).
#[cfg(not(test))]
pub type AppRuntime = tauri::Wry;
#[cfg(test)]
pub type AppRuntime = tauri::test::MockRuntime;

/// Typed command/event registry shared by the app and the bindings export.
pub fn specta_builder() -> tauri_specta::Builder<AppRuntime> {
    tauri_specta::Builder::<AppRuntime>::new()
        .commands(collect_commands![
            commands::app_info,
            commands::identity,
            commands::set_display_name,
            commands::get_setting,
            commands::set_setting,
            commands::shares,
            commands::save_share,
            commands::delete_share,
            commands::local_roots,
            commands::storage_access,
            commands::request_storage_access,
            commands::pick_share_folder,
            commands::local_ls,
            commands::local_thumb,
            commands::local_copy,
            commands::local_jobs,
            commands::cancel_local_job,
            commands::local_mkdir,
            commands::local_rename,
            commands::local_delete,
            commands::remote_shares,
            commands::remote_ls,
            commands::remote_thumb,
            commands::remote_mkdir,
            commands::remote_rename,
            commands::remote_delete,
            commands::remote_download,
            commands::remote_upload,
            commands::remote_copy,
            commands::peers,
            commands::unread_counts,
            commands::set_trust,
            commands::rename_peer,
            commands::set_peer_flags,
            commands::set_allow_downgrade,
            commands::remove_peer,
            commands::peer_safety_code,
            commands::connect_manual,
            commands::messages,
            commands::search,
            commands::send_text,
            commands::edit_message,
            commands::delete_message,
            commands::react,
            commands::draft,
            commands::save_draft,
            commands::mark_read,
            commands::set_typing,
            commands::cancel_queued,
            commands::send_file,
            commands::accept_file,
            commands::reject_file,
            commands::pause_transfer,
            commands::resume_transfer,
            commands::cancel_transfer,
            commands::active_transfers,
            commands::peer_transfers,
            commands::save_transfer_as,
            commands::stage_file,
            commands::recent_transfers,
            commands::clear_transfers,
            commands::local_files,
            commands::network_status,
            commands::device_status,
            commands::request_notifications,
            commands::request_battery_exemption,
            commands::set_foreground_service,
            commands::legacy_status,
            commands::import_legacy,
            commands::events,
            commands::filtered_events,
            commands::export_events,
            commands::titlebar_info,
            commands::set_titlebar_mode,
            commands::set_window_background,
            commands::window_ready,
            commands::autostart_enabled,
            commands::set_autostart,
            commands::open_transfer,
            commands::transfer_thumb,
            commands::transfer_image,
            commands::reveal_transfer,
            commands::open_url,
            commands::set_language,
            commands::set_dnd,
            share::take_share,
            commands::update_status,
            commands::check_updates,
            commands::skip_update,
            commands::update_install_info,
            commands::install_update,
            commands::updated_from,
            commands::install_update_file,
            notify::take_open_chat,
        ])
        .events(collect_events![
            CoreEventPayload,
            share::ShareReceived,
            notify::OpenChat
        ])
        .error_handling(ErrorHandlingMode::Result)
        // Timestamps and file sizes stay far below 2^53.
        .dangerously_cast_bigints_to_number()
}

/// Generated TypeScript bindings consumed by the UI.
pub const BINDINGS_PATH: &str = "../ui/src/lib/ipc/bindings.ts";

/// Exports the TypeScript bindings to `path`.
pub fn export_bindings(path: &std::path::Path) {
    specta_builder()
        .export(
            specta_typescript::Typescript::default().header("// Generated by tauri-specta (pnpm bindings). Do not edit.\n/* eslint-disable */\n// @ts-nocheck"),
            path,
        )
        .expect("export TypeScript bindings");
}

#[cfg(not(test))]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::Manager;
    // First: may re-exec the process before anything else starts (T-1401).
    #[cfg(target_os = "linux")]
    linux_webkit::apply();
    startup::mark();
    let builder = specta_builder();
    // The WebView may use the camera only (T-1402).
    let app = tauri::Builder::default().on_permission_request(|_, kind| camera::decide(&kind));
    #[cfg(desktop)]
    let app = app
        // Must be first: a second launch focuses the running window (FR-N6).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        // Size and position only; visibility is driven by window_ready.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        - tauri_plugin_window_state::StateFlags::VISIBLE,
                )
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ));
    app.plugin(tauri_plugin_notification::init())
        // Multicast lock and device state on Android; a no-op elsewhere.
        .plugin(tauri_plugin_nodetalk_android::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(navigation_guard())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let data_dir = app.path().app_data_dir()?;
            let downloads = downloads_dir(app.handle(), &data_dir);
            let guard = nodetalk_core::logging::init(&data_dir.join("logs"), "info").ok();
            // Developer switch: keep a local run off the real LAN.
            let lan = std::env::var_os("NODETALK_NO_LAN").is_none();
            let state = tauri::async_runtime::block_on(AppState::start(
                &data_dir,
                downloads,
                lan,
                state::legacy_candidates(),
                Some(state::update_config()),
            ))?;
            tracing::info!("startup: core running after {} ms", startup::elapsed_ms());
            state::spawn_event_bridge(app.handle().clone(), &state);
            #[cfg(target_os = "macos")]
            if let Err(e) = app_menu::apply(
                app.handle(),
                tauri::async_runtime::block_on(i18n::locale(&state)),
            ) {
                tracing::warn!("menu bar: {e}");
            }
            #[cfg(desktop)]
            let tray_available = {
                let tray = tray::create(app.handle(), &state);
                tray::spawn_updater(app.handle().clone(), &state);
                tray.is_some()
            };
            // Desktop and Android alike (channels and actions: T-1107).
            notify::spawn(app.handle().clone(), &state);
            #[cfg(mobile)]
            service::spawn(app.handle().clone(), &state);
            share::listen(app.handle());
            #[cfg(mobile)]
            mobile::apply_defaults(app.handle(), &state);
            #[cfg(not(desktop))]
            let tray_available = false;
            let start_in_tray =
                setting_bool(&state, nodetalk_core::store::settings::START_IN_TRAY.name);
            let hidden = tray::start_hidden(
                &std::env::args().collect::<Vec<_>>(),
                start_in_tray,
                tray_available,
            );
            app.manage(window::StartupFlags {
                start_hidden: hidden,
                tray_available,
            });
            if let Some(main) = app.get_webview_window("main") {
                prepare_main_window(&main, &state, hidden);
                #[cfg(target_os = "linux")]
                camera::enable_media_stream(&main);
                // Tray, close-to-tray and minimize exist on desktop only.
                #[cfg(desktop)]
                {
                    let handle = app.handle().clone();
                    main.on_window_event(move |event| on_main_window_event(&handle, event));
                }
            }
            // FR-UP8 backup and FR-UP10 "What's new": a new version?
            match tauri::async_runtime::block_on(
                state.node.note_app_version(env!("CARGO_PKG_VERSION")),
            ) {
                Ok(previous) => app.manage(crate::updates::UpdatedFrom(previous)),
                Err(e) => {
                    tracing::warn!(error = %e, "app version not recorded");
                    app.manage(crate::updates::UpdatedFrom(None))
                }
            };
            app.manage(crate::updates::PendingInstall::default());
            app.manage(state);
            app.manage(LogGuard(guard));
            Ok(())
        })
        .build(context())
        .expect("error while building NodeTalk")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                // "Install on quit" (FR-UP8): the installer replaces this
                // process; it says bye first.
                #[cfg(desktop)]
                if app
                    .try_state::<updates::PendingInstall>()
                    .is_some_and(|p| p.0.load(std::sync::atomic::Ordering::SeqCst))
                {
                    if let Err(e) = tauri::async_runtime::block_on(updates::download_and_install(
                        app,
                        &state.node,
                    )) {
                        tracing::warn!(error = %e, "update on quit failed");
                    }
                    return;
                }
                tauri::async_runtime::block_on(state.node.shutdown());
            }
        });
}

#[cfg(not(test))]
/// Applies the saved titlebar mode and background, and makes sure the
/// window appears even if the UI never reports `window_ready`.
fn prepare_main_window(window: &tauri::WebviewWindow, state: &AppState, start_hidden: bool) {
    let (mode, bg) = tauri::async_runtime::block_on(async {
        let get = |k: &'static str| async move {
            state
                .node
                .setting(k)
                .await
                .ok()
                .flatten()
                .unwrap_or_default()
        };
        (
            get(nodetalk_core::store::settings::UI_TITLEBAR.name).await,
            get(nodetalk_core::store::settings::UI_WINDOW_BG.name).await,
        )
    });
    let custom = window::resolve_custom(
        window::TitlebarMode::parse(&mode),
        std::env::consts::OS,
        window::current_tiling(),
    );
    window::apply_titlebar(window, custom);
    window::apply_background(window, &bg);
    // The default or restored size may not fit this screen (T-1305).
    #[cfg(desktop)]
    window::fit_to_screen(window);
    // Desktop only: the window starts hidden there; a phone always shows it.
    #[cfg(mobile)]
    let _ = start_hidden;
    #[cfg(desktop)]
    let fallback = window.clone();
    #[cfg(desktop)]
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        if !start_hidden && !fallback.is_visible().unwrap_or(true) {
            tracing::warn!("UI did not report window_ready in time; showing the window");
            let _ = fallback.show();
        }
    });
}

#[cfg(not(test))]
fn context() -> tauri::Context<AppRuntime> {
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(windows)]
    {
        let (args, dir) = window::webview2_overrides(|k| std::env::var(k).ok());
        for w in &mut context.config_mut().app.windows {
            if args.is_some() {
                w.additional_browser_args.clone_from(&args);
            }
            if dir.is_some() {
                w.data_directory.clone_from(&dir);
            }
        }
    }
    context
}

#[cfg(not(test))]
fn setting_bool(state: &AppState, key: &str) -> bool {
    tauri::async_runtime::block_on(state.node.setting(key))
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

/// `<Downloads>/NodeTalk`. On Android that is the public Download folder
/// (written by path; Android 8-9 ask for storage access first, T-1104).
#[cfg(not(test))]
fn downloads_dir(app: &tauri::AppHandle, data_dir: &std::path::Path) -> std::path::PathBuf {
    use tauri::Manager;
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    let base = if cfg!(target_os = "android") {
        let bridge = app.nodetalk_android();
        if let Ok(false) = bridge.ensure_storage_permission() {
            tracing::warn!("storage permission not granted yet; downloads may fail");
        }
        bridge.downloads_dir().ok()
    } else {
        app.path().download_dir().ok()
    };
    base.map_or_else(|| data_dir.join("downloads"), |d| d.join("NodeTalk"))
}

/// Close and minimize go to the tray when configured (FR-N2).
#[cfg(all(not(test), desktop))]
fn on_main_window_event(app: &tauri::AppHandle, event: &tauri::WindowEvent) {
    use nodetalk_core::store::settings as keys;
    use tauri::Manager;
    let Some(flags) = app.try_state::<window::StartupFlags>() else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            if tray::hide_on_close(
                setting_bool(&state, keys::CLOSE_TO_TRAY.name),
                flags.tray_available,
            ) {
                api.prevent_close();
                let _ = main.hide();
            }
        }
        tauri::WindowEvent::Resized(_)
            if main.is_minimized().unwrap_or(false)
                && tray::hide_on_close(
                    setting_bool(&state, keys::MINIMIZE_TO_TRAY.name),
                    flags.tray_available,
                ) =>
        {
            let _ = main.unminimize();
            let _ = main.hide();
        }
        _ => {}
    }
}

/// Keeps the main WebView on the app origin (T-610); links open through
/// the `open_url` command instead.
#[cfg(not(test))]
fn navigation_guard() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let dev = if cfg!(debug_assertions) {
        url::Url::parse("http://localhost:5173/").ok()
    } else {
        None
    };
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(move |_, url| {
            let allowed = external::navigation_allowed(url, dev.as_ref());
            if !allowed {
                tracing::warn!(%url, "blocked navigation");
            }
            allowed
        })
        .build()
}

/// Keeps the non-blocking log writer alive for the app's lifetime.
#[cfg(not(test))]
struct LogGuard(#[allow(dead_code)] Option<nodetalk_core::logging::LogGuard>);
