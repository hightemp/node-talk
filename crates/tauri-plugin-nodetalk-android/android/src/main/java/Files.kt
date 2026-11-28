// File helpers for Android (T-1104): content:// imports, opening files in
// other apps, copying into a document the user picked, the downloads dir.
package org.nodetalk.android

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import java.io.File
import java.util.UUID

object Files {
    fun authority(context: Context) = context.packageName + ".nodetalk.files"

    /** A name safe to use as one path component. */
    fun safeName(raw: String?): String {
        val name = (raw ?: "").replace(Regex("[/\\\\\\u0000-\\u001f]"), "_").trim().trimStart('.')
        return name.ifEmpty { "file" }.take(200)
    }

    data class Imported(val path: String, val name: String, val size: Long)

    /** Copies a content:// document into the cache so the core can read it. */
    fun import(context: Context, uri: Uri): Imported {
        val resolver: ContentResolver = context.contentResolver
        var name: String? = null
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) name = c.getString(0)
        }
        val dir = File(context.cacheDir, "import/" + UUID.randomUUID().toString())
        dir.mkdirs()
        val target = File(dir, safeName(name ?: uri.lastPathSegment))
        val input = resolver.openInputStream(uri) ?: throw IllegalStateException("cannot read $uri")
        input.use { src -> target.outputStream().use { dst -> src.copyTo(dst) } }
        return Imported(target.absolutePath, target.name, target.length())
    }

    /** Copies a local file into a document (from the "save as" picker). */
    fun copyTo(context: Context, path: String, uri: Uri) {
        val out = context.contentResolver.openOutputStream(uri, "w")
            ?: throw IllegalStateException("cannot write $uri")
        File(path).inputStream().use { src -> out.use { dst -> src.copyTo(dst) } }
    }
}
