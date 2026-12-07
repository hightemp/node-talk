// "Share to NodeTalk" (T-1105, T-1405): takes ACTION_SEND / SEND_MULTIPLE
// and hands them to the app's one MainActivity. Some share sheets
// (Telegram's) start the receiver with NEW_DOCUMENT | MULTIPLE_TASK, which
// puts a second MainActivity in their task; in our running process it gets
// no WebView and stays white. This activity has no UI and finishes at once.
package org.nodetalk.android

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.os.Bundle
import android.util.Log

class ShareActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        forward(intent)
        finish()
    }

    private fun forward(share: Intent?) {
        val main = packageManager.getLaunchIntentForPackage(packageName)?.component
        if (share == null || main == null) {
            Log.w(TAG, "nothing to hand over: share=${share != null} main=$main")
            return
        }
        // Our own action: the system adds no grant of its own to it.
        val out = Intent(Share.ACTION_FORWARD)
            .setComponent(main)
            .setType(share.type)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        share.extras?.let { out.putExtras(it) }
        out.putExtra(Share.EXTRA_ACTION, share.action)
        // The read grant moves on with the documents: it lasts as long as
        // the activity it was given to, and this one finishes now.
        val uris = Share.streams(share)
        if (uris.isNotEmpty()) {
            val clip = ClipData.newRawUri(null, uris.first())
            uris.drop(1).forEach { clip.addItem(ClipData.Item(it)) }
            out.clipData = clip
            out.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        try {
            startActivity(out)
        } catch (e: SecurityException) {
            // The sender granted us nothing: the app opens and says it
            // could not read the files.
            Log.w(TAG, "share without a read grant", e)
            out.clipData = null
            out.removeFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            start(out)
        } catch (e: Exception) {
            Log.w(TAG, "cannot hand the share over", e)
        }
    }

    private fun start(out: Intent) {
        try {
            startActivity(out)
        } catch (e: Exception) {
            Log.w(TAG, "cannot hand the share over", e)
        }
    }

    private companion object {
        const val TAG = "NodeTalkShare"
    }
}
