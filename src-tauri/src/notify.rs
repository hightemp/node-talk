//! Desktop notifications (T-607, FR-N3): which core events notify, with
//! what text. `notice_for` is pure and unit-tested; delivery is thin.

use crate::i18n::tr;
use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Direction, MessageKind, MessageStatus, TransferState};
use nodetalk_core::peers::TrustReason;

/// Notification preferences and window state at the time of the event.
#[derive(Debug, Clone, Default)]
pub struct NoticeContext {
    pub enabled: bool,
    pub dnd: bool,
    pub preview: bool,
    pub window_focused: bool,
    pub when_focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    /// Peer the notice is about (mute check, future click-to-open).
    pub peer_id: Option<String>,
}

const PREVIEW_MAX: usize = 120;

fn preview(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > PREVIEW_MAX {
        format!("{}…", flat.chars().take(PREVIEW_MAX).collect::<String>())
    } else {
        flat
    }
}

/// Decides whether `event` deserves a notification. `peer_name` resolves a
/// display name and `muted` tells whether the peer is muted.
pub fn notice_for(
    event: &CoreEvent,
    ctx: &NoticeContext,
    locale: &str,
    peer_name: impl Fn(&str) -> String,
    muted: impl Fn(&str) -> bool,
) -> Option<Notice> {
    if !ctx.enabled || ctx.dnd || (ctx.window_focused && !ctx.when_focused) {
        return None;
    }
    let notice = match event {
        CoreEvent::MessageUpserted { message }
            if message.direction == Direction::Incoming
                && message.kind == MessageKind::Text
                && message.status == MessageStatus::Delivered
                && message.deleted_at.is_none() =>
        {
            Notice {
                title: peer_name(&message.peer_id),
                body: if ctx.preview {
                    preview(&message.body)
                } else {
                    tr(locale, "notify.new_message", &[])
                },
                peer_id: Some(message.peer_id.clone()),
            }
        }
        CoreEvent::TransferUpdated { transfer } if transfer.direction == Direction::Incoming => {
            match transfer.state {
                TransferState::Pending => Notice {
                    title: peer_name(&transfer.peer_id),
                    body: tr(
                        locale,
                        "notify.file_offer",
                        &[("name", transfer.file_name.clone())],
                    ),
                    peer_id: Some(transfer.peer_id.clone()),
                },
                TransferState::Done => Notice {
                    title: tr(locale, "notify.file_received", &[]),
                    body: transfer.file_name.clone(),
                    peer_id: Some(transfer.peer_id.clone()),
                },
                TransferState::Failed => Notice {
                    title: tr(locale, "notify.file_failed", &[]),
                    body: transfer.file_name.clone(),
                    peer_id: Some(transfer.peer_id.clone()),
                },
                _ => return None,
            }
        }
        CoreEvent::TransferUpdated { transfer }
            if transfer.direction == Direction::Outgoing
                && transfer.state == TransferState::Failed =>
        {
            Notice {
                title: tr(locale, "notify.file_failed", &[]),
                body: transfer.file_name.clone(),
                peer_id: Some(transfer.peer_id.clone()),
            }
        }
        CoreEvent::TrustRequested { peer, reason } => Notice {
            title: match reason {
                TrustReason::New => tr(locale, "notify.new_peer", &[]),
                TrustReason::KeyChanged => tr(locale, "notify.key_changed", &[]),
                TrustReason::Upgraded => tr(locale, "notify.peer_upgraded", &[]),
            },
            body: tr(
                locale,
                "notify.wants_to_connect",
                &[("name", peer.peer.shown_name().to_owned())],
            ),
            // Trust prompts are never muted: they are security relevant.
            peer_id: None,
        },
        _ => return None,
    };
    match &notice.peer_id {
        Some(id) if muted(id) => None,
        _ => Some(notice),
    }
}

#[cfg(all(desktop, not(test)))]
pub fn spawn(app: tauri::AppHandle, state: &crate::state::AppState) {
    use crate::state::AppState;
    use nodetalk_core::store::settings as keys;
    use tauri::Manager;
    use tauri_plugin_notification::NotificationExt;

    let mut rx = state.node.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let event = match rx.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            if !matches!(
                event,
                CoreEvent::MessageUpserted { .. }
                    | CoreEvent::TransferUpdated { .. }
                    | CoreEvent::TrustRequested { .. }
            ) {
                continue;
            }
            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            let flag = |k: &'static str, default: bool| {
                let node = &state.node;
                async move {
                    node.setting(k)
                        .await
                        .ok()
                        .flatten()
                        .map_or(default, |v| v == "1")
                }
            };
            let window_focused = app.get_webview_window("main").is_some_and(|w| {
                w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false)
            });
            let ctx = NoticeContext {
                enabled: flag(keys::NOTIFICATIONS_ENABLED.name, true).await,
                dnd: flag(keys::NOTIFICATIONS_DND.name, false).await,
                preview: flag(keys::NOTIFICATIONS_PREVIEW.name, true).await,
                when_focused: flag(keys::NOTIFICATIONS_WHEN_FOCUSED.name, false).await,
                window_focused,
            };
            let peers = state.node.peers().await.unwrap_or_default();
            let name = |id: &str| {
                peers
                    .iter()
                    .find(|p| p.peer.id == id)
                    .map_or_else(|| "NodeTalk".to_owned(), |p| p.peer.shown_name().to_owned())
            };
            let muted = |id: &str| peers.iter().any(|p| p.peer.id == id && p.peer.muted);
            let loc = crate::tray::locale(&state).await;
            if let Some(notice) = notice_for(&event, &ctx, loc, name, muted)
                && let Err(e) = app
                    .notification()
                    .builder()
                    .title(notice.title)
                    .body(notice.body)
                    .show()
            {
                tracing::debug!(error = %e, "notification not shown");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodetalk_core::model::{Message, Peer, Transfer};
    use nodetalk_core::peers::PeerView;

    fn on() -> NoticeContext {
        NoticeContext {
            enabled: true,
            preview: true,
            ..NoticeContext::default()
        }
    }

    fn incoming(body: &str) -> CoreEvent {
        CoreEvent::MessageUpserted {
            message: Message {
                peer_id: "p".into(),
                direction: Direction::Incoming,
                status: MessageStatus::Delivered,
                body: body.into(),
                ..Message::default()
            },
        }
    }

    fn notice(event: &CoreEvent, ctx: &NoticeContext) -> Option<Notice> {
        notice_for(event, ctx, "en", |_| "Alice".to_owned(), |id| id == "muted")
    }

    #[test]
    fn new_messages_notify_with_a_flattened_preview() {
        let n = notice(&incoming("hi\nthere"), &on()).unwrap();
        assert_eq!((n.title.as_str(), n.body.as_str()), ("Alice", "hi there"));
        let long = notice(&incoming(&"x".repeat(500)), &on()).unwrap();
        assert_eq!(long.body.chars().count(), PREVIEW_MAX + 1);
        let private = notice(
            &incoming("secret"),
            &NoticeContext {
                preview: false,
                ..on()
            },
        )
        .unwrap();
        assert_eq!(private.body, "New message");
    }

    #[test]
    fn suppressed_when_disabled_dnd_focused_or_muted() {
        assert!(
            notice(
                &incoming("x"),
                &NoticeContext {
                    enabled: false,
                    ..on()
                }
            )
            .is_none()
        );
        assert!(notice(&incoming("x"), &NoticeContext { dnd: true, ..on() }).is_none());
        assert!(
            notice(
                &incoming("x"),
                &NoticeContext {
                    window_focused: true,
                    ..on()
                }
            )
            .is_none()
        );
        assert!(
            notice(
                &incoming("x"),
                &NoticeContext {
                    window_focused: true,
                    when_focused: true,
                    ..on()
                }
            )
            .is_some()
        );
        let CoreEvent::MessageUpserted { mut message } = incoming("x") else {
            unreachable!()
        };
        message.peer_id = "muted".into();
        assert!(notice(&CoreEvent::MessageUpserted { message }, &on()).is_none());
    }

    #[test]
    fn only_fresh_incoming_texts_notify() {
        let mut m = Message {
            direction: Direction::Incoming,
            status: MessageStatus::Read,
            ..Message::default()
        };
        assert!(
            notice(&CoreEvent::MessageUpserted { message: m.clone() }, &on()).is_none(),
            "read update"
        );
        m.status = MessageStatus::Delivered;
        m.kind = MessageKind::File;
        assert!(
            notice(&CoreEvent::MessageUpserted { message: m.clone() }, &on()).is_none(),
            "file items notify via the transfer"
        );
        m.kind = MessageKind::Text;
        m.direction = Direction::Outgoing;
        assert!(
            notice(&CoreEvent::MessageUpserted { message: m }, &on()).is_none(),
            "own messages"
        );
    }

    #[test]
    fn transfers_and_trust_requests() {
        let t = |direction, state| CoreEvent::TransferUpdated {
            transfer: Transfer {
                peer_id: "p".into(),
                direction,
                state,
                file_name: "a.pdf".into(),
                ..Transfer::default()
            },
        };
        assert_eq!(
            notice(&t(Direction::Incoming, TransferState::Pending), &on())
                .unwrap()
                .body,
            "Wants to send you a.pdf"
        );
        assert_eq!(
            notice(&t(Direction::Incoming, TransferState::Done), &on())
                .unwrap()
                .title,
            "File received"
        );
        assert!(
            notice(&t(Direction::Incoming, TransferState::Active), &on()).is_none(),
            "progress never notifies"
        );
        assert!(notice(&t(Direction::Outgoing, TransferState::Done), &on()).is_none());
        assert!(notice(&t(Direction::Outgoing, TransferState::Failed), &on()).is_some());
        let trust = CoreEvent::TrustRequested {
            peer: PeerView {
                peer: Peer {
                    id: "muted".into(),
                    nickname: "Bob".into(),
                    ..Peer::default()
                },
                online: true,
                connected: true,
                encrypted: false,
                downgrade_rejected: false,
                outdated: false,
                shared_caps: Vec::new(),
            },
            reason: TrustReason::KeyChanged,
        };
        let n = notice(&trust, &on()).unwrap();
        assert_eq!(
            (n.title.as_str(), n.body.as_str()),
            ("Peer identity changed", "Bob wants to connect")
        );
    }
}
