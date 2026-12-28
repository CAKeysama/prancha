package app.prancha

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import android.os.Process
import android.util.Log
import androidx.annotation.RequiresApi
import app.tauri.plugin.JSObject
import java.io.File

/**
 * Como o processo do app terminou da última vez. O Android 11 ou mais novo guarda o motivo de cada encerramento; o que ele
 * não guarda é onde um erro do Kotlin aconteceu, e disso cuida o [watch]. Quem decide o que é queda é o Rust
 * (crates/prancha-core/src/exit_reason.rs).
 */
object Exits {
  private const val CRASH_FILE = "queda.txt"

  /** Uma linha do registro do Prancha é cortada em 2048 bytes. */
  private const val TRACE_MAX = 1600

  private var watching = false

  /** Antes de um erro não tratado encerrar o app, anota onde foi. O Android continua mostrando o aviso dele. */
  fun watch(context: Context) {
    if (watching) return
    watching = true
    val file = crashFile(context)
    val next = Thread.getDefaultUncaughtExceptionHandler()
    Thread.setDefaultUncaughtExceptionHandler { thread, error ->
      try {
        val cause = generateSequence(error) { it.cause }.take(20).last()
        file.writeText("${Process.myPid()}\n${cause.stackTraceToString().take(TRACE_MAX)}")
      } catch (_: Throwable) {
        // Guardar o erro não pode virar um segundo erro.
      }
      next?.uncaughtException(thread, error)
    }
  }

  /** O fim do processo [pid], aberto em [since] (milissegundos), ou `null` se ninguém guardou. */
  fun last(context: Context, pid: Int, since: Long): JSObject? {
    val crash = takeCrash(context, pid, since)
    val recorded = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) recorded(context, pid, since) else null
    if (crash == null) return recorded
    // Antes do Android 11, e se o Android ainda não anotou o motivo, o erro guardado basta: foi uma queda (REASON_CRASH).
    return (recorded ?: JSObject().put("reason", 4)).put("trace", crash)
  }

  private fun crashFile(context: Context) = File(context.noBackupFilesDir, CRASH_FILE)

  /** O erro que o [watch] anotou, se foi nesta sessão. O arquivo sai de qualquer jeito. */
  private fun takeCrash(context: Context, pid: Int, since: Long): String? {
    val file = crashFile(context)
    if (!file.exists()) return null
    return try {
      val (owner, trace) = file.readText().split("\n", limit = 2)
      trace.takeIf { owner == pid.toString() && file.lastModified() >= since }
    } catch (e: Exception) {
      Log.w("Prancha", "erro guardado da sessão anterior: $e")
      null
    } finally {
      file.delete()
    }
  }

  @RequiresApi(Build.VERSION_CODES.R)
  private fun recorded(context: Context, pid: Int, since: Long): JSObject? {
    if (pid <= 0) return null
    val manager = context.getSystemService(ActivityManager::class.java)
    // O número de um processo é reaproveitado: vale o primeiro fim depois da abertura da sessão.
    val info = manager.getHistoricalProcessExitReasons(context.packageName, pid, 0)
      .filter { it.timestamp >= since }
      .minByOrNull { it.timestamp } ?: return null
    return JSObject()
      .put("reason", info.reason)
      .put("status", info.status)
      .put("importance", info.importance)
      .put("description", info.description)
      .put("trace", if (info.reason == ApplicationExitInfo.REASON_ANR) stuckAt(info) else null as String?)
  }

  /** Num travamento, o Android guarda onde estava cada thread: aqui, só a da tela. */
  @RequiresApi(Build.VERSION_CODES.R)
  private fun stuckAt(info: ApplicationExitInfo): String? = try {
    info.traceInputStream?.bufferedReader()?.useLines { lines ->
      lines.dropWhile { !it.startsWith("\"main\"") }.takeWhile { it.isNotBlank() }.joinToString("\n").take(TRACE_MAX)
    }
  } catch (e: Exception) {
    Log.w("Prancha", "registro do travamento: $e")
    null
  }
}
