//! Chat service (T-509, PRD §5.3): text messages, delivery and read
//! states, typing indicator and the offline queue. Wire format is v1
//! (`text`, `text_ack`, `typing`), so it works with 0.1.x peers.

use crate::clock::SharedClock;
use crate::events::{EventKind, EventLog};
use crate::model::{
    Direction, EventLevel, Message, MessageFormat, MessageKind, MessageStatus, Trust,
};
use crate::net::SessionSender;
use crate::peers::{Inbound, InboundEvent, PeerManager, SessionRegistry};
use crate::proto::v1::{Message as Wire, TextAckStatus};
use crate::proto::v2::caps;
use crate::store::{Store, StoreError, repo, settings};
use crate::{Core, CoreEvent};
use std::collections::HashMap;
use tokio::sync::{mpsc, oneshot};

/// Longest text message, in characters. Even fully `\u`-escaped JSON stays
/// far below the 1 MiB v1 frame limit.
pub const MAX_TEXT_CHARS: usize = 16_000;

/// Re-send `typing:true` at most this often while the user keeps typing.
pub const TYPING_RESEND_SECS: i64 = 3;

#[derive(Debug, thiserror::Error)]
pub enum ChatError {
    #[error("peer {0} is not trusted")]
    NotTrusted(String),
    /// The peer runs only protocol v1 and v1 compatibility is off (FR-X3).
    #[error("peer {0} runs an outdated NodeTalk and v1 compatibility is off")]
    Outdated(String),
    #[error("message is empty")]
    Empty,
    #[error("message is too long: {0} characters")]
    TooLong(usize),
    #[error("not found: {0}")]
    NotFound(String),
    /// `reply_to` names no message of this chat.
    #[error("cannot reply to {0}: no such message in this chat")]
    BadReply(String),
    /// Only your own, not deleted text messages can be edited or deleted
    /// for everyone.
    #[error("message {0} cannot be changed")]
    NotChangeable(String),
    #[error("not a usable reaction")]
    BadEmoji,
    /// The change must reach the peer now: it needs a live encrypted
    /// session with the capability (`edit` / `delete`).
    #[error("{peer} cannot receive this change now (needs NodeTalk 1.0 online)")]
    Unsupported { peer: String },
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("chat service stopped")]
    Stopped,
}

/// Largest reaction emoji (bytes, docs/PROTOCOL.md §14.4).
pub const MAX_EMOJI_BYTES: usize = 64;
/// Different reactions one author may put on one message.
const MAX_REACTIONS_PER_AUTHOR: usize = 20;
/// `author` of your own reactions.
pub const SELF_AUTHOR: &str = "self";

/// A usable reaction: one short, non-blank emoji-like string.
fn valid_emoji(emoji: &str) -> bool {
    !emoji.trim().is_empty()
        && emoji.len() <= MAX_EMOJI_BYTES
        && !emoji.chars().any(char::is_control)
}

/// Longest quote in a v1 reply line (characters).
const QUOTE_CHARS: usize = 120;

/// Reply for a peer without the `reply` cap (FR-C6): a one-line
/// `> author: text` quote above the answer, as 0.1.x users would type it.
pub fn quote_reply(author: &str, original: &str, text: &str) -> String {
    let flat = original.split_whitespace().collect::<Vec<_>>().join(" ");
    let quote = if flat.chars().count() > QUOTE_CHARS {
        let cut: String = flat.chars().take(QUOTE_CHARS - 3).collect();
        format!("{cut}…")
    } else {
        flat
    };
    format!("> {author}: {quote}\n{text}")
}

/// Applies an acknowledgement; states only move forward.
pub fn advance_status(current: MessageStatus, ack: TextAckStatus) -> Option<MessageStatus> {
    let next = match ack {
        TextAckStatus::Delivered => MessageStatus::Delivered,
        TextAckStatus::Read => MessageStatus::Read,
        TextAckStatus::Unknown => return None,
    };
    let rank = |s: MessageStatus| match s {
        MessageStatus::Failed => -1,
        MessageStatus::Queued | MessageStatus::Sending => 0,
        MessageStatus::Sent => 1,
        MessageStatus::Delivered => 2,
        MessageStatus::Read => 3,
    };
    (rank(next) > rank(current)).then_some(next)
}

/// Decides which typing updates go on the wire.
#[derive(Debug, Default)]
pub struct TypingDebouncer {
    last: HashMap<String, (bool, i64)>,
}

impl TypingDebouncer {
    pub fn should_send(&mut self, peer_id: &str, active: bool, now: i64) -> bool {
        let send = match self.last.get(peer_id) {
            None => active,
            Some(&(was, at)) => {
                if active {
                    !was || now - at >= TYPING_RESEND_SECS
                } else {
                    was
                }
            }
        };
        if send {
            self.last.insert(peer_id.to_owned(), (active, now));
        }
        send
    }
}

type Reply<T> = oneshot::Sender<Result<T, ChatError>>;

enum Cmd {
    SendText {
        peer_id: String,
        body: String,
        reply_to: Option<String>,
        reply: Reply<Message>,
    },
    MarkRead {
        peer_id: String,
        msg_id: String,
        reply: Reply<()>,
    },
    Typing {
        peer_id: String,
        active: bool,
        reply: Reply<()>,
    },
    CancelQueued {
        msg_id: String,
        reply: Reply<bool>,
    },
    Edit {
        msg_id: String,
        body: String,
        reply: Reply<Message>,
    },
    Delete {
        msg_id: String,
        everyone: bool,
        reply: Reply<()>,
    },
    React {
        msg_id: String,
        emoji: String,
        add: bool,
        reply: Reply<Message>,
    },
    /// Internal: send the batched `read_upto` of a peer (T-910).
    FlushRead {
        peer_id: String,
    },
}

#[derive(Debug, Clone)]
pub struct ChatService {
    cmd: mpsc::Sender<Cmd>,
}

impl ChatService {
    /// Starts the service. Outgoing messages left in `Sending` by a crash
    /// are moved back to the queue.
    pub async fn start(
        core: Core,
        store: Store,
        peers: PeerManager,
        clock: SharedClock,
        inbound: mpsc::Receiver<Inbound>,
    ) -> Result<Self, ChatError> {
        store
            .call(|c| {
                c.execute(
                    "UPDATE messages SET status=?1 WHERE status=?2 AND direction=?3 AND kind=?4",
                    rusqlite::params![
                        MessageStatus::Queued,
                        MessageStatus::Sending,
                        Direction::Outgoing,
                        MessageKind::Text
                    ],
                )?;
                Ok(())
            })
            .await?;
        let (cmd, cmd_rx) = mpsc::channel(64);
        let actor = Actor {
            sessions: peers.registry(),
            cmd: cmd.clone(),
            pending_read: HashMap::new(),
            cancel: core.cancellation(),
            events: EventLog::new(core.clone(), store.clone(), clock.clone()),
            core,
            store,
            clock,
            typing: TypingDebouncer::default(),
        };
        tokio::spawn(actor.run(cmd_rx, inbound));
        Ok(Self { cmd })
    }

    async fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Cmd) -> Result<T, ChatError> {
        let (tx, rx) = oneshot::channel();
        self.cmd
            .send(make(tx))
            .await
            .map_err(|_| ChatError::Stopped)?;
        rx.await.map_err(|_| ChatError::Stopped)?
    }

    /// Sends now if the peer is connected, otherwise queues (FR-C5).
    pub async fn send_text(&self, peer_id: &str, body: &str) -> Result<Message, ChatError> {
        self.send_reply(peer_id, body, None).await
    }

    /// Like [`Self::send_text`], answering `reply_to` (T-905): a v2 peer
    /// with the `reply` cap gets the reference, others a quote line.
    pub async fn send_reply(
        &self,
        peer_id: &str,
        body: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, ChatError> {
        self.ask(|reply| Cmd::SendText {
            peer_id: peer_id.to_owned(),
            body: body.to_owned(),
            reply_to: reply_to.map(str::to_owned),
            reply,
        })
        .await
    }

    /// Marks an incoming message read and, if enabled, tells the sender.
    pub async fn mark_read(&self, peer_id: &str, msg_id: &str) -> Result<(), ChatError> {
        self.ask(|reply| Cmd::MarkRead {
            peer_id: peer_id.to_owned(),
            msg_id: msg_id.to_owned(),
            reply,
        })
        .await
    }

    pub async fn set_typing(&self, peer_id: &str, active: bool) -> Result<(), ChatError> {
        self.ask(|reply| Cmd::Typing {
            peer_id: peer_id.to_owned(),
            active,
            reply,
        })
        .await
    }

    /// Removes a still-queued message. Returns whether it was removed.
    pub async fn cancel_queued(&self, msg_id: &str) -> Result<bool, ChatError> {
        self.ask(|reply| Cmd::CancelQueued {
            msg_id: msg_id.to_owned(),
            reply,
        })
        .await
    }

    /// Edits your own text message (T-906). A queued one changes locally;
    /// a sent one needs a live session with the `edit` cap.
    pub async fn edit(&self, msg_id: &str, body: &str) -> Result<Message, ChatError> {
        self.ask(|reply| Cmd::Edit {
            msg_id: msg_id.to_owned(),
            body: body.to_owned(),
            reply,
        })
        .await
    }

    /// Adds or removes your reaction (T-907); needs a live session with
    /// the `react` cap.
    pub async fn react(&self, msg_id: &str, emoji: &str, add: bool) -> Result<Message, ChatError> {
        self.ask(|reply| Cmd::React {
            msg_id: msg_id.to_owned(),
            emoji: emoji.to_owned(),
            add,
            reply,
        })
        .await
    }

    /// Deletes for this device, or for everyone (own messages; a sent one
    /// needs a live session with the `delete` cap).
    pub async fn delete(&self, msg_id: &str, everyone: bool) -> Result<(), ChatError> {
        self.ask(|reply| Cmd::Delete {
            msg_id: msg_id.to_owned(),
            everyone,
            reply,
        })
        .await
    }
}

/// Read receipts of v2 peers wait this long and go out as one `read_upto`.
const READ_BATCH: std::time::Duration = std::time::Duration::from_millis(250);

struct Actor {
    core: Core,
    store: Store,
    sessions: SessionRegistry,
    /// Own command channel, for delayed work (batched read receipts).
    cmd: mpsc::Sender<Cmd>,
    /// Newest read `ts` per peer still to be sent as `read_upto`.
    pending_read: HashMap<String, i64>,
    clock: SharedClock,
    typing: TypingDebouncer,
    cancel: tokio_util::sync::CancellationToken,
    events: EventLog,
}

impl Actor {
    async fn run(mut self, mut cmd_rx: mpsc::Receiver<Cmd>, mut inbound: mpsc::Receiver<Inbound>) {
        loop {
            tokio::select! {
                () = self.cancel.cancelled() => break,
                Some(cmd) = cmd_rx.recv() => self.command(cmd).await,
                Some(msg) = inbound.recv() => {
                    if let Err(e) = self.inbound(msg).await {
                        tracing::warn!(error = %e, "chat: failed to handle inbound traffic");
                    }
                }
                else => break,
            }
        }
    }

    fn emit(&self, message: &Message) {
        self.core.emit(CoreEvent::MessageUpserted {
            message: message.clone(),
        });
    }

    async fn set_status(&self, m: &mut Message, status: MessageStatus) -> Result<(), ChatError> {
        m.status = status;
        let id = m.id.clone();
        self.store
            .call(move |c| repo::messages::set_status(c, &id, status))
            .await?;
        self.emit(m);
        Ok(())
    }

    async fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::SendText {
                peer_id,
                body,
                reply_to,
                reply,
            } => {
                let _ = reply.send(self.send_text(peer_id, body, reply_to).await);
            }
            Cmd::MarkRead {
                peer_id,
                msg_id,
                reply,
            } => {
                let _ = reply.send(self.mark_read(peer_id, msg_id).await);
            }
            Cmd::Typing {
                peer_id,
                active,
                reply,
            } => {
                if self
                    .typing
                    .should_send(&peer_id, active, self.clock.now_secs())
                    && let Some(s) = self.sessions.get(&peer_id)
                {
                    let _ = s.send(Wire::Typing { active }).await;
                }
                let _ = reply.send(Ok(()));
            }
            Cmd::Edit {
                msg_id,
                body,
                reply,
            } => {
                let _ = reply.send(self.edit(msg_id, body).await);
            }
            Cmd::Delete {
                msg_id,
                everyone,
                reply,
            } => {
                let _ = reply.send(self.delete(msg_id, everyone).await);
            }
            Cmd::React {
                msg_id,
                emoji,
                add,
                reply,
            } => {
                let _ = reply.send(self.react(msg_id, emoji, add).await);
            }
            Cmd::FlushRead { peer_id } => {
                if let Some(ts) = self.pending_read.remove(&peer_id)
                    && let Some(s) = self.sessions.get(&peer_id)
                {
                    let _ = s.send(Wire::ReadUpto { ts }).await;
                }
            }
            Cmd::CancelQueued { msg_id, reply } => {
                let result = self
                    .store
                    .call(move |c| {
                        Ok(c.execute(
                            "DELETE FROM messages WHERE id=?1 AND status=?2",
                            rusqlite::params![msg_id, MessageStatus::Queued],
                        )? > 0)
                    })
                    .await
                    .map_err(ChatError::from);
                let _ = reply.send(result);
            }
        }
    }

    async fn send_text(
        &mut self,
        peer_id: String,
        body: String,
        reply_to: Option<String>,
    ) -> Result<Message, ChatError> {
        if body.trim().is_empty() {
            return Err(ChatError::Empty);
        }
        let chars = body.chars().count();
        if chars > MAX_TEXT_CHARS {
            return Err(ChatError::TooLong(chars));
        }
        let pid = peer_id.clone();
        let peer = self.store.call(move |c| repo::peers::get(c, &pid)).await?;
        if peer.as_ref().is_none_or(|p| p.trust != Trust::Trusted) {
            return Err(ChatError::NotTrusted(peer_id));
        }
        if peer
            .as_ref()
            .is_some_and(|p| p.proto_max < 2 && p.pubkey.is_none())
            && !self
                .store
                .call(|c| settings::get(c, &settings::COMPAT_V1_ENABLED))
                .await
                .unwrap_or(true)
        {
            return Err(ChatError::Outdated(peer_id));
        }
        if let Some(rid) = reply_to.clone() {
            let original = self
                .store
                .call(move |c| repo::messages::get(c, &rid))
                .await?;
            if original.is_none_or(|o| o.peer_id != peer_id) {
                return Err(ChatError::BadReply(reply_to.unwrap_or_default()));
            }
        }
        let markdown = self
            .store
            .call(|c| settings::get(c, &settings::CHAT_MARKDOWN))
            .await
            .unwrap_or(true);
        let mut message = Message {
            id: uuid::Uuid::new_v4().hyphenated().to_string(),
            peer_id: peer_id.clone(),
            direction: Direction::Outgoing,
            body,
            ts: self.clock.now_secs(),
            status: MessageStatus::Queued,
            reply_to,
            format: if markdown {
                MessageFormat::Markdown
            } else {
                MessageFormat::Plain
            },
            ..Message::default()
        };
        let session = self.sessions.get(&peer_id);
        if session.is_some() {
            message.status = MessageStatus::Sending;
        }
        let row = message.clone();
        self.store
            .call(move |c| repo::messages::insert(c, &row))
            .await?;
        if let Some(s) = session {
            let wire = self.wire_text(&message, &s, false).await;
            let next = if s.send(wire).await.is_ok() {
                MessageStatus::Sent
            } else {
                MessageStatus::Queued
            };
            self.set_status(&mut message, next).await?;
        } else {
            self.emit(&message);
        }
        Ok(message)
    }

    async fn mark_read(&mut self, peer_id: String, msg_id: String) -> Result<(), ChatError> {
        let id = msg_id.clone();
        let found = self
            .store
            .call(move |c| repo::messages::get(c, &id))
            .await?;
        let mut message = found
            .filter(|m| m.peer_id == peer_id && m.direction == Direction::Incoming)
            .ok_or_else(|| ChatError::NotFound(msg_id.clone()))?;
        if message.status != MessageStatus::Read {
            self.set_status(&mut message, MessageStatus::Read).await?;
        }
        let receipts = self
            .store
            .call(|c| settings::get(c, &settings::CHAT_READ_RECEIPTS))
            .await?;
        let Some(s) = self.sessions.get(&peer_id).filter(|_| receipts) else {
            return Ok(());
        };
        if self.peer_has(&peer_id, &s, caps::READ_UPTO).await {
            // Batched: one `read_upto` for a burst of reads (T-910).
            let first = !self.pending_read.contains_key(&peer_id);
            let ts = self.pending_read.entry(peer_id.clone()).or_insert(i64::MIN);
            *ts = (*ts).max(message.ts);
            if first {
                let cmd = self.cmd.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(READ_BATCH).await;
                    let _ = cmd.send(Cmd::FlushRead { peer_id }).await;
                });
            }
        } else {
            let _ = s
                .send(Wire::TextAck {
                    msg_id,
                    status: TextAckStatus::Read,
                })
                .await;
        }
        Ok(())
    }

    async fn inbound(&mut self, Inbound { peer_id, event }: Inbound) -> Result<(), ChatError> {
        match event {
            InboundEvent::SessionUp => self.flush(&peer_id).await,
            InboundEvent::Message(Wire::Text {
                msg_id,
                ts,
                body,
                reply_to,
                format,
                ..
            }) => {
                let message = Message {
                    id: msg_id.clone(),
                    peer_id: peer_id.clone(),
                    direction: Direction::Incoming,
                    body,
                    ts,
                    status: MessageStatus::Delivered,
                    // A reference, kept even if the original is not here.
                    reply_to: reply_to.filter(|r| !r.is_empty() && r.len() <= 64),
                    format: if format.as_deref() == Some("md") {
                        MessageFormat::Markdown
                    } else {
                        MessageFormat::Plain
                    },
                    ..Message::default()
                };
                let row = message.clone();
                if self
                    .store
                    .call(move |c| repo::messages::insert_if_absent(c, &row))
                    .await?
                {
                    self.emit(&message);
                }
                if let Some(s) = self.sessions.get(&peer_id) {
                    let _ = s
                        .send(Wire::TextAck {
                            msg_id,
                            status: TextAckStatus::Delivered,
                        })
                        .await;
                }
                Ok(())
            }
            InboundEvent::Message(Wire::TextAck { msg_id, status }) => {
                let found = self
                    .store
                    .call(move |c| repo::messages::get(c, &msg_id))
                    .await?;
                if let Some(mut m) =
                    found.filter(|m| m.peer_id == peer_id && m.direction == Direction::Outgoing)
                    && let Some(next) = advance_status(m.status, status)
                {
                    self.set_status(&mut m, next).await?;
                }
                Ok(())
            }
            InboundEvent::Message(Wire::MsgEdit {
                msg_id,
                body,
                edited_ts,
            }) => {
                let Some(mut m) = self.theirs(&peer_id, msg_id).await? else {
                    return Ok(());
                };
                let chars = body.chars().count();
                // Only newer edits count; an empty or oversized one is dropped.
                if m.edited_at.is_some_and(|at| edited_ts <= at)
                    || body.trim().is_empty()
                    || chars > MAX_TEXT_CHARS
                {
                    return Ok(());
                }
                let (id, text) = (m.id.clone(), body.clone());
                self.store
                    .call(move |c| repo::messages::edit(c, &id, &text, edited_ts))
                    .await?;
                m.body = body;
                m.edited_at = Some(edited_ts);
                self.emit(&m);
                Ok(())
            }
            InboundEvent::Message(Wire::MsgDelete { msg_id, scope }) => {
                if scope != "all" {
                    return Ok(());
                }
                let Some(mut m) = self.theirs(&peer_id, msg_id).await? else {
                    return Ok(());
                };
                let now = self.clock.now_secs();
                let id = m.id.clone();
                self.store
                    .call(move |c| repo::messages::mark_deleted(c, &id, now))
                    .await?;
                m.body.clear();
                m.deleted_at = Some(now);
                self.emit(&m);
                Ok(())
            }
            InboundEvent::Message(Wire::Reaction { msg_id, emoji, op }) => {
                let add = match op.as_str() {
                    "add" => true,
                    "remove" => false,
                    _ => return Ok(()),
                };
                // Any message of this chat (theirs or ours), encrypted only.
                let encrypted = self
                    .sessions
                    .get(&peer_id)
                    .is_some_and(|s| s.is_encrypted());
                let Some(m) = self.reload(&msg_id).await? else {
                    return Ok(());
                };
                if !encrypted
                    || m.peer_id != peer_id
                    || m.deleted_at.is_some()
                    || !valid_emoji(&emoji)
                {
                    return Ok(());
                }
                if self.apply_reaction(&msg_id, &peer_id, &emoji, add).await?
                    && let Some(m) = self.reload(&msg_id).await?
                {
                    self.emit(&m);
                }
                Ok(())
            }
            InboundEvent::Message(Wire::Trusted {}) => self.resend(&peer_id).await,
            InboundEvent::Message(Wire::ReadUpto { ts }) => {
                // v2 only (an encrypted session), like other v2 messages.
                if !self
                    .sessions
                    .get(&peer_id)
                    .is_some_and(|s| s.is_encrypted())
                {
                    return Ok(());
                }
                let pid = peer_id.clone();
                let read = self
                    .store
                    .call(move |c| repo::messages::mark_read_upto(c, &pid, ts))
                    .await?;
                for m in read {
                    self.emit(&m);
                }
                Ok(())
            }
            InboundEvent::Message(Wire::Typing { active }) => {
                self.core.emit(CoreEvent::Typing { peer_id, active });
                Ok(())
            }
            InboundEvent::SessionDown | InboundEvent::Message(_) | InboundEvent::Binary(_) => {
                Ok(())
            }
        }
    }

    /// Your own, not deleted text message, for edits and "delete for all".
    async fn own_text(&self, msg_id: &str) -> Result<Message, ChatError> {
        let id = msg_id.to_owned();
        let m = self
            .store
            .call(move |c| repo::messages::get(c, &id))
            .await?
            .ok_or_else(|| ChatError::NotFound(msg_id.to_owned()))?;
        if m.direction != Direction::Outgoing
            || m.deleted_at.is_some()
            || m.kind != MessageKind::Text
        {
            return Err(ChatError::NotChangeable(msg_id.to_owned()));
        }
        Ok(m)
    }

    /// The session to tell the peer about a change, if it can take `cap`.
    async fn session_for(&self, peer_id: &str, cap: &str) -> Result<SessionSender, ChatError> {
        match self.sessions.get(peer_id) {
            Some(s) if self.peer_has(peer_id, &s, cap).await => Ok(s),
            _ => Err(ChatError::Unsupported {
                peer: peer_id.to_owned(),
            }),
        }
    }

    async fn edit(&mut self, msg_id: String, body: String) -> Result<Message, ChatError> {
        if body.trim().is_empty() {
            return Err(ChatError::Empty);
        }
        let chars = body.chars().count();
        if chars > MAX_TEXT_CHARS {
            return Err(ChatError::TooLong(chars));
        }
        let mut m = self.own_text(&msg_id).await?;
        let now = self.clock.now_secs();
        // Not sent yet: it simply goes out edited.
        let unsent = m.status == MessageStatus::Queued;
        let session = if unsent {
            None
        } else {
            Some(self.session_for(&m.peer_id, caps::EDIT).await?)
        };
        let (id, text) = (m.id.clone(), body.clone());
        let edited_at = (!unsent).then_some(now);
        self.store
            .call(move |c| match edited_at {
                Some(at) => repo::messages::edit(c, &id, &text, at),
                None => c
                    .execute(
                        "UPDATE messages SET body=?2 WHERE id=?1",
                        rusqlite::params![id, text],
                    )
                    .map(|n| n > 0)
                    .map_err(Into::into),
            })
            .await?;
        m.body = body;
        m.edited_at = edited_at;
        if let Some(s) = session {
            let _ = s
                .send(Wire::MsgEdit {
                    msg_id: m.id.clone(),
                    body: m.body.clone(),
                    edited_ts: now,
                })
                .await;
        }
        self.emit(&m);
        Ok(m)
    }

    async fn delete(&mut self, msg_id: String, everyone: bool) -> Result<(), ChatError> {
        if !everyone {
            let id = msg_id.clone();
            let m = self
                .store
                .call(move |c| repo::messages::get(c, &id))
                .await?
                .ok_or_else(|| ChatError::NotFound(msg_id.clone()))?;
            let id = msg_id.clone();
            self.store
                .call(move |c| repo::messages::delete(c, &id))
                .await?;
            self.core.emit(CoreEvent::MessageRemoved {
                peer_id: m.peer_id,
                msg_id,
            });
            return Ok(());
        }
        let mut m = self.own_text(&msg_id).await?;
        if m.status == MessageStatus::Queued {
            // Never left this device: deleting it for everyone is removing it.
            let id = msg_id.clone();
            self.store
                .call(move |c| repo::messages::delete(c, &id))
                .await?;
            self.core.emit(CoreEvent::MessageRemoved {
                peer_id: m.peer_id,
                msg_id,
            });
            return Ok(());
        }
        let s = self.session_for(&m.peer_id, caps::DELETE).await?;
        let now = self.clock.now_secs();
        let id = msg_id.clone();
        self.store
            .call(move |c| repo::messages::mark_deleted(c, &id, now))
            .await?;
        let _ = s
            .send(Wire::MsgDelete {
                msg_id: msg_id.clone(),
                scope: "all".into(),
            })
            .await;
        m.body.clear();
        m.deleted_at = Some(now);
        self.emit(&m);
        Ok(())
    }

    /// Stores a reaction change and returns the message with fresh
    /// reactions; `false` when nothing changed (or the limit was hit).
    async fn apply_reaction(
        &self,
        msg_id: &str,
        author: &str,
        emoji: &str,
        add: bool,
    ) -> Result<bool, ChatError> {
        let now = self.clock.now_secs();
        let (id, who, e) = (msg_id.to_owned(), author.to_owned(), emoji.to_owned());
        Ok(self
            .store
            .call(move |c| {
                if !add {
                    return repo::reactions::remove(c, &id, &who, &e);
                }
                let mine = repo::reactions::for_messages(c, &[id.as_str()])?
                    .remove(&id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|r| r.author == who)
                    .collect::<Vec<_>>();
                if mine.iter().any(|r| r.emoji == e) || mine.len() >= MAX_REACTIONS_PER_AUTHOR {
                    return Ok(false);
                }
                repo::reactions::add(c, &id, &who, &e, now)?;
                Ok(true)
            })
            .await?)
    }

    async fn reload(&self, msg_id: &str) -> Result<Option<Message>, ChatError> {
        let id = msg_id.to_owned();
        Ok(self
            .store
            .call(move |c| repo::messages::get(c, &id))
            .await?)
    }

    async fn react(
        &mut self,
        msg_id: String,
        emoji: String,
        add: bool,
    ) -> Result<Message, ChatError> {
        if !valid_emoji(&emoji) {
            return Err(ChatError::BadEmoji);
        }
        let m = self
            .reload(&msg_id)
            .await?
            .ok_or_else(|| ChatError::NotFound(msg_id.clone()))?;
        if m.deleted_at.is_some() {
            return Err(ChatError::NotChangeable(msg_id));
        }
        let s = self.session_for(&m.peer_id, caps::REACT).await?;
        if self
            .apply_reaction(&msg_id, SELF_AUTHOR, &emoji, add)
            .await?
        {
            let _ = s
                .send(Wire::Reaction {
                    msg_id: msg_id.clone(),
                    emoji,
                    op: if add { "add" } else { "remove" }.into(),
                })
                .await;
        }
        let m = self.reload(&msg_id).await?.unwrap_or(m);
        self.emit(&m);
        Ok(m)
    }

    /// An incoming message of `peer_id` that it may still change. v2
    /// changes only count on an encrypted session (§14), so a plain v1
    /// connection can never rewrite history.
    async fn theirs(&self, peer_id: &str, msg_id: String) -> Result<Option<Message>, ChatError> {
        if !self.sessions.get(peer_id).is_some_and(|s| s.is_encrypted()) {
            return Ok(None);
        }
        let found = self
            .store
            .call(move |c| repo::messages::get(c, &msg_id))
            .await?;
        Ok(found.filter(|m| {
            m.peer_id == peer_id && m.direction == Direction::Incoming && m.deleted_at.is_none()
        }))
    }

    /// Can v2 fields of `cap` go to this peer on this session?
    async fn peer_has(&self, peer_id: &str, s: &SessionSender, cap: &str) -> bool {
        if !s.is_encrypted() || !caps::LOCAL.contains(&cap) {
            return false;
        }
        let pid = peer_id.to_owned();
        self.store
            .call(move |c| repo::peers::get(c, &pid))
            .await
            .ok()
            .flatten()
            .is_some_and(|p| p.caps.iter().any(|c| c == cap))
    }

    /// The wire form of an outgoing text, decided at send time (a queued
    /// message may meet a different session than the one it was written
    /// for): a v2 reference or a v1 quote line (FR-C6).
    async fn wire_text(&self, m: &Message, s: &SessionSender, queued: bool) -> Wire {
        let mut body = m.body.clone();
        let mut reply_to = None;
        if let Some(rid) = m.reply_to.clone() {
            if self.peer_has(&m.peer_id, s, caps::REPLY).await {
                reply_to = Some(rid);
            } else if let Some(quote) = self.quote_for(&m.peer_id, &rid).await {
                body = quote_reply(&quote.0, &quote.1, &body);
            }
        }
        let queued = (queued && self.peer_has(&m.peer_id, s, caps::QUEUE).await).then_some(true);
        // Peers without `md` get the source as is (markup stays visible).
        let format = (m.format == MessageFormat::Markdown
            && self.peer_has(&m.peer_id, s, caps::MD).await)
            .then(|| "md".to_owned());
        Wire::Text {
            msg_id: m.id.clone(),
            ts: m.ts,
            body,
            reply_to,
            format,
            queued,
        }
    }

    /// Author name and text of the quoted message, as the peer sees it.
    async fn quote_for(&self, peer_id: &str, rid: &str) -> Option<(String, String)> {
        let (pid, rid) = (peer_id.to_owned(), rid.to_owned());
        self.store
            .call(move |c| {
                let Some(original) = repo::messages::get(c, &rid)? else {
                    return Ok(None);
                };
                let author = if original.direction == Direction::Incoming {
                    repo::peers::get(c, &pid)?
                        .map(|p| p.nickname)
                        .unwrap_or_default()
                } else {
                    settings::get(c, &settings::DISPLAY_NAME)?
                };
                Ok(Some((author, original.body)))
            })
            .await
            .ok()
            .flatten()
    }

    /// The peer trusts us now (T-1606): texts it dropped before (sent, no
    /// ack) go again. It ignores ones it has and acks them.
    async fn resend(&mut self, peer_id: &str) -> Result<(), ChatError> {
        let Some(s) = self.sessions.get(peer_id) else {
            return Ok(());
        };
        let pid = peer_id.to_owned();
        let unacked = self
            .store
            .call(move |c| repo::messages::unacked(c, &pid))
            .await?;
        for m in unacked {
            let wire = self.wire_text(&m, &s, true).await;
            if s.send(wire).await.is_err() {
                break;
            }
        }
        Ok(())
    }

    /// Sends queued messages oldest first; expired ones fail (TTL).
    async fn flush(&mut self, peer_id: &str) -> Result<(), ChatError> {
        let pid = peer_id.to_owned();
        let queued = self
            .store
            .call(move |c| repo::messages::queued(c, &pid))
            .await?;
        if queued.is_empty() {
            return Ok(());
        }
        let ttl = i64::from(
            self.store
                .call(|c| settings::get(c, &settings::CHAT_QUEUE_TTL_SECS))
                .await?,
        );
        let now = self.clock.now_secs();
        let mut sent = 0u32;
        for mut m in queued {
            if ttl > 0 && now - m.ts > ttl {
                self.set_status(&mut m, MessageStatus::Failed).await?;
                continue;
            }
            let Some(s) = self.sessions.get(peer_id) else {
                break;
            };
            let s = s.clone();
            let wire = self.wire_text(&m, &s, true).await;
            if s.send(wire).await.is_err() {
                break;
            }
            self.set_status(&mut m, MessageStatus::Sent).await?;
            sent += 1;
        }
        if sent > 0 {
            let text = format!("{sent} queued message(s) sent");
            self.events
                .log(
                    EventLevel::Info,
                    EventKind::QueueFlushed,
                    Some(peer_id),
                    Some(text),
                )
                .await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn v1_replies_get_a_short_quote_line() {
        assert_eq!(
            super::quote_reply("alice", "Lunch at 1?\nOr 2?", "Sure"),
            "> alice: Lunch at 1? Or 2?\nSure"
        );
        let long = "x".repeat(300);
        let q = super::quote_reply("bob", &long, "ok");
        let line = q.lines().next().unwrap();
        // 117 characters and an ellipsis, as the 0.1.x-style quote always was.
        assert_eq!(line.chars().count(), "> bob: ".len() + 118);
        assert!(line.ends_with('…'));
    }

    use super::*;

    #[test]
    fn status_only_moves_forward() {
        use MessageStatus as S;
        use TextAckStatus as A;
        assert_eq!(advance_status(S::Sent, A::Delivered), Some(S::Delivered));
        assert_eq!(advance_status(S::Sending, A::Read), Some(S::Read));
        assert_eq!(
            advance_status(S::Read, A::Delivered),
            None,
            "late delivered never downgrades"
        );
        assert_eq!(advance_status(S::Delivered, A::Delivered), None);
        assert_eq!(advance_status(S::Failed, A::Delivered), Some(S::Delivered));
        assert_eq!(advance_status(S::Sent, A::Unknown), None);
    }

    #[test]
    fn typing_is_debounced() {
        let mut d = TypingDebouncer::default();
        assert!(!d.should_send("p", false, 0), "idle -> idle sends nothing");
        assert!(d.should_send("p", true, 0));
        assert!(!d.should_send("p", true, 1));
        assert!(
            d.should_send("p", true, 3),
            "refresh after the resend interval"
        );
        assert!(d.should_send("p", false, 4));
        assert!(!d.should_send("p", false, 5));
        assert!(d.should_send("q", true, 5), "per peer");
    }
}
