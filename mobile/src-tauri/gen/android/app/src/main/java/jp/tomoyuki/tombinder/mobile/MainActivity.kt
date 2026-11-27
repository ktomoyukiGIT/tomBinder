package jp.tomoyuki.tombinder.mobile

// tomBinder Android 版の MainActivity（mobile/scripts/android_init.sh が gen/android に写す。1行目の package はそのとき足す）
//
// - 「すべてのファイルへのアクセス」（MANAGE_EXTERNAL_STORAGE）がなければ、起動時に設定の画面を開く
// - 画面（JavaScript）から許可の状態を見て、設定の画面を開けるよう、window.TBAndroid を用意する
// - 画面がステータスバー・ナビゲーションバー・キーボードの下に入らないよう、その分だけ余白を取る
// - その余白（ステータスバー・ナビゲーションバーの後ろ）を画面の帯と同じ色にし、時刻などの字の色を明るさに合わせる
//   （暗い表示のとき、白い帯に白い字で見えなくなっていた。2026-11-27）

import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { v, insets ->
      val b = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
      v.setPadding(b.left, b.top, b.right, b.bottom)
      WindowInsetsCompat.CONSUMED
    }
    applyBarColors(resources.configuration)
    if (!hasAllFiles()) openAllFilesSettings()
  }

  // 暗い表示への切り替え（uiMode）では作り直されないので、ここで色を合わせ直す
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    applyBarColors(newConfig)
  }

  /** ステータスバー・ナビゲーションバーの後ろを、画面の帯（style.css の --panel）と同じ色にする */
  fun applyBarColors(config: Configuration) {
    val night = (config.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
    val panel = if (night) 0xFF26262A.toInt() else 0xFFFFFFFF.toInt()
    findViewById<View>(android.R.id.content).setBackgroundColor(panel)
    window.decorView.setBackgroundColor(panel)
    // 3つのボタンのナビゲーションバーに Android が重ねる薄い幕を止め、帯の色をそのまま見せる
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) window.isNavigationBarContrastEnforced = false
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = !night // 明るい帯なら暗い字
      isAppearanceLightNavigationBars = !night
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(Bridge(), "TBAndroid")
  }

  fun hasAllFiles(): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.R || Environment.isExternalStorageManager()

  fun openAllFilesSettings() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
    try {
      startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:$packageName")))
    } catch (e: Exception) {
      startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
    }
  }

  inner class Bridge {
    @JavascriptInterface
    fun hasAllFiles(): Boolean = this@MainActivity.hasAllFiles()

    @JavascriptInterface
    fun openAllFilesSettings() {
      runOnUiThread { this@MainActivity.openAllFilesSettings() }
    }
  }
}
