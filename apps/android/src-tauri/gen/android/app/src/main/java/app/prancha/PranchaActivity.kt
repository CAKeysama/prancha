package app.prancha

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

/**
 * A tela do app. O nome `MainActivity` é de um dos ícones (AndroidManifest.xml), que pode estar desligado: para abrir o
 * app de dentro dele, use esta classe, e não `getLaunchIntentForPackage`.
 */
class PranchaActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    Exits.watch(this)
    enableEdgeToEdge()
    openedBy = intent.component?.className
    super.onCreate(savedInstanceState)
  }

  override fun onStop() {
    super.onStop()
    Widgets.leftApp(this)
  }

  override fun onDestroy() {
    openedBy = null
    super.onDestroy()
  }

  companion object {
    /** Por onde esta tela foi aberta: o nome de um dos ícones ou o desta classe. `null` quando não há tela aberta. */
    @Volatile var openedBy: String? = null
      private set
  }
}
