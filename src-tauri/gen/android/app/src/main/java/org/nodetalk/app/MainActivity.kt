package org.nodetalk.app

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.webkit.WebView
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  /** wry puts the WebView in place; an outdated one gets our screen (T-1109). */
  override fun setContentView(view: View?) {
    if (view is WebView && !WebViewCheck.supported(version)) {
      super.setContentView(outdatedScreen())
      return
    }
    super.setContentView(view)
  }

  private fun outdatedScreen(): View {
    val pad = dp(24)
    val title = TextView(this).apply {
      text = getString(R.string.webview_outdated_title)
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 22f)
      gravity = Gravity.CENTER
    }
    val body = TextView(this).apply {
      text = getString(
        R.string.webview_outdated_text,
        WebViewCheck.major(version)?.toString() ?: version,
        WebViewCheck.MIN_MAJOR
      )
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
      gravity = Gravity.CENTER
      setPadding(0, dp(16), 0, dp(24))
    }
    val update = Button(this).apply {
      text = getString(R.string.webview_outdated_update)
      setOnClickListener { openStore() }
    }
    return LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      gravity = Gravity.CENTER
      setPadding(pad, pad, pad, pad)
      setBackgroundColor(getColor(R.color.app_background))
      addView(title)
      addView(body)
      addView(update)
    }
  }

  private fun openStore() {
    val pkg = WebView.getCurrentWebViewPackage()?.packageName ?: "com.google.android.webview"
    val market = Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$pkg"))
    try {
      startActivity(market)
    } catch (e: Exception) {
      try {
        startActivity(
          Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=$pkg"))
        )
      } catch (e2: Exception) {
        // Neither a store nor a browser: the text already says what to do.
      }
    }
  }

  private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()
}
