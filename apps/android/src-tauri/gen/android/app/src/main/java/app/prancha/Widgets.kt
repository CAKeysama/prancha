package app.prancha

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.util.SizeF
import android.util.TypedValue
import android.view.View
import android.widget.RemoteViews
import java.util.concurrent.Executors
import kotlin.math.ceil
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

/** Os widgets que a pessoa pode pôr na tela inicial. Cada um é um `receiver` do AndroidManifest.xml. */
enum class WidgetKind(val provider: Class<out PranchaWidget>) {
  COVER(CoverWidget::class.java),
  STRIP(StripWidget::class.java),
  PANEL(PanelWidget::class.java),
  CAPSULE(CapsuleWidget::class.java),
  NEWS(NewsWidget::class.java),
  PAGE(PageWidget::class.java),
  SHELF(ShelfWidget::class.java),
  SUGGESTION(SuggestionWidget::class.java),
  DRAW(DrawWidget::class.java),
  WEEK(WeekWidget::class.java),
  CLOCK(ClockWidget::class.java),
}

/**
 * A base dos widgets. O desenho sai numa imagem ([WidgetArt]) porque o Android não deixa um widget usar a fonte do app nem
 * formas inclinadas; por cima dela ficam só as áreas de toque e as horas.
 */
abstract class PranchaWidget(private val kind: WidgetKind) : AppWidgetProvider() {
  override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = background {
    // O que está gravado pode ser de antes de o primeiro widget existir: o app só grava quando há algum.
    if (Widgets.outdated(context)) Widgets.reload(context)
    Widgets.show(context, kind, ids)
  }

  /** A pessoa mudou o tamanho. */
  override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) = background {
    Widgets.show(context, kind, intArrayOf(id))
  }

  override fun onDeleted(context: Context, ids: IntArray) = Widgets.forget(context, ids)

  override fun onReceive(context: Context, intent: Intent) {
    val id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
    when (intent.action) {
      Widgets.ANOTHER -> background {
        Widgets.turn(context, id)
        Widgets.show(context, kind, intArrayOf(id))
      }
      Widgets.FOLLOW -> background {
        Widgets.follow(context, intent.data?.lastPathSegment?.toLongOrNull())
        Widgets.show(context, kind, Widgets.ids(context, kind))
      }
      else -> super.onReceive(context, intent)
    }
  }

  /** Fora da thread principal, com o Android sabendo que ainda há trabalho. */
  private fun background(work: () -> Unit) {
    val pending = goAsync()
    Widgets.worker.execute {
      try {
        work()
      } catch (e: Throwable) {
        Log.w("Prancha", "widget $kind: $e")
      } finally {
        // `null` quando o chamado não veio de um aviso do Android.
        pending?.finish()
      }
    }
  }
}

class CoverWidget : PranchaWidget(WidgetKind.COVER)
class StripWidget : PranchaWidget(WidgetKind.STRIP)
class PanelWidget : PranchaWidget(WidgetKind.PANEL)
class CapsuleWidget : PranchaWidget(WidgetKind.CAPSULE)
class NewsWidget : PranchaWidget(WidgetKind.NEWS)
class PageWidget : PranchaWidget(WidgetKind.PAGE)
class ShelfWidget : PranchaWidget(WidgetKind.SHELF)
class SuggestionWidget : PranchaWidget(WidgetKind.SUGGESTION)
class DrawWidget : PranchaWidget(WidgetKind.DRAW)
class WeekWidget : PranchaWidget(WidgetKind.WEEK)
class ClockWidget : PranchaWidget(WidgetKind.CLOCK)

object Widgets {
  const val ANOTHER = "app.prancha.widget.ANOTHER"
  const val FOLLOW = "app.prancha.widget.FOLLOW"
  /** O que a `PranchaActivity` recebe de um widget. O destino vai no endereço do pedido (ShortcutsPlugin). */
  const val OPEN = "app.prancha.action.OPEN"

  private const val PREFERENCES = "widgets"
  private const val DATA_DIR = "dataDir"
  private const val FOLLOWED = "followed"
  private const val OUTDATED_MS = 60 * 60 * 1000L
  /** O desenho não precisa de mais do que isto por dp: a diferença não se vê, e a memória dos widgets tem limite. */
  private const val MAX_SCALE = 3f
  /** Quanto do limite de memória usar, a cada nova tentativa. */
  private val SHARES = listOf(1f, .5f, .25f, .1f)

  /** Um desenho de cada vez: dois ao mesmo tempo gravariam e leriam os mesmos arquivos. */
  val worker = Executors.newSingleThreadExecutor()

  private fun preferences(context: Context) = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)

  /** A pasta de dados que o Rust usa, avisada a cada abertura do app (BackgroundPlugin). */
  fun remember(context: Context, dataDir: String) = preferences(context).edit().putString(DATA_DIR, dataDir).apply()

  private fun dataDir(context: Context): String = preferences(context).getString(DATA_DIR, null) ?: context.applicationInfo.dataDir

  fun ids(context: Context, kind: WidgetKind): IntArray = AppWidgetManager.getInstance(context)?.getAppWidgetIds(ComponentName(context, kind.provider)) ?: IntArray(0)

  fun outdated(context: Context) = System.currentTimeMillis() - WidgetState.file(dataDir(context)).lastModified() !in 0..OUTDATED_MS

  /** O núcleo grava de novo o que os widgets mostram. Devolve se faltam capas que o app aberto pode buscar. */
  fun reload(context: Context): Boolean = try {
    PranchaNative.refreshWidgets(dataDir(context)).also { preferences(context).edit().remove(FOLLOWED).apply() }
  } catch (e: Throwable) {
    Log.w("Prancha", "widgets: $e")
    false
  }

  /** Quem saiu do app vai para a tela inicial: é a hora de os widgets mostrarem o que mudou. */
  fun leftApp(context: Context) {
    val app = context.applicationContext
    worker.execute { update(app) }
  }

  /** Relê os dados e redesenha todos os widgets. Sem nenhum na tela inicial, não faz nada. */
  fun update(context: Context) {
    try {
      val placed = WidgetKind.entries.map { it to ids(context, it) }.filter { it.second.isNotEmpty() }
      if (placed.isEmpty()) return
      val missing = reload(context)
      for ((kind, ids) in placed) show(context, kind, ids)
      if (missing && PranchaNative.fetchWidgetCovers(dataDir(context))) {
        for ((kind, ids) in placed) show(context, kind, ids)
      }
    } catch (e: Throwable) {
      Log.w("Prancha", "widgets: $e")
    }
  }

  fun turn(context: Context, id: Int) {
    val key = "turn-$id"
    preferences(context).run { edit().putInt(key, getInt(key, 0) + 1).apply() }
  }

  fun forget(context: Context, ids: IntArray) = preferences(context).edit().apply { ids.forEach { remove("turn-$it") } }.apply()

  /** Passa a acompanhar a obra. O botão vira um visto até os dados serem lidos de novo, e aí ela sai das recomendações. */
  fun follow(context: Context, id: Long?) {
    if (id == null || !PranchaNative.followFromWidget(dataDir(context), id)) return
    preferences(context).run { edit().putStringSet(FOLLOWED, getStringSet(FOLLOWED, emptySet())!! + id.toString()).apply() }
  }

  // O desenho na tela inicial ----------------------------------------------------------------------------------------

  fun show(context: Context, kind: WidgetKind, ids: IntArray) {
    val manager = AppWidgetManager.getInstance(context) ?: return
    val state = WidgetState.read(dataDir(context))
    val assets = WidgetAssets(context)
    for (id in ids) {
      try {
        val options = manager.getAppWidgetOptions(id)
        // O Android mede o limite de memória ao ligar. Quem aumentou a resolução da tela depois (a Samsung deixa) tem um
        // limite menor do que o da tela de agora, e o widget vai com menos detalhe.
        for (share in SHARES) {
          try {
            manager.updateAppWidget(id, views(context, kind, id, state, assets, options, share))
            break
          } catch (e: IllegalArgumentException) {
            if (share == SHARES.last()) throw e
          }
        }
      } catch (e: Exception) {
        Log.w("Prancha", "widget $kind não desenhado: $e")
      }
    }
  }

  /** Os tamanhos em que a tela inicial pode mostrar este widget: em pé, deitada e, nos dobráveis, em cada tela. */
  private fun sizes(options: Bundle): List<SizeF> {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      @Suppress("DEPRECATION")
      val exact = options.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES).orEmpty()
      if (exact.isNotEmpty()) return exact.filter { it.width > 0 && it.height > 0 }.distinct().take(4)
    }
    val narrow = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
    val broad = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH)
    val short = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT)
    val tall = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)
    // Em pé o widget é estreito e alto; deitado, largo e baixo.
    return listOf(SizeF(narrow.toFloat(), tall.toFloat()), SizeF(broad.toFloat(), short.toFloat())).filter { it.width > 0 && it.height > 0 }.distinct()
  }

  private fun views(context: Context, kind: WidgetKind, id: Int, state: WidgetState, assets: WidgetAssets, options: Bundle, share: Float): RemoteViews {
    val sizes = sizes(options).ifEmpty { listOf(SizeF(180f, 208f)) }
    val both = state.theme == "system" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    val metrics = context.resources.displayMetrics
    // O Android recusa um widget cujas imagens somem mais do que uma tela e meia. Fica uma folga.
    val budget = metrics.widthPixels.toFloat() * metrics.heightPixels * 1.2f * share / if (both) 2 else 1
    val area = sizes.fold(0f) { total, size -> total + size.width * size.height }
    val scale = min(min(metrics.density, MAX_SCALE), sqrt(budget / area))
    // Uma obra só para todos os tamanhos deste desenho.
    val drawn = state.draw.randomOrNull()
    val drawings = sizes.map { size -> size to view(context, kind, id, state, assets, size, scale, both, drawn) }
    if (drawings.size == 1) return drawings[0].second
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) return RemoteViews(drawings.toMap())
    return RemoteViews(drawings[1].second, drawings[0].second)
  }

  /** O tema do app. No automático, o do celular na hora do desenho; do Android 12 em diante vão os dois, e ele escolhe. */
  private fun dark(context: Context, theme: String) = when (theme) {
    "light" -> false
    "system" -> context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
    else -> true
  }

  fun corner(context: Context): Float {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return 28f
    val radius = context.resources.getDimension(android.R.dimen.system_app_widget_background_radius) / context.resources.displayMetrics.density
    return radius.coerceIn(12f, 28f)
  }

  /** Desenha o widget num tamanho. */
  fun paint(context: Context, kind: WidgetKind, state: WidgetState, assets: WidgetAssets, size: SizeF, scale: Float, palette: Palette, drawn: Work?, turn: Int = 0, followed: Set<Long> = emptySet(), now: Long = System.currentTimeMillis()): Pair<Bitmap, WidgetCanvas> {
    val bitmap = Bitmap.createBitmap(ceil(size.width * scale).toInt(), ceil(size.height * scale).toInt(), Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap).apply { scale(scale, scale) }
    val art = WidgetCanvas(canvas, size.width, size.height, palette, assets, corner(context))
    WidgetArt(art, state, now, turn, drawn, followed).draw(kind)
    return bitmap to art
  }

  private fun view(context: Context, kind: WidgetKind, id: Int, state: WidgetState, assets: WidgetAssets, size: SizeF, scale: Float, both: Boolean, drawn: Work?): RemoteViews {
    val preferences = preferences(context)
    val turn = preferences.getInt("turn-$id", 0)
    val followed = preferences.getStringSet(FOLLOWED, emptySet())!!.mapNotNull { it.toLongOrNull() }.toSet()
    val draw = { palette: Palette -> paint(context, kind, state, assets, size, scale, palette, drawn, turn, followed) }
    val views = RemoteViews(context.packageName, R.layout.widget)
    val dark = dark(context, state.theme)
    val (bitmap, art) = draw(if (dark && !both) Palette.DARK else Palette.LIGHT)
    if (both && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      views.setIcon(android.R.id.background, "setImageIcon", Icon.createWithBitmap(bitmap), Icon.createWithBitmap(draw(Palette.DARK).first))
    } else {
      views.setImageViewBitmap(android.R.id.background, bitmap)
    }
    val density = context.resources.displayMetrics.density
    val px = { dp: Float -> (dp * density).roundToInt() }
    for (clock in art.clocks) {
      val view = when (clock.part) {
        Clock.Part.HOUR -> R.id.widget_hour
        Clock.Part.MINUTE -> R.id.widget_minute
        Clock.Part.DATE -> R.id.widget_date
      }
      views.setViewVisibility(view, View.VISIBLE)
      views.setViewPadding(view, px(clock.rect.left), px(clock.rect.top), px(size.width - clock.rect.right), px(size.height - clock.rect.bottom))
      // Em dp, e não na escala de texto do aparelho: o espaço dos números é fixo.
      views.setTextViewTextSize(view, TypedValue.COMPLEX_UNIT_DIP, clock.size)
      val color = { palette: Palette -> if (clock.onAccent) 0xFFFFFFFF.toInt() else if (clock.part == Clock.Part.DATE) palette.muted else palette.text }
      if (both && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        views.setColorInt(view, "setTextColor", color(Palette.LIGHT), color(Palette.DARK))
      } else {
        views.setTextColor(view, color(if (dark) Palette.DARK else Palette.LIGHT))
      }
    }
    views.removeAllViews(R.id.widget_spots)
    for (spot in art.spots) {
      val area = RemoteViews(context.packageName, if (spot.round) R.layout.widget_spot_round else R.layout.widget_spot)
      // A área é o espaço que sobra dentro das margens: assim ela cai no lugar certo em qualquer versão do Android.
      area.setViewPadding(R.id.widget_spot_area, px(spot.rect.left).coerceAtLeast(0), px(spot.rect.top).coerceAtLeast(0), px(size.width - spot.rect.right).coerceAtLeast(0), px(size.height - spot.rect.bottom).coerceAtLeast(0))
      area.setContentDescription(R.id.widget_spot, spot.label)
      area.setOnClickPendingIntent(R.id.widget_spot, tap(context, kind, id, spot.action))
      views.addView(R.id.widget_spots, area)
    }
    return views
  }

  private fun tap(context: Context, kind: WidgetKind, id: Int, action: Action): PendingIntent {
    // Dois pedidos só são diferentes para o Android pela ação e pelo endereço.
    val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
    val broadcast = { name: String, path: String ->
      val intent = Intent(context, kind.provider).setAction(name).setData(Uri.parse("prancha-widget://$id/$path")).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
      PendingIntent.getBroadcast(context, 0, intent, flags)
    }
    return when (action) {
      is Action.Open -> {
        val intent = Intent(context, PranchaActivity::class.java).setAction(OPEN).setData(Uri.parse("prancha-widget:${action.target}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        PendingIntent.getActivity(context, 0, intent, flags)
      }
      is Action.Follow -> broadcast(FOLLOW, action.id.toString())
      Action.Another -> broadcast(ANOTHER, "")
    }
  }
}
