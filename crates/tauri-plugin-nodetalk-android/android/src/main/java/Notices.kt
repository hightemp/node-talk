// Android notifications (T-1107): channels for messages and files, one
// conversation notification per peer (MessagingStyle) grouped under a
// summary, and "Reply" (inline) / "Mark read" actions that go back to the
// core through a Channel set by Rust.
package org.nodetalk.android

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import app.tauri.annotation.InvokeArg
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject

@InvokeArg
class NoticeArgs {
    /** "message", "file" or "peer" (trust requests). */
    var kind: String = "message"
    var peerId: String = ""
    var title: String = ""
    var body: String = ""
    /** Newest message, for "Mark read" up to it. */
    var msgId: String? = null
    /** Shown on the lock screen instead of the text. */
    var hidden: String = "NodeTalk"
    var messagesChannel: String = "Messages"
    var filesChannel: String = "Files"
    var reply: String = "Reply"
    var replyHint: String = "Message"
    var markRead: String = "Mark read"
    var you: String = "You"
}

@InvokeArg
class PeerArgs {
    var peerId: String = ""
}

object Notices {
    const val MESSAGES = "nodetalk.messages"
    const val FILES = "nodetalk.files"
    private const val GROUP = "nodetalk.conversations"
    private const val SUMMARY_TAG = "nodetalk.summary"
    private const val ID_MESSAGE = 1
    private const val ID_FILE = 2
    private const val ID_PEER = 3
    private const val HISTORY = 6
    const val EXTRA_PEER = "org.nodetalk.notice.peer"
    const val EXTRA_MSG = "org.nodetalk.notice.msg"
    const val KEY_REPLY = "org.nodetalk.notice.reply"
    const val ACTION_REPLY = "org.nodetalk.notice.REPLY"
    const val ACTION_READ = "org.nodetalk.notice.READ"

    private data class Line(val text: String, val ts: Long, val mine: Boolean)

    /** Recent lines per peer, so the notification shows a conversation. */
    private val history = HashMap<String, ArrayDeque<Line>>()
    /** The last arguments per peer, to re-post after an inline reply. */
    private val last = HashMap<String, NoticeArgs>()

    /** Rust's callback for actions (reply, read, open). */
    @Volatile var handler: Channel? = null

    fun emit(action: String, peerId: String, text: String? = null, msgId: String? = null) {
        val event = JSObject()
        event.put("action", action)
        event.put("peerId", peerId)
        if (text != null) event.put("text", text)
        if (msgId != null) event.put("msgId", msgId)
        handler?.send(event)
    }

    private fun channels(context: Context, a: NoticeArgs) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(MESSAGES, a.messagesChannel, NotificationManager.IMPORTANCE_HIGH)
        )
        manager.createNotificationChannel(
            NotificationChannel(FILES, a.filesChannel, NotificationManager.IMPORTANCE_DEFAULT)
        )
    }

    private fun flags(mutable: Boolean): Int {
        var f = PendingIntent.FLAG_UPDATE_CURRENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            f = f or if (mutable) PendingIntent.FLAG_MUTABLE else PendingIntent.FLAG_IMMUTABLE
        } else if (!mutable && Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            f = f or PendingIntent.FLAG_IMMUTABLE
        }
        return f
    }

    /** Opens the app on this peer's chat. */
    private fun openIntent(context: Context, peerId: String): PendingIntent? {
        val launch = context.packageManager.getLaunchIntentForPackage(context.packageName)
            ?: return null
        launch.putExtra(EXTRA_PEER, peerId)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        return PendingIntent.getActivity(context, peerId.hashCode(), launch, flags(false))
    }

    private fun actionIntent(context: Context, action: String, a: NoticeArgs, mutable: Boolean): PendingIntent {
        val intent = Intent(context, NoticeReceiver::class.java)
            .setAction(action)
            .setPackage(context.packageName)
            .putExtra(EXTRA_PEER, a.peerId)
            .putExtra(EXTRA_MSG, a.msgId)
        val code = (action + a.peerId).hashCode()
        return PendingIntent.getBroadcast(context, code, intent, flags(mutable))
    }

    private fun base(context: Context, a: NoticeArgs, channel: String): NotificationCompat.Builder {
        val public = NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_stat_nodetalk)
            .setContentTitle("NodeTalk")
            .setContentText(a.hidden)
            .build()
        return NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_stat_nodetalk)
            .setContentIntent(openIntent(context, a.peerId))
            .setAutoCancel(true)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(public)
            .setGroup(GROUP)
    }

    fun show(context: Context, a: NoticeArgs) {
        channels(context, a)
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        try {
            when (a.kind) {
                "message" -> {
                    val lines = synchronized(history) {
                        val h = history.getOrPut(a.peerId) { ArrayDeque() }
                        h.addLast(Line(a.body, System.currentTimeMillis(), false))
                        while (h.size > HISTORY) h.removeFirst()
                        last[a.peerId] = a
                        h.toList()
                    }
                    manager.notify(a.peerId, ID_MESSAGE, conversation(context, a, lines, false))
                }
                "file" -> manager.notify(
                    a.peerId, ID_FILE,
                    base(context, a, FILES).setContentTitle(a.title).setContentText(a.body)
                        .setCategory(NotificationCompat.CATEGORY_STATUS).build()
                )
                else -> manager.notify(
                    a.peerId, ID_PEER,
                    base(context, a, MESSAGES).setContentTitle(a.title).setContentText(a.body)
                        .setCategory(NotificationCompat.CATEGORY_SOCIAL)
                        .setPriority(NotificationCompat.PRIORITY_HIGH).build()
                )
            }
            summary(context, a)
        } catch (e: SecurityException) {
            // POST_NOTIFICATIONS revoked between the check and the call.
        }
    }

    private fun conversation(context: Context, a: NoticeArgs, lines: List<Line>, silent: Boolean) =
        base(context, a, MESSAGES)
            .setStyle(
                NotificationCompat.MessagingStyle(Person.Builder().setName(a.you).build()).also { style ->
                    val peer = Person.Builder().setName(a.title).setKey(a.peerId).build()
                    for (l in lines) style.addMessage(l.text, l.ts, if (l.mine) null else peer)
                }
            )
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setOnlyAlertOnce(silent)
            .addAction(
                NotificationCompat.Action.Builder(0, a.reply, actionIntent(context, ACTION_REPLY, a, true))
                    .addRemoteInput(RemoteInput.Builder(KEY_REPLY).setLabel(a.replyHint).build())
                    .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                    .setAllowGeneratedReplies(true)
                    .build()
            )
            .addAction(
                NotificationCompat.Action.Builder(0, a.markRead, actionIntent(context, ACTION_READ, a, false))
                    .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_MARK_AS_READ)
                    .setShowsUserInterface(false)
                    .build()
            )
            .build()

    /** Android bundles a group only with a summary notification. */
    private fun summary(context: Context, a: NoticeArgs) {
        val n = base(context, a, MESSAGES)
            .setContentIntent(openIntent(context, ""))
            .setGroupSummary(true)
            .setOnlyAlertOnce(true)
            .build()
        NotificationManagerCompat.from(context).notify(SUMMARY_TAG, 0, n)
    }

    /** After an inline reply: shows it in the conversation, without a sound. */
    fun replied(context: Context, peerId: String, text: String) {
        val (a, lines) = synchronized(history) {
            val a = last[peerId] ?: return
            val h = history.getOrPut(peerId) { ArrayDeque() }
            h.addLast(Line(text, System.currentTimeMillis(), true))
            while (h.size > HISTORY) h.removeFirst()
            a to h.toList()
        }
        try {
            NotificationManagerCompat.from(context)
                .notify(peerId, ID_MESSAGE, conversation(context, a, lines, true))
        } catch (e: SecurityException) {
        }
    }

    /** The peer's messages were read (here or in the app). */
    fun cancel(context: Context, peerId: String) {
        synchronized(history) {
            history.remove(peerId)
            last.remove(peerId)
        }
        val manager = NotificationManagerCompat.from(context)
        manager.cancel(peerId, ID_MESSAGE)
        manager.cancel(peerId, ID_PEER)
        val system = context.getSystemService(NotificationManager::class.java)
        val left = system.activeNotifications.count {
            it.notification.group == GROUP && it.tag != SUMMARY_TAG
        }
        if (left == 0) manager.cancel(SUMMARY_TAG, 0)
    }
}

/** "Reply" and "Mark read" pressed in a notification. */
class NoticeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val peerId = intent.getStringExtra(Notices.EXTRA_PEER) ?: return
        val msgId = intent.getStringExtra(Notices.EXTRA_MSG)
        when (intent.action) {
            Notices.ACTION_REPLY -> {
                val text = RemoteInput.getResultsFromIntent(intent)
                    ?.getCharSequence(Notices.KEY_REPLY)?.toString()?.trim()
                if (text.isNullOrEmpty()) return
                Notices.emit("reply", peerId, text, msgId)
                Notices.replied(context, peerId, text)
            }
            Notices.ACTION_READ -> {
                Notices.emit("read", peerId, null, msgId)
                Notices.cancel(context, peerId)
            }
        }
    }
}
