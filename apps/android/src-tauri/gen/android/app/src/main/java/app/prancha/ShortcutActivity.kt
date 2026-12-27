package app.prancha

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle

/** Os ícones do app: cada um é um `activity-alias` do AndroidManifest.xml, e só um fica ligado. */
enum class AppIcon(val action: String, private val alias: String) {
  BLUE("app.prancha.action.ICON_BLUE", "app.prancha.MainActivity"),
  LIGHT("app.prancha.action.ICON_LIGHT", "app.prancha.IconLight"),
  DARK("app.prancha.action.ICON_DARK", "app.prancha.IconDark");

  /** Liga este ícone e desliga os outros, sem fechar o app. A tela inicial do celular leva alguns segundos para mostrar. */
  fun use(context: Context) {
    // Este primeiro: se o Android parar no meio, sobra um ícone a mais, e nunca nenhum.
    val states = listOf(this to PackageManager.COMPONENT_ENABLED_STATE_ENABLED) +
      entries.filter { it != this }.map { it to PackageManager.COMPONENT_ENABLED_STATE_DISABLED }
    val manager = context.packageManager
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      // De uma vez só: a tela inicial recebe um aviso e troca o ícone no lugar.
      manager.setComponentEnabledSettings(
        states.map { (icon, state) ->
          PackageManager.ComponentEnabledSetting(ComponentName(context, icon.alias), state, PackageManager.DONT_KILL_APP)
        }
      )
    } else {
      for ((icon, state) in states) {
        manager.setComponentEnabledSetting(ComponentName(context, icon.alias), state, PackageManager.DONT_KILL_APP)
      }
    }
  }
}

/**
 * Recebe os atalhos do toque longo no ícone (res/xml/shortcuts_*.xml), sem tela própria. O Android abre um atalho fixo
 * limpando a tarefa em que ele cai; como esta Activity tem uma tarefa só dela, o app aberto continua onde estava.
 */
class ShortcutActivity : Activity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    val icon = AppIcon.entries.firstOrNull { it.action == intent.action }
    if (icon != null) {
      icon.use(this)
    } else {
      startActivity(Intent(this, PranchaActivity::class.java).setAction(intent.action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
    finish()
  }
}
