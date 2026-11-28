package org.nodetalk.app

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.webkit.WebView
import android.view.ViewGroup
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  /** Back goes to the UI (T-1106), which handles it ourselves below. */
  override val handleBackNavigation: Boolean = false

  /**
   * wry puts the WebView in place. An outdated one gets our screen
   * (T-1109); a supported one goes into a frame padded by the system bars,
   * the display cutout and the keyboard (T-1106), so the UI never sits
   * under them and shrinks while typing.
   */
  override fun setContentView(view: View?) {
    if (view !is WebView) {
      super.setContentView(view)
      return
    }
    if (!WebViewCheck.supported(version)) {
      super.setContentView(outdatedScreen())
      return
    }
    (view.parent as? ViewGroup)?.removeView(view)
    val frame = FrameLayout(this)
    frame.addView(view, FrameLayout.LayoutParams(MATCH, MATCH))
    ViewCompat.setOnApplyWindowInsetsListener(frame) { v, insets ->
      val i = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      v.setPadding(i.left, i.top, i.right, i.bottom)
      WindowInsetsCompat.CONSUMED
    }
    super.setContentView(frame)
  }

  /**
   * The back button or gesture first closes what the UI has open (dialog,
   * panel, chat); on the main screen the app goes to the background
   * instead of closing, so the core keeps running.
   */
  override fun onWebViewCreate(webView: WebView) {
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("window.nodetalkBack ? window.nodetalkBack() : false") {
          if (it != "true") moveTaskToBack(true)
        }
      }
    })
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

  private companion object {
    const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
  }

  private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()
}
