package app.prancha

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.view.View
import android.view.ViewTreeObserver
import android.view.inputmethod.InputMethodManager
import android.webkit.WebView
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/**
 * Os atalhos do ícone que abrem o app (Continuar lendo e Buscar obra) e os toques nos widgets, entregues à interface pelo Rust
 * (crates/prancha-app/src/android.rs). Os que trocam o ícone terminam na [ShortcutActivity], sem abrir o app.
 */
@TauriPlugin
class ShortcutsPlugin(private val activity: Activity) : Plugin(activity) {
  private var webView: WebView? = null
  private var chosen: Channel? = null
  private var pending: String? = null

  override fun load(webView: WebView) {
    this.webView = webView
    received(activity.intent)
  }

  override fun onNewIntent(intent: Intent) {
    received(intent)
  }

  /** O Rust chama uma vez, na abertura: cada atalho escolhido chega por este canal. */
  @Command
  fun watchShortcuts(invoke: Invoke) {
    val channel = invoke.parseArgs(WatchArgs::class.java).channel
    val waiting = synchronized(this) {
      chosen = channel
      pending.also { pending = null }
    }
    waiting?.let { channel.send(JSObject().put("shortcut", it)) }
    invoke.resolve()
  }

  /**
   * O WebView só abre o teclado num campo em que a pessoa tocou, e quem chega pelo atalho da busca ainda não tocou em nada.
   * Ao receber o foco do Android, o WebView pode focar o primeiro botão da página: a interface foca o campo de novo depois.
   */
  @Command
  fun showKeyboard(invoke: Invoke) {
    activity.runOnUiThread {
      val view = webView
      if (view == null) {
        invoke.resolve()
        return@runOnUiThread
      }
      whenWindowFocused(view) {
        view.requestFocus()
        view.post {
          (activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).showSoftInput(view, 0)
          invoke.resolve()
        }
      }
    }
  }

  /** O teclado só abre para a janela em foco, e o atalho chega antes de o app terminar de voltar para a tela. */
  private fun whenWindowFocused(view: View, action: () -> Unit) {
    if (view.hasWindowFocus()) {
      action()
      return
    }
    view.viewTreeObserver.addOnWindowFocusChangeListener(object : ViewTreeObserver.OnWindowFocusChangeListener {
      override fun onWindowFocusChanged(hasFocus: Boolean) {
        if (!hasFocus) return
        view.viewTreeObserver.removeOnWindowFocusChangeListener(this)
        action()
      }
    })
  }

  private fun received(intent: Intent?) {
    if (intent == null) return
    val shortcut = when (intent.action) {
      "app.prancha.action.CONTINUE" -> "continue"
      "app.prancha.action.SEARCH" -> "search"
      // Um toque num widget (Widgets.kt): o que abrir vem no endereço, como `prancha-widget:chapter:12`.
      Widgets.OPEN -> "open:" + intent.data?.schemeSpecificPart.orEmpty()
      else -> return
    }
    // Se a Activity for recriada (girar a tela), o mesmo atalho não vale de novo.
    intent.action = Intent.ACTION_MAIN
    // Nem quando a pessoa volta pelos apps recentes: aí o Android repete o último pedido.
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
    val channel = synchronized(this) { chosen ?: run { pending = shortcut; null } }
    channel?.send(JSObject().put("shortcut", shortcut))
  }
}
