package app.prancha

import android.content.Intent
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge

/**
 * A tela do app. O nome `MainActivity` é de um dos ícones (AndroidManifest.xml), que pode estar desligado: para abrir o
 * app de dentro dele, use esta classe, e não `getLaunchIntentForPackage`.
 */
class PranchaActivity : TauriActivity() {
  private var webView: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    if (keptForDownloads) startOver()
    Exits.watch(this)
    enableEdgeToEdge()
    openedBy = intent.component?.className
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    this.webView = webView
  }

  override fun onStop() {
    super.onStop()
    Widgets.leftApp(this)
  }

  override fun onDestroy() {
    openedBy = null
    // Tirado dos recentes com downloads correndo: o serviço segura o processo, e a fila continua sem a tela.
    if (DownloadService.running) keptForDownloads = true
    super.onDestroy()
    if (keptForDownloads) {
      // Sem a tela, a página só ocuparia memória.
      webView?.let {
        (it.parent as? ViewGroup)?.removeView(it)
        it.destroy()
      }
      webView = null
    }
  }

  /**
   * Quando a tela é destruída, o Tauri encerra o processo, a não ser que o Android vá criá-la de novo por uma mudança de
   * configuração. É assim que ele deixa o núcleo e as extensões do Mihon funcionando para os downloads.
   */
  override fun isChangingConfigurations(): Boolean = keptForDownloads || super.isChangingConfigurations()

  /**
   * O app volta depois de os downloads terem ficado sem a tela. Os plugins ainda estão presos à tela que saiu, então ele
   * abre num processo novo, com o mesmo pedido. Os downloads continuam de onde estavam, com as páginas já baixadas.
   */
  private fun startOver(): Nothing {
    stopService(Intent(this, DownloadService::class.java))
    PranchaNative.closeSession()
    startActivity(Intent(intent).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
    Runtime.getRuntime().exit(0)
    throw IllegalStateException("o processo já encerrou")
  }

  companion object {
    /** Por onde esta tela foi aberta: o nome de um dos ícones ou o desta classe. `null` quando não há tela aberta. */
    @Volatile var openedBy: String? = null
      private set

    /** A tela saiu, e o processo ficou só pelos downloads. */
    private var keptForDownloads = false
  }
}
