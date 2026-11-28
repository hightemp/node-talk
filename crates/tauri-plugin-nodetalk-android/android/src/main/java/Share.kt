// "Share to NodeTalk" (T-1105): reads ACTION_SEND / ACTION_SEND_MULTIPLE
// intents into text and content:// URIs.
package org.nodetalk.android

import android.content.Context
import android.content.Intent
import android.net.Uri
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject

object Share {
    /**
     * Only content:// documents from other apps. A file:// URI, or one of
     * our own providers, would let the sender make us read (and send to a
     * peer) our private files: the identity key lives in the app's data.
     */
    fun accepted(context: Context, uri: Uri): Boolean =
        uri.scheme == "content" && !(uri.authority ?: "").startsWith(context.packageName)

    /** The shared content, or null when the intent is not a share. */
    fun parse(context: Context, intent: Intent?): JSObject? {
        if (intent == null) return null
        val action = intent.action
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return null
        val uris = LinkedHashSet<Uri>()
        @Suppress("DEPRECATION")
        if (action == Intent.ACTION_SEND) {
            intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.add(it) }
        } else {
            intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.addAll(it) }
        }
        if (uris.isEmpty()) {
            intent.clipData?.let { clip ->
                for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let { uris.add(it) }
            }
        }
        val kept = uris.filter { accepted(context, it) }
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
        val subject = intent.getStringExtra(Intent.EXTRA_SUBJECT)
        if (kept.isEmpty() && text.isNullOrBlank()) return null
        val result = JSObject()
        if (!text.isNullOrBlank()) result.put("text", text)
        if (!subject.isNullOrBlank()) result.put("subject", subject)
        val list = JSArray()
        kept.forEach { list.put(it.toString()) }
        result.put("uris", list)
        return result
    }
}
