package app.prancha

import android.app.Application
import android.util.Log
import app.tauri.plugin.JSObject
import eu.kanade.tachiyomi.network.PranchaDns
import eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor
import org.json.JSONObject

/**
 * As extensões do Mihon sem a tela do app. O [MihonPlugin] só existe depois que a interface abre, e o WorkManager acorda o
 * processo sem ela: aqui as fontes pertencem ao processo, como no Mihon, em que o LibraryUpdateJob usa as mesmas do app.
 * O núcleo chama [call] pela JNI (crates/prancha-app/src/android.rs) só quando o plugin não está lá. Ficam de fora os
 * comandos que a verificação das obras acompanhadas não usa.
 */
class MihonBackground(application: Application) {
  init {
    MihonExtensions.init(application)
  }

  /** Os mesmos comandos do plugin. Devolve `{"ok": resposta}` ou `{"error": motivo}`: uma exceção não atravessa a JNI. */
  fun call(command: String, args: String): String {
    val answer = JSONObject()
    try {
      answer.put("ok", run(command, JSONObject(args)))
    } catch (e: Throwable) {
      Log.w("PranchaMihon", "falha na extensão, em segundo plano", e)
      answer.put("error", MihonPlugin.message(e))
    }
    return answer.toString()
  }

  private fun run(command: String, args: JSONObject): Any = when (command) {
    "warm" -> MihonExtensions.warm()
    "series" -> MihonExtensions.series(args.getString("source"), args.getString("url"))
    "details" -> MihonExtensions.details(args.getString("source"), args.getString("url"))
    "chapters" -> JSObject().put("items", MihonExtensions.chapters(args.getString("source"), args.getString("url")))
    "browse" -> MihonExtensions.browse(
      args.getString("source"), args.getString("kind"), args.optInt("page", 1), if (args.isNull("query")) "" else args.getString("query")
    )
    "dns" -> {
      PranchaDns.use(args.getString("provider"))
      JSObject().put("provider", PranchaDns.provider)
    }
    "autoVerify" -> {
      CloudflareInterceptor.enabled = args.getBoolean("enabled")
      JSObject().put("enabled", CloudflareInterceptor.enabled)
    }
    else -> throw UnsupportedOperationException("Isto só funciona com o Prancha aberto ($command).")
  }
}
