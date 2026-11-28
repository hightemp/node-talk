// T-1109: the UI needs Chromium 111 (PRD NFR: minimum WebView). Older
// Android System WebView versions get a native screen instead of a
// blank page.
package org.nodetalk.app

object WebViewCheck {
    const val MIN_MAJOR = 111

    /** Major version from a WebView versionName such as "111.0.5563.116". */
    fun major(versionName: String?): Int? =
        versionName?.trim()?.substringBefore('.')?.toIntOrNull()

    /** Unknown versions (no WebView info, vendor schemes) are let through. */
    fun supported(versionName: String?): Boolean =
        major(versionName)?.let { it >= MIN_MAJOR } ?: true
}
