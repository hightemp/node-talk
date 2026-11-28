//! Android foreground service (T-1103): keeps the process, and so the
//! core, running while NodeTalk is in the background, with a notification
//! that says who is online and what is being transferred. The switch is
//! the `android.foreground_service` setting (on by default).

use crate::i18n::tr;

/// UI setting key (not a core setting: only the shell acts on it).
pub const SETTING: &str = "android.foreground_service";

/// Whether the stored value turns the service on (missing = on).
pub fn enabled(value: Option<&str>) -> bool {
    value != Some("0")
}

/// Title and text of the service notification.
pub fn notice_text(locale: &str, online: u32, transfers: u32) -> (String, String) {
    let peers = if online == 0 {
        tr(locale, "network.nobody_online", &[])
    } else {
        tr(
            locale,
            "network.peers_online",
            &[("count", online.to_string())],
        )
    };
    let text = if transfers == 0 {
        peers
    } else {
        let files = tr(
            locale,
            "service.transfers",
            &[("count", transfers.to_string())],
        );
        format!("{peers} · {files}")
    };
    (tr(locale, "service.title", &[]), text)
}

#[cfg(all(mobile, not(test)))]
pub use imp::*;

#[cfg(all(mobile, not(test)))]
mod imp {
    use super::{SETTING, enabled, notice_text};
    use crate::state::AppState;
    use nodetalk_core::CoreEvent;
    use std::time::Duration;
    use tauri::{AppHandle, Manager, Runtime};
    use tauri_plugin_nodetalk_android::{NodeTalkAndroidExt, ServiceNotice};

    async fn notice(state: &AppState) -> ServiceNotice {
        let locale = crate::i18n::locale(state).await;
        let peers = state.node.peers().await.unwrap_or_default();
        let online = u32::try_from(peers.iter().filter(|p| p.online).count()).unwrap_or(u32::MAX);
        let transfers = state
            .node
            .active_transfers()
            .await
            .map(|t| u32::try_from(t.len()).unwrap_or(u32::MAX))
            .unwrap_or(0);
        let (title, text) = notice_text(locale, online, transfers);
        ServiceNotice {
            title,
            text,
            channel: crate::i18n::tr(locale, "service.channel", &[]),
        }
    }

    /// Starts or stops the service to match the setting.
    pub async fn apply<R: Runtime>(app: &AppHandle<R>, state: &AppState) {
        let on = enabled(state.node.setting(SETTING).await.ok().flatten().as_deref());
        let bridge = app.nodetalk_android();
        let result = if on {
            bridge.start_service(&notice(state).await)
        } else {
            bridge.stop_service()
        };
        if let Err(e) = result {
            tracing::warn!(error = %e, on, "foreground service");
        }
    }

    /// Applies the setting now and keeps the notification current.
    pub fn spawn<R: Runtime>(app: AppHandle<R>, state: &AppState) {
        let mut rx = state.node.subscribe();
        tauri::async_runtime::spawn(async move {
            // Spawned during setup, before the state is managed: wait for it.
            for _ in 0..100 {
                if let Some(state) = app.try_state::<AppState>() {
                    apply(&app, &state).await;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let mut last = None;
            loop {
                match rx.recv().await {
                    Ok(CoreEvent::PeerUpdated { .. } | CoreEvent::TransferUpdated { .. })
                    | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Ok(_) => continue,
                    Err(_) => break,
                }
                // Progress events come in bursts: settle, then update once.
                tokio::time::sleep(Duration::from_secs(1)).await;
                while rx.try_recv().is_ok() {}
                let Some(state) = app.try_state::<AppState>() else {
                    continue;
                };
                let on = enabled(state.node.setting(SETTING).await.ok().flatten().as_deref());
                if !on {
                    continue;
                }
                let n = notice(&state).await;
                if last.as_ref() != Some(&n) {
                    if let Err(e) = app.nodetalk_android().start_service(&n) {
                        tracing::debug!(error = %e, "service notification not updated");
                    }
                    last = Some(n);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_on_unless_turned_off() {
        assert!(enabled(None));
        assert!(enabled(Some("1")));
        assert!(!enabled(Some("0")));
    }

    #[test]
    fn the_notice_counts_peers_and_transfers() {
        assert_eq!(
            notice_text("en", 0, 0),
            (
                "NodeTalk is running".to_owned(),
                "Nobody online yet".to_owned()
            )
        );
        assert_eq!(notice_text("en", 1, 0).1, "1 peer online");
        assert_eq!(
            notice_text("en", 2, 1).1,
            "2 peers online · 1 active transfer"
        );
        assert_eq!(
            notice_text("ru", 5, 3).1,
            "5 пиров в сети · 3 активные передачи"
        );
    }
}
