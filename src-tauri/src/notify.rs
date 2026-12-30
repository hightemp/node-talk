//! Notifications (T-607, FR-N3; Android: T-1107): which core events
//! notify, with what text. `notice_for` and `android_notice` are pure and
//! unit-tested; delivery is thin. Desktop uses tauri-plugin-notification,
//! Android our plugin (channels, one conversation per peer, inline reply
//! and "Mark read" that come back as [`NoticeAction`]s).

use crate::i18n::tr;
use nodetalk_core::CoreEvent;
use nodetalk_core::model::{Direction, MessageKind, MessageStatus, TransferState};
use nodetalk_core::peers::TrustReason;
use nodetalk_core::shares::ops::ShareOp;
use tauri_plugin_nodetalk_android::{AndroidNotice, NoticeAction};

/// Notification preferences and window state at the time of the event.
#[derive(Debug, Clone, Default)]
pub struct NoticeContext {
    pub enabled: bool,
    pub dnd: bool,
    pub preview: bool,
    pub window_focused: bool,
    pub when_focused: bool,
}

/// What a notice is about: picks the Android channel and actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Message,
    File,
    Peer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub title: String,
    pub body: String,
    /// Peer the notice is about (mute check, click-to-open).
    pub peer_id: Option<String>,
    /// The message itself, for "Mark read" up to it.
    pub msg_id: Option<String>,
}

/// The Android form of a notice, with translated labels.
#[cfg_attr(desktop, allow(dead_code))]
pub fn android_notice(notice: &Notice, trust_peer: &str, locale: &str) -> AndroidNotice {
    let kind = match notice.kind {
        NoticeKind::Message => "message",
        NoticeKind::File => "file",
        NoticeKind::Peer => "peer",
    };
    AndroidNotice {
        kind: kind.into(),
        // Trust prompts are not muted (no peer_id) but still group by peer.
        peer_id: notice
            .peer_id
            .clone()
            .unwrap_or_else(|| trust_peer.to_owned()),
        title: notice.title.clone(),
        body: notice.body.clone(),
        msg_id: notice.msg_id.clone(),
        hidden: tr(locale, "notify.new_message", &[]),
        messages_channel: tr(locale, "notify.channel_messages", &[]),
        files_channel: tr(locale, "notify.channel_files", &[]),
        reply: tr(locale, "notify.reply", &[]),
        reply_hint: tr(locale, "notify.reply_hint", &[]),
        mark_read: tr(locale, "notify.mark_read", &[]),
        you: tr(locale, "notify.you", &[]),
    }
}

/// Ask the UI to open a chat (a notification was tapped).
#[derive(Debug, Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct OpenChat {
    pub peer_id: String,
}

/// Carries out a notification action against the core.
#[cfg_attr(desktop, allow(dead_code))]
pub async fn run_action(
    node: &nodetalk_core::api::NodeTalk,
    action: &NoticeAction,
) -> Result<(), nodetalk_core::api::ApiError> {
    match action {
        NoticeAction::Reply {
            peer_id,
            text,
            msg_id,
        } => {
            node.send_text(peer_id, text).await?;
            // Answering means it was read.
            if let Some(m) = msg_id {
                node.mark_read(peer_id, m).await?;
            }
        }
        NoticeAction::Read {
            peer_id,
            msg_id: Some(m),
        } => node.mark_read(peer_id, m).await?,
        NoticeAction::InstallFailed { text } => {
            tracing::warn!(
                reason = text.as_deref().unwrap_or(""),
                "update package refused"
            );
        }
        NoticeAction::Read { msg_id: None, .. } | NoticeAction::Open { .. } => {}
    }
    Ok(())
}

/// The peer whose conversation notification should go: their messages
/// were read here or on another device of ours.
#[cfg_attr(desktop, allow(dead_code))]
pub fn read_peer(event: &CoreEvent) -> Option<&str> {
    match event {
        CoreEvent::MessageUpserted { message }
            if message.direction == Direction::Incoming
                && message.status == MessageStatus::Read =>
        {
            Some(&message.peer_id)
        }
        _ => None,
    }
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

/// Whether `event` could notify at all, before reading the settings and
/// peers (T-1616): transfer progress, message status changes and the like
/// cannot, and arrive many times a second.
pub fn may_notify(event: &CoreEvent) -> bool {
    let open = NoticeContext {
        enabled: true,
        when_focused: true,
        ..NoticeContext::default()
    };
    notice_for(event, &open, "en", |_| String::new(), |_| false).is_some()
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
                kind: NoticeKind::Message,
                title: peer_name(&message.peer_id),
                body: if ctx.preview {
                    preview(&message.body)
                } else {
                    tr(locale, "notify.new_message", &[])
                },
                peer_id: Some(message.peer_id.clone()),
                msg_id: Some(message.id.clone()),
            }
        }
        // Share transfers (FR-SH5) live in Transfers; writes to our shares
        // notify through ShareActivity.
        CoreEvent::TransferUpdated { transfer } if transfer.share_id.is_some() => return None,
        CoreEvent::TransferUpdated { transfer } if transfer.direction == Direction::Incoming => {
            match transfer.state {
                TransferState::Pending => Notice {
                    kind: NoticeKind::File,
                    msg_id: None,
                    title: peer_name(&transfer.peer_id),
                    body: tr(
                        locale,
                        "notify.file_offer",
                        &[("name", transfer.file_name.clone())],
                    ),
                    peer_id: Some(transfer.peer_id.clone()),
                },
                TransferState::Done => Notice {
                    kind: NoticeKind::File,
                    msg_id: None,
                    title: tr(locale, "notify.file_received", &[]),
                    body: transfer.file_name.clone(),
                    peer_id: Some(transfer.peer_id.clone()),
                },
                TransferState::Failed => Notice {
                    kind: NoticeKind::File,
                    msg_id: None,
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
                kind: NoticeKind::File,
                title: tr(locale, "notify.file_failed", &[]),
                body: transfer.file_name.clone(),
                peer_id: Some(transfer.peer_id.clone()),
                msg_id: None,
            }
        }
        // FR-SH8: a peer changed files in one of our shares.
        CoreEvent::ShareActivity {
            peer_id,
            op,
            share,
            path,
            to,
        } if op.writes() => {
            let mut params = vec![("share", share.clone()), ("path", path.clone())];
            let key = match op {
                ShareOp::Mkdir => "notify.share_mkdir",
                ShareOp::Upload => "notify.share_upload",
                ShareOp::Rename => {
                    params.push(("to", to.clone().unwrap_or_default()));
                    "notify.share_rename"
                }
                _ => "notify.share_delete",
            };
            Notice {
                kind: NoticeKind::File,
                title: peer_name(peer_id),
                body: tr(locale, key, &params),
                peer_id: Some(peer_id.clone()),
                msg_id: None,
            }
        }
        CoreEvent::TrustRequested { peer, reason } => Notice {
            kind: NoticeKind::Peer,
            msg_id: None,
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

/// A tap on a notification that arrived before the UI listened.
static PENDING_OPEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The chat a notification tap asked for, once (UI start-up).
#[tauri::command]
#[specta::specta]
pub fn take_open_chat() -> Option<String> {
    PENDING_OPEN.lock().ok().and_then(|mut p| p.take())
}

#[cfg(not(test))]
pub fn spawn(app: tauri::AppHandle<crate::AppRuntime>, state: &crate::state::AppState) {
    use crate::state::AppState;
    use nodetalk_core::store::settings as keys;
    use tauri::Manager;

    #[cfg(mobile)]
    listen_actions(&app);
    let mut rx = state.node.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let event = match rx.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(missed = n, "notifications fell behind the core's events");
                    continue;
                }
                Err(_) => break,
            };
            #[cfg(mobile)]
            if let Some(peer) = read_peer(&event) {
                use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
                let _ = app.nodetalk_android().cancel_peer(peer);
            }
            if !may_notify(&event) {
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
            let ctx = NoticeContext {
                enabled: flag(keys::NOTIFICATIONS_ENABLED.name, true).await,
                dnd: flag(keys::NOTIFICATIONS_DND.name, false).await,
                preview: flag(keys::NOTIFICATIONS_PREVIEW.name, true).await,
                when_focused: flag(keys::NOTIFICATIONS_WHEN_FOCUSED.name, false).await,
                window_focused: focused(&app),
            };
            let peers = state.node.peers().await.unwrap_or_default();
            let name = |id: &str| {
                peers
                    .iter()
                    .find(|p| p.peer.id == id)
                    .map_or_else(|| "NodeTalk".to_owned(), |p| p.peer.shown_name().to_owned())
            };
            let muted = |id: &str| peers.iter().any(|p| p.peer.id == id && p.peer.muted);
            let loc = crate::i18n::locale(&state).await;
            if let Some(notice) = notice_for(&event, &ctx, loc, name, muted) {
                let trust_peer = match &event {
                    CoreEvent::TrustRequested { peer, .. } => peer.peer.id.as_str(),
                    _ => "",
                };
                deliver(&app, &notice, trust_peer, loc);
            }
        }
    });
}

/// Whether the user is looking at the app right now.
#[cfg(not(test))]
fn focused(app: &tauri::AppHandle<crate::AppRuntime>) -> bool {
    #[cfg(mobile)]
    {
        use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
        app.nodetalk_android().app_foreground().unwrap_or(false)
    }
    #[cfg(desktop)]
    {
        use tauri::Manager;
        app.get_webview_window("main")
            .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
    }
}

#[cfg(not(test))]
fn deliver(
    app: &tauri::AppHandle<crate::AppRuntime>,
    notice: &Notice,
    trust_peer: &str,
    locale: &str,
) {
    #[cfg(mobile)]
    let shown = {
        use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
        app.nodetalk_android()
            .notify(&android_notice(notice, trust_peer, locale))
            .map_err(|e| e.to_string())
    };
    #[cfg(desktop)]
    let shown = {
        use tauri_plugin_notification::NotificationExt;
        let _ = (trust_peer, locale);
        app.notification()
            .builder()
            .title(notice.title.clone())
            .body(notice.body.clone())
            .show()
            .map_err(|e| e.to_string())
    };
    if let Err(e) = shown {
        tracing::debug!(error = %e, "notification not shown");
    }
}

/// Reply / Mark read / tap from Android notifications.
#[cfg(all(mobile, not(test)))]
fn listen_actions(app: &tauri::AppHandle<crate::AppRuntime>) {
    use tauri::Manager;
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    use tauri_specta::Event;
    let handle = app.clone();
    let result = app.nodetalk_android().on_notice_action(move |action| {
        let handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            if let NoticeAction::Open { peer_id } = &action {
                if !peer_id.is_empty() {
                    if let Ok(mut p) = PENDING_OPEN.lock() {
                        *p = Some(peer_id.clone());
                    }
                    let _ = OpenChat {
                        peer_id: peer_id.clone(),
                    }
                    .emit(&handle);
                }
                return;
            }
            let Some(state) = handle.try_state::<crate::state::AppState>() else {
                return;
            };
            if let Err(e) = run_action(&state.node, &action).await {
                tracing::warn!(error = %e, "notification action failed");
            }
        });
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "notification actions unavailable");
    }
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
    fn android_notices_carry_kind_message_and_labels() {
        let n = notice(&incoming("hi"), &on()).unwrap();
        let a = android_notice(&n, "", "ru");
        assert_eq!((a.kind.as_str(), a.peer_id.as_str()), ("message", "p"));
        assert_eq!(a.msg_id, n.msg_id);
        assert!(a.msg_id.is_some(), "Mark read needs the message");
        assert_eq!(
            (a.reply.as_str(), a.mark_read.as_str()),
            ("Ответить", "Прочитано")
        );
        assert_eq!(a.hidden, "Новое сообщение");
        let trust = Notice {
            kind: NoticeKind::Peer,
            title: "t".into(),
            body: "b".into(),
            peer_id: None,
            msg_id: None,
        };
        let a = android_notice(&trust, "bob", "en");
        assert_eq!((a.kind.as_str(), a.peer_id.as_str()), ("peer", "bob"));
    }

    #[test]
    fn reading_a_peer_clears_its_notification() {
        let read = |direction, status| CoreEvent::MessageUpserted {
            message: Message {
                peer_id: "p".into(),
                direction,
                status,
                ..Message::default()
            },
        };
        assert_eq!(
            read_peer(&read(Direction::Incoming, MessageStatus::Read)),
            Some("p")
        );
        assert_eq!(
            read_peer(&read(Direction::Incoming, MessageStatus::Delivered)),
            None
        );
        assert_eq!(
            read_peer(&read(Direction::Outgoing, MessageStatus::Read)),
            None
        );
    }

    #[tokio::test]
    async fn notification_actions_reach_the_core() {
        use nodetalk_core::CorePaths;
        use nodetalk_core::api::{NodeTalk, NodeTalkConfig};
        let dir = std::env::temp_dir().join(format!("nt-notify-{}", std::process::id()));
        let node = NodeTalk::start(NodeTalkConfig {
            listen: Some("127.0.0.1:0".parse().unwrap()),
            lan_discovery: false,
            ..NodeTalkConfig::new(CorePaths::new(dir.join("d"), dir.join("dl")))
        })
        .await
        .unwrap();
        let open = NoticeAction::Open {
            peer_id: "p".into(),
        };
        assert!(run_action(&node, &open).await.is_ok(), "the UI opens chats");
        let read = NoticeAction::Read {
            peer_id: "p".into(),
            msg_id: None,
        };
        assert!(run_action(&node, &read).await.is_ok());
        let reply = NoticeAction::Reply {
            peer_id: "stranger".into(),
            text: "hi".into(),
            msg_id: None,
        };
        assert!(
            run_action(&node, &reply).await.is_err(),
            "replies go through send_text and its trust check"
        );
        node.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_events_that_can_notify_reach_the_database() {
        // T-1616: progress and status changes are filtered out cheaply.
        let t = |state| CoreEvent::TransferUpdated {
            transfer: Transfer {
                direction: Direction::Incoming,
                state,
                ..Transfer::default()
            },
        };
        assert!(!may_notify(&t(TransferState::Active)));
        assert!(may_notify(&t(TransferState::Pending)));
        assert!(may_notify(&incoming("hi")));
        let read = CoreEvent::MessageUpserted {
            message: Message {
                direction: Direction::Outgoing,
                status: MessageStatus::Read,
                ..Message::default()
            },
        };
        assert!(!may_notify(&read));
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

    #[test]
    fn share_transfers_do_not_notify_like_chat_files() {
        for state in [
            TransferState::Pending,
            TransferState::Done,
            TransferState::Failed,
        ] {
            for direction in [Direction::Incoming, Direction::Outgoing] {
                let e = CoreEvent::TransferUpdated {
                    transfer: Transfer {
                        peer_id: "p".into(),
                        direction,
                        state,
                        file_name: "a.txt".into(),
                        share_id: Some("s".into()),
                        ..Transfer::default()
                    },
                };
                assert!(notice(&e, &on()).is_none(), "{direction:?} {state:?}");
            }
        }
    }

    #[test]
    fn writes_in_our_shares_notify_with_peer_and_path() {
        let act = |op, peer: &str, to: Option<&str>| CoreEvent::ShareActivity {
            peer_id: peer.into(),
            op,
            share: "Docs".into(),
            path: "a/b.txt".into(),
            to: to.map(str::to_owned),
        };
        let n = notice(&act(ShareOp::Delete, "p", None), &on()).unwrap();
        assert_eq!(n.kind, NoticeKind::File);
        assert_eq!(
            (n.title.as_str(), n.body.as_str()),
            ("Alice", "Deleted a/b.txt in Docs")
        );
        assert_eq!(n.peer_id.as_deref(), Some("p"));
        let n = notice(&act(ShareOp::Rename, "p", Some("c.txt")), &on()).unwrap();
        assert_eq!(n.body, "Renamed a/b.txt to c.txt in Docs");
        let n = notice(&act(ShareOp::Mkdir, "p", None), &on()).unwrap();
        assert_eq!(n.body, "Created folder a/b.txt in Docs");
        let n = notice(&act(ShareOp::Upload, "p", None), &on()).unwrap();
        assert_eq!(n.body, "Uploaded a/b.txt to Docs");
        assert!(
            notice(&act(ShareOp::Download, "p", None), &on()).is_none(),
            "downloads are only logged"
        );
        assert!(
            notice(&act(ShareOp::Browse, "p", None), &on()).is_none(),
            "browsing is only logged"
        );
        assert!(notice(&act(ShareOp::Delete, "muted", None), &on()).is_none());
    }
}
