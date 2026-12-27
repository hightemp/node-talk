// Android bridge for NodeTalk (T-1102): multicast lock, network state and
// the battery optimization exemption. Called from Rust only
// (crates/tauri-plugin-nodetalk-android/src/lib.rs).
package org.nodetalk.android

import android.annotation.SuppressLint
import android.Manifest
import android.app.Activity
import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Environment
import android.webkit.MimeTypeMap
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.PowerManager
import android.provider.Settings
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import app.tauri.plugin.Channel
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ServiceArgs {
    var title: String = "NodeTalk"
    var text: String = ""
    /** Name of the notification channel in Android settings. */
    var channel: String = "NodeTalk"
}

@InvokeArg
class UriArgs {
    var uri: String = ""
}

@InvokeArg
class PathArgs {
    var path: String = ""
    var mime: String? = null
}

@InvokeArg
class CopyArgs {
    var path: String = ""
    var uri: String = ""
}

@InvokeArg
class BarsArgs {
    /** `#rrggbb` of the page background behind the system bars. */
    var color: String = ""
    var dark: Boolean = false
}

@InvokeArg
class ShareHandlerArgs {
    lateinit var handler: Channel
}

@TauriPlugin
class NodeTalkPlugin(private val activity: Activity) : Plugin(activity) {
    private var multicastLock: WifiManager.MulticastLock? = null
    /** The last share not taken by the app yet (T-1105). */
    private var pendingShare: JSObject? = null
    @Volatile private var shareHandler: Channel? = null

    /** Android drops broadcast/multicast datagrams without this lock. */
    @Command
    fun acquireMulticastLock(invoke: Invoke) {
        try {
            val lock = multicastLock ?: run {
                val wifi = activity.applicationContext
                    .getSystemService(Context.WIFI_SERVICE) as WifiManager
                wifi.createMulticastLock("nodetalk-discovery").apply {
                    setReferenceCounted(false)
                }
            }
            if (!lock.isHeld) lock.acquire()
            multicastLock = lock
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "multicast lock failed")
        }
    }

    @Command
    fun networkState(invoke: Invoke) {
        val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val caps = cm.activeNetwork?.let { cm.getNetworkCapabilities(it) }
        val result = JSObject()
        result.put("connected", caps != null)
        result.put("local", caps != null && isLocal(caps))
        invoke.resolve(result)
    }

    @Command
    fun batteryState(invoke: Invoke) {
        val pm = activity.getSystemService(Context.POWER_SERVICE) as PowerManager
        val result = JSObject()
        result.put("ignoringOptimizations", pm.isIgnoringBatteryOptimizations(activity.packageName))
        invoke.resolve(result)
    }

    /** Shows the system "allow in background" dialog for this app. */
    @SuppressLint("BatteryLife")
    @Command
    fun requestBatteryExemption(invoke: Invoke) {
        try {
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS)
                .setData(Uri.parse("package:" + activity.packageName))
            activity.startActivity(intent)
            invoke.resolve()
        } catch (e: Exception) {
            // Some vendors remove the dialog; fall back to the settings list.
            try {
                activity.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                invoke.resolve()
            } catch (e2: Exception) {
                invoke.reject(e2.message ?: "battery settings unavailable")
            }
        }
    }

    /** Starts the foreground service or updates its notification (T-1103). */
    @Command
    fun startService(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(ServiceArgs::class.java)
            NodeTalkService.start(activity.applicationContext, args.title, args.text, args.channel)
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "service failed")
        }
    }

    @Command
    fun stopService(invoke: Invoke) {
        NodeTalkService.stop(activity.applicationContext)
        invoke.resolve()
    }

    // ------------------------------------------------------- files (T-1104)

    /** Public Download folder; NodeTalk saves into Download/NodeTalk. */
    @Command
    fun downloadsDir(invoke: Invoke) {
        @Suppress("DEPRECATION")
        val dir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val result = JSObject()
        result.put("path", dir.absolutePath)
        invoke.resolve(result)
    }

    /** Android 8-9 need WRITE_EXTERNAL_STORAGE to write there. */
    @Command
    fun ensureStoragePermission(invoke: Invoke) {
        val result = JSObject()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            result.put("granted", true)
        } else {
            val perm = Manifest.permission.WRITE_EXTERNAL_STORAGE
            val granted = ContextCompat.checkSelfPermission(activity, perm) ==
                PackageManager.PERMISSION_GRANTED
            if (!granted) ActivityCompat.requestPermissions(activity, arrayOf(perm), 4502)
            result.put("granted", granted)
        }
        invoke.resolve(result)
    }

    @Command
    fun importUri(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(UriArgs::class.java)
            val f = Files.import(activity, Uri.parse(args.uri))
            val result = JSObject()
            result.put("path", f.path)
            result.put("name", f.name)
            result.put("size", f.size)
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject(e.message ?: "import failed")
        }
    }

    /** Opens a file in another app through our FileProvider. */
    @Command
    fun openFile(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(PathArgs::class.java)
            val file = File(args.path)
            val uri = FileProvider.getUriForFile(activity, Files.authority(activity), file)
            val mime = args.mime?.takeIf { it.isNotEmpty() }
                ?: MimeTypeMap.getSingleton()
                    .getMimeTypeFromExtension(file.extension.lowercase())
                ?: "application/octet-stream"
            val view = Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, mime)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            activity.startActivity(Intent.createChooser(view, null))
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "cannot open file")
        }
    }

    /** "Show in folder" on Android: the system downloads list. */
    @Command
    fun openDownloads(invoke: Invoke) {
        try {
            activity.startActivity(
                Intent(DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            )
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "no downloads app")
        }
    }

    /** Copies a file into a document picked with "save as". */
    @Command
    fun copyToUri(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(CopyArgs::class.java)
            Files.copyTo(activity, args.path, Uri.parse(args.uri))
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "copy failed")
        }
    }

    // ------------------------------------------- shared folders (T-1507)

    /** The system folder picker; resolves `{uri}` (null when cancelled). */
    @Command
    fun pickFolder(invoke: Invoke) {
        try {
            startActivityForResult(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "folderPicked")
        } catch (e: Exception) {
            invoke.reject(e.message ?: "no folder picker")
        }
    }

    @ActivityCallback
    fun folderPicked(invoke: Invoke, result: ActivityResult) {
        val out = JSObject()
        val uri = result.data?.data
        if (result.resultCode == Activity.RESULT_OK && uri != null) out.put("uri", uri.toString())
        invoke.resolve(out)
    }

    /** The core shares folders by path: "all files access" on 11+. */
    private fun hasStorageAccess(): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Environment.isExternalStorageManager()
        } else {
            listOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE)
                .all { ContextCompat.checkSelfPermission(activity, it) == PackageManager.PERMISSION_GRANTED }
        }

    @Command
    fun storageAccess(invoke: Invoke) {
        val result = JSObject()
        result.put("granted", hasStorageAccess())
        invoke.resolve(result)
    }

    /** Opens the "all files access" screen (11+) or asks (8-10). */
    @Command
    fun requestStorageAccess(invoke: Invoke) {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val app = Intent(
                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                    Uri.parse("package:" + activity.packageName)
                ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                try {
                    activity.startActivity(app)
                } catch (e: Exception) {
                    activity.startActivity(
                        Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    )
                }
            } else if (!hasStorageAccess()) {
                ActivityCompat.requestPermissions(
                    activity,
                    arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE),
                    4507
                )
            }
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject(e.message ?: "cannot ask for storage access")
        }
    }

    // ---------------------------------------------- mobile layout (T-1106)

    /** The name people gave this phone, else its model. */
    @Command
    fun deviceName(invoke: Invoke) {
        // Vendors may guard the setting; the model always works.
        val named = try {
            Settings.Global.getString(activity.contentResolver, Settings.Global.DEVICE_NAME)
        } catch (e: Exception) {
            null
        }
        val name = named?.takeIf { it.isNotBlank() }
            ?: listOf(Build.MANUFACTURER.replaceFirstChar { it.uppercase() }, Build.MODEL)
                .distinct().joinToString(" ")
        val result = JSObject()
        result.put("name", name.trim())
        invoke.resolve(result)
    }

    /** Colors the strips behind the status and navigation bars like the UI. */
    @Command
    fun setBars(invoke: Invoke) {
        val args = invoke.parseArgs(BarsArgs::class.java)
        activity.runOnUiThread {
            try {
                if (args.color.isNotEmpty()) {
                    activity.findViewById<android.view.View>(android.R.id.content)
                        .setBackgroundColor(android.graphics.Color.parseColor(args.color))
                }
                val window = activity.window
                androidx.core.view.WindowCompat.getInsetsController(window, window.decorView).apply {
                    isAppearanceLightStatusBars = !args.dark
                    isAppearanceLightNavigationBars = !args.dark
                }
            } catch (e: Exception) {
                // A malformed color keeps the theme default.
            }
        }
        invoke.resolve()
    }

    // ------------------------------------------------------- share (T-1105)

    override fun load(webView: WebView) {
        super.load(webView)
        receiveShare(activity.intent)
        receiveOpen(activity.intent)
    }

    override fun onNewIntent(intent: Intent) {
        receiveShare(intent)
        receiveOpen(intent)
    }

    // ------------------------------------------------ notifications (T-1107)

    @Volatile private var foreground = false
    /** A notification tap that started the app before Rust listened. */
    @Volatile private var pendingOpen: String? = null

    override fun onResume() {
        foreground = true
    }

    override fun onPause() {
        foreground = false
    }

    private fun receiveOpen(intent: Intent?) {
        val peer = intent?.getStringExtra(Notices.EXTRA_PEER) ?: return
        intent.removeExtra(Notices.EXTRA_PEER)
        if (Notices.handler != null) Notices.emit("open", peer) else pendingOpen = peer
    }

    @Command
    fun setNoticeHandler(invoke: Invoke) {
        val args = invoke.parseArgs(ShareHandlerArgs::class.java)
        Notices.handler = args.handler
        pendingOpen?.let { if (it.isNotEmpty()) Notices.emit("open", it) }
        pendingOpen = null
        invoke.resolve()
    }

    @Command
    fun notify(invoke: Invoke) {
        val args = invoke.parseArgs(NoticeArgs::class.java)
        Notices.show(activity.applicationContext, args)
        invoke.resolve()
    }

    @Command
    fun cancelPeer(invoke: Invoke) {
        val args = invoke.parseArgs(PeerArgs::class.java)
        Notices.cancel(activity.applicationContext, args.peerId)
        invoke.resolve()
    }

    /** Whether the app is on screen (notifications follow "when focused"). */
    @Command
    fun appState(invoke: Invoke) {
        val result = JSObject()
        result.put("foreground", foreground)
        invoke.resolve(result)
    }

    private fun receiveShare(intent: Intent?) {
        val share = Share.parse(activity, intent) ?: return
        // Read once: a recreated activity must not share the same thing again.
        if (intent === activity.intent) activity.intent = Intent(Intent.ACTION_MAIN)
        synchronized(this) { pendingShare = share }
        shareHandler?.send(JSObject())
    }

    /** Rust's callback for "something was shared"; fires at once if pending. */
    @Command
    fun setShareHandler(invoke: Invoke) {
        val args = invoke.parseArgs(ShareHandlerArgs::class.java)
        shareHandler = args.handler
        if (synchronized(this) { pendingShare } != null) args.handler.send(JSObject())
        invoke.resolve()
    }

    /** Hands the pending share over (empty object when none) and forgets it. */
    @Command
    fun takeShare(invoke: Invoke) {
        val share = synchronized(this) { pendingShare.also { pendingShare = null } }
        invoke.resolve(share ?: JSObject())
    }

    // ------------------------------------------------- updates (T-1208)

    /** Installs a verified APK: "needs_permission" or "started". */
    @Command
    fun installApk(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(PathArgs::class.java)
            val result = JSObject()
            if (!Installer.canInstall(activity)) {
                Installer.openPermissionSettings(activity)
                result.put("status", "needs_permission")
            } else {
                Installer.install(activity.applicationContext, File(args.path))
                result.put("status", "started")
            }
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject(e.message ?: "install failed")
        }
    }

    override fun onDestroy() {
        multicastLock?.takeIf { it.isHeld }?.release()
        super.onDestroy()
    }

    companion object {
        /** Wi-Fi and Ethernet reach the LAN; cellular and VPN-only do not. */
        fun isLocal(caps: NetworkCapabilities): Boolean =
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }
}
