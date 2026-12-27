package app.prancha

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

/**
 * A tela do app. O nome `MainActivity` é de um dos ícones (AndroidManifest.xml), que pode estar desligado: para abrir o
 * app de dentro dele, use esta classe, e não `getLaunchIntentForPackage`.
 */
class PranchaActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }
}
