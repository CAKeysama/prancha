package app.prancha

import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import java.util.Calendar
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

private typealias Style = WidgetCanvas.Style

private val CREAM = 0xFFFFF3D6.toInt()
private val INK = 0xFF0D1117.toInt()

/**
 * O desenho de cada widget, no tamanho que a pessoa escolheu. Os de uma linha, duas, três e quatro têm arranjos próprios;
 * entre um tamanho e outro, as medidas acompanham a largura e a altura.
 *
 * @param turn quantas vezes a pessoa pediu outra recomendação
 * @param drawn a obra sorteada
 * @param followed as recomendações que a pessoa acabou de adicionar por aqui
 */
class WidgetArt(
  private val art: WidgetCanvas,
  private val state: WidgetState,
  private val now: Long,
  private val turn: Int = 0,
  private val drawn: Work? = null,
  private val followed: Set<Long> = emptySet(),
) {
  private val w = art.w
  private val h = art.h
  private val c = art.colors
  private val wide = art.wide
  private val rows = art.rows

  fun draw(kind: WidgetKind) {
    when (kind) {
      WidgetKind.COVER -> cover()
      WidgetKind.STRIP -> strip()
      WidgetKind.PANEL -> panel()
      WidgetKind.CAPSULE -> return capsule()
      WidgetKind.NEWS -> news()
      WidgetKind.PAGE -> page()
      WidgetKind.SHELF -> shelf()
      WidgetKind.SUGGESTION -> suggestion()
      WidgetKind.DRAW -> dice()
      WidgetKind.WEEK -> week()
      WidgetKind.CLOCK -> clock()
    }
    art.clip()
  }

  /** O widget inteiro abre algo. Os botões, desenhados depois, ficam por cima. */
  private fun all(target: String, label: String) = art.spot(0f, 0f, w, h, target, label)

  private fun nothing(label: String = "Abrir o Prancha") {
    art.box(c.surface)
    art.mark(w / 2, h / 2, min(44f, h * .4f))
    all("", label)
  }

  private fun continueLabel(work: Work) = "Continuar ${work.title}, ${work.name}"

  // 1. Capa ----------------------------------------------------------------------------------------------------------

  private fun cover() {
    val work = state.reading.firstOrNull() ?: return nothing()
    if (!wide) {
      art.box(Color.BLACK)
      art.cover(work.cover, work.title, 0f, 0f, w, h, focus = if (rows == 1) .3f else .2f)
      art.shade(0f, h * .4f, w, h * .6f)
      all(work.resume, continueLabel(work))
      val base = h - 29
      val progress = rows > 1 && work.pages > 0
      art.text(work.name, 16f, if (progress) base else h - 18, Style.LABEL, Color.WHITE, w - 90)
      if (progress) art.bar(16f, h - 18, w - 84, 4f, work.pageRatio, Color.WHITE, Color.WHITE, .3f)
      return art.play(work, w - 32, if (rows == 1) h - 34 else h - 32, 44f)
    }
    art.box(art.mood(work.cover))
    val bleed = rows >= 3
    val inset = if (bleed) 0f else min(14f, h * .1f)
    val height = h - inset * 2
    val width = min(height * .682f, w * .585f)
    art.cover(work.cover, work.title, inset, inset, width, height, if (bleed) 0f else 14f, .2f)
    all(work.resume, continueLabel(work))
    val x = inset + width + 20
    val room = w - x - 16
    if (rows == 1) {
      art.text(work.title, x, h / 2 - 4, Style.LABEL, CREAM, room - 62)
      art.text(listOf(work.label, work.pageText).filter { it.isNotEmpty() }.joinToString(", "), x, h / 2 + 16, Style.NOTE, 0xCCFFFFFF.toInt(), room - 62)
      return art.play(work, w - 40, h / 2, 48f)
    }
    val title = art.lines(work.name, Style.TITLE, room, 2)
    title.forEachIndexed { i, line -> art.text(line, x, 46f + i * 24, Style.TITLE, CREAM, room) }
    art.text(work.pageText, x, 46f + title.size * 24, Style.LABEL, 0xB3FFFFFF.toInt(), room)
    if (work.pages > 0) {
      if (room < 130) art.bar(x, 58f + title.size * 24, room, 5f, work.pageRatio, Color.WHITE, Color.WHITE, .22f)
      else if (bleed) art.bar(x, h * .616f, room, 5f, work.pageRatio, Color.WHITE, Color.WHITE, .22f)
      else art.bar(x, h - 42, room - 70, 5f, work.pageRatio, Color.WHITE, Color.WHITE, .22f)
    }
    art.play(work, w - 40, h - 42, if (bleed) 56f else 52f)
  }

  // 2. Faixa ---------------------------------------------------------------------------------------------------------

  private fun strip() {
    val first = state.reading.firstOrNull() ?: return nothing()
    art.box(c.surface)
    if (!wide && rows == 1) {
      art.cover(first.cover, first.title, 0f, 0f, 66f, h)
      art.text(first.name, 80f, h / 2 - 7, Style.LABEL, c.text, w - 92)
      art.bar(80f, h / 2 + 9, w - 96, 5f, first.pageRatio)
      return all(first.resume, continueLabel(first))
    }
    if (!wide) {
      val top = h - 86
      art.cover(first.cover, first.title, 0f, 0f, w, top, focus = .2f)
      all(first.resume, continueLabel(first))
      val lines = art.lines(first.title, Style.LABEL, w - 28, 2, first = w - 72)
      val base = top + if (lines.size == 1) 40 else 34
      lines.forEachIndexed { i, line -> art.text(line, 14f, base + i * 18, Style.LABEL, c.text, if (i == 0) w - 72 else w - 28) }
      art.bar(14f, h - 22, w - 28, 5f, first.pageRatio)
      return art.play(first, w - 32, top, 44f)
    }
    val gap = 12f
    val count = ((h + gap) / 110).roundToInt().coerceIn(1, state.reading.size)
    val height = (h - gap * (count - 1)) / count
    state.reading.take(count).forEachIndexed { i, work ->
      val y = i * (height + gap)
      if (i > 0) art.block(0f, y - gap, w, gap, c.ground)
      val side = min(height * .735f, w * .42f)
      art.cover(work.cover, work.title, 0f, y, side, height)
      art.spot(0f, y, w, height, work.resume, continueLabel(work))
      val x = side + 16
      val room = w - x - 80
      val middle = y + height / 2
      art.text(work.title, x, middle - 17, Style.LABEL, c.text, room)
      art.text(work.label.ifEmpty { work.pageText }, x, middle + 3, Style.NOTE, c.muted, room)
      art.bar(x, middle + 19, room, 5f, work.pageRatio)
      art.play(work, w - 38, middle, 48f)
    }
  }

  // 3. Quadro --------------------------------------------------------------------------------------------------------

  /** A página onde a leitura parou, no quadro que melhor preenche o espaço. Sem ela no aparelho, a capa. */
  private fun scene(work: Work, shape: Path, bounds: RectF) {
    val panel = state.panel
    val image = art.assets.image(panel?.file) ?: return art.cover(work.cover, work.title, shape, .25f)
    val target = bounds.width() / bounds.height()
    val best = panel!!.panels.maxByOrNull { (_, _, pw, ph) ->
      val ratio = pw * image.width / (ph * image.height)
      // Quanto do quadro continua visível, e o tamanho dele: um quadrinho mínimo ficaria borrado.
      min(ratio / target, target / ratio) * kotlin.math.sqrt(pw * ph)
    }
    val source = best?.let { (px, py, pw, ph) -> 
      // Um pouco para dentro: a borda do quadro e a calha branca não aparecem.
      val inset = .02f * min(pw * image.width, ph * image.height)
      RectF(px * image.width + inset, py * image.height + inset, (px + pw) * image.width - inset, (py + ph) * image.height - inset)
    }
    art.picture(image, shape, bounds, if (source == null) .12f else .35f, source)
  }

  private fun panel() {
    val work = state.reading.firstOrNull() ?: return nothing()
    art.box(c.raised)
    val all = RectF(0f, 0f, w, h)
    scene(work, art.polygon(0f, 0f, w, 0f, w, h, 0f, h), all)
    val shade = if (rows == 1) h * .55f else 100f
    art.shade(0f, h - shade, w, shade)
    all(work.resume, continueLabel(work))
    val button = if (rows == 1) (if (wide) 48f else 40f) else if (wide) 54f else 44f
    if (wide || rows > 1) art.text(work.name, if (wide) 20f else 16f, h - 25 + if (rows == 1) 5 else 0, Style.LABEL, Color.WHITE, w - button - 50)
    art.block(0f, h - 4, w, 4f, Color.WHITE, 0f, .25f)
    art.block(0f, h - 4, w * work.pageRatio, 4f, c.link)
    art.play(work, w - button / 2 - 14, if (rows == 1) h / 2 else h - button / 2 - 16, button, Color.WHITE, INK)
  }

  // 6. Cápsula -------------------------------------------------------------------------------------------------------

  private fun ringed(work: Work, x: Float, y: Float, size: Float, thickness: Float) {
    art.ring(x, y, size, thickness, work.pageRatio)
    art.roundCover(work, x, y, size - thickness * 2 - 6)
  }

  private fun capsule() {
    val first = state.reading.firstOrNull()
    if (rows == 1) {
      // Uma pílula no meio da linha, e não uma caixa: o resto do espaço fica transparente.
      val height = min(h, 78f)
      val y = (h - height) / 2
      art.box(c.surface)
      if (first == null) {
        art.mark(w / 2, h / 2, 34f)
        all("", "Abrir o Prancha")
      } else {
        val ring = height - 14
        ringed(first, height / 2, h / 2, ring, 5f)
        all(first.resume, continueLabel(first))
        val x = height + 6
        val room = w - x - if (wide) 82 else 20
        val note = if (wide) listOf(first.label, first.pageText).filter { it.isNotEmpty() }.joinToString(", ") else first.pageText
        val title = if (wide) first.title else first.name
        if (note.isEmpty()) {
          art.text(title, x, h / 2 + 5, Style.LABEL, c.text, room)
        } else {
          art.text(title, x, h / 2 - 4, Style.LABEL, c.text, room)
          art.text(note, x, h / 2 + 15, Style.NOTE, c.muted, room)
        }
        if (wide) art.play(first, w - height / 2, h / 2, height - 26)
      }
      return art.clip(art.pill(0f, y, w, height))
    }
    if (first == null) {
      nothing()
      return art.clip()
    }
    art.box(c.surface)
    // Os anéis dividem o espaço por igual, com as duas linhas de texto embaixo de cada um.
    val columns = if (wide) (w / 124).roundToInt().coerceAtMost(state.reading.size) else 1
    val lines = if (rows >= 3 && wide && state.reading.size > columns) 2 else 1
    val works = state.reading.take(columns * lines)
    val text = 42f
    val column = (w - 24) / columns
    val row = h / lines
    val size = min(column - 10, min(row - text - 36, 200f))
    val top = (row - size - text) / 2
    works.forEachIndexed { i, work ->
      val x = 12 + column * (i % columns + .5f)
      val y = row * (i / columns)
      ringed(work, x, y + top + size / 2, size, if (columns == 1) 8f else 7f)
      art.text(work.name, x, y + top + size + 24, Style.LABEL, c.text, column - 6, Paint.Align.CENTER)
      art.text(work.pageText, x, y + top + size + 42, Style.NOTE, c.muted, column - 6, Paint.Align.CENTER)
      art.spot(12 + column * (i % columns), y, column, row, work.resume, continueLabel(work))
    }
    art.clip()
  }

  // 8. Capítulos novos -----------------------------------------------------------------------------------------------

  private fun ago(at: Long): String {
    val hours = (now - at) / 3_600_000
    val days = dayOf(now) - dayOf(at)
    return when {
      hours < 1 -> "agora"
      days <= 0 || hours < 6 -> "$hours h"
      days == 1 -> "ontem"
      else -> "$days d"
    }
  }

  private fun chapters(work: Work) = if (work.fresh > 1) "${work.name} e mais ${work.fresh - 1}" else work.name

  private fun news() {
    art.box(c.surface)
    val news = state.news
    if (news.isEmpty()) {
      val size = min(56f, h * .56f)
      art.disc(w / 2, h / 2, size / 2, c.raised)
      art.icon(R.drawable.widget_check, w / 2, h / 2, size * .46f, c.muted)
      return all("", "Nenhum capítulo novo")
    }
    if (!wide) {
      all("news", if (state.newsTotal == 1) "1 obra com capítulos novos" else "${state.newsTotal} obras com capítulos novos")
      val total = state.newsTotal.coerceAtMost(99).toString()
      val one = rows == 1
      art.text(total, 18f, if (one) h / 2 + 15 else 58f, Style.NUMBER, c.text, w)
      // As capas em leque: a primeira por cima, como uma pilha de revistas.
      val shown = news.take(3)
      val left = if (one) 18 + art.width(total, Style.NUMBER) + 12 else 16f
      val width = if (one) min(min(58f, h - 34) * .66f, (w - left - 16) * .5f) else min((h - 100) * .66f, (w - left - 16) * .62f)
      val height = width / .66f
      val step = if (shown.size > 1) min((w - left - 16 - width) / (shown.size - 1), width + 6) else 0f
      val y = if (one) (h - height) / 2 else h - 16 - height
      val start = if (one) w - 16 - width - step * (shown.size - 1) else left
      for (i in shown.indices.reversed()) {
        val work = shown[i]
        val x = start + step * i
        if (step < width + 6) art.block(x - 3, y - 3, width + 6, height + 6, c.surface, 13f)
        art.cover(work.cover, work.title, x, y, width, height, 10f)
      }
      return
    }
    if (rows == 1) {
      val work = news.first()
      val height = h - 24
      val width = min(height * .682f, 64f)
      art.cover(work.cover, work.title, 12f, 12f, width, height, 10f)
      all(work.work, "${work.title}, ${chapters(work)}")
      val more = state.newsTotal - 1
      val room = w - width - 28 - if (more > 0) 76 else 16
      art.text(work.title, width + 28, h / 2 - 4, Style.LABEL, c.text, room)
      art.text(chapters(work), width + 28, h / 2 + 16, Style.NOTE, c.link, room)
      if (more > 0) {
        art.block(w - 64, h / 2 - 15, 48f, 30f, c.accent, 15f)
        art.text("+$more", w - 40, h / 2 + 5, Style.LABEL, Color.WHITE, 44f, Paint.Align.CENTER)
        art.spots += Spot(RectF(w - 72, 0f, w, h), Action.Open("news"), "Mais $more obras com capítulos novos")
      }
      return
    }
    val count = ((h - 14) / 100).roundToInt().coerceAtLeast(2)
    val gap = 8f
    val row = (h - 28 + gap) / count
    val height = row - gap
    val width = height * .682f
    news.take(count).forEachIndexed { i, work ->
      val y = 14 + i * row
      art.cover(work.cover, work.title, 14f, y, width, height, 12f)
      val x = width + 29
      val time = ago(work.seenAt)
      val room = w - x - 28 - art.width(time, Style.NOTE)
      art.text(work.title, x, y + height / 2 - 5, Style.LABEL, c.text, room)
      art.text(chapters(work), x, y + height / 2 + 15, Style.NOTE, c.link, room)
      art.text(time, w - 16, y + height / 2 + 4, Style.NOTE, c.muted, 80f, Paint.Align.RIGHT)
      art.spot(0f, y - gap / 2, w, row, work.work, "${work.title}, ${chapters(work)}")
    }
  }

  // 11. Prancha ------------------------------------------------------------------------------------------------------

  /** Os quadros da página, de 0 a 100 na largura e na altura. O primeiro é a leitura atual. */
  private fun grid(count: Int): List<FloatArray> {
    val whole = listOf(floatArrayOf(0f, 0f, 100f, 0f, 100f, 100f, 0f, 100f))
    val sizes = when {
      rows == 1 && wide -> listOf(4, 3, 2, 1)
      rows == 1 -> listOf(3, 2, 1)
      rows == 2 || !wide -> listOf(3, 2, 1)
      else -> listOf(6, 3, 2, 1)
    }
    return when (val panels = sizes.first { it <= count }) {
      1 -> whole
      6 -> if (rows == 3) listOf(
        floatArrayOf(0f, 0f, 66.3f, 0f, 60.1f, 58.3f, 0f, 58.3f),
        floatArrayOf(68f, 0f, 100f, 0f, 100f, 28.1f, 65f, 28.1f),
        floatArrayOf(64.8f, 30.1f, 100f, 30.1f, 100f, 58.3f, 61.8f, 58.3f),
        floatArrayOf(0f, 60.3f, 29.2f, 60.3f, 33.7f, 100f, 0f, 100f),
        floatArrayOf(30.9f, 60.3f, 67.4f, 60.3f, 62.9f, 100f, 35.4f, 100f),
        floatArrayOf(69.1f, 60.3f, 100f, 60.3f, 100f, 100f, 64.6f, 100f),
      ) else listOf(
        floatArrayOf(0f, 0f, 66.3f, 0f, 57.9f, 54.4f, 0f, 54.4f),
        floatArrayOf(68f, 0f, 100f, 0f, 100f, 26.5f, 63.9f, 26.5f),
        floatArrayOf(63.7f, 27.9f, 100f, 27.9f, 100f, 54.4f, 59.6f, 54.4f),
        floatArrayOf(0f, 55.8f, 29.2f, 55.8f, 36f, 100f, 0f, 100f),
        floatArrayOf(30.9f, 55.8f, 67.4f, 55.8f, 60.7f, 100f, 37.6f, 100f),
        floatArrayOf(69.1f, 55.8f, 100f, 55.8f, 100f, 100f, 62.4f, 100f),
      )
      else -> if (rows == 1) {
        // Colunas inclinadas, com a calha entre elas.
        val gutter = 6f / (w - 16) * 100
        val lean = 9f / (w - 16) * 100
        val width = (100 - gutter * (panels - 1)) / panels
        (0 until panels).map { i ->
          val a = i * (width + gutter)
          val b = a + width
          floatArrayOf(a, 0f, b, 0f, if (i < panels - 1) b - lean else 100f, 100f, if (i > 0) a - lean else 0f, 100f)
        }
      } else if (wide) {
        if (panels == 2) listOf(floatArrayOf(0f, 0f, 60f, 0f, 53.4f, 100f, 0f, 100f), floatArrayOf(61.7f, 0f, 100f, 0f, 100f, 100f, 55.1f, 100f))
        else listOf(
          floatArrayOf(0f, 0f, 60.1f, 0f, 53.4f, 100f, 0f, 100f),
          floatArrayOf(61.8f, 0f, 100f, 0f, 100f, 48.4f, 58.5f, 48.4f),
          floatArrayOf(58.3f, 51.6f, 100f, 51.6f, 100f, 100f, 55.1f, 100f),
        )
      } else {
        if (panels == 2) listOf(floatArrayOf(0f, 0f, 100f, 0f, 100f, 52f, 0f, 58.3f), floatArrayOf(0f, 61.4f, 100f, 55.1f, 100f, 100f, 0f, 100f))
        else listOf(
          floatArrayOf(0f, 0f, 100f, 0f, 100f, 52f, 0f, 58.3f),
          floatArrayOf(0f, 61.4f, 51.2f, 58.2f, 43.9f, 100f, 0f, 100f),
          floatArrayOf(54.9f, 58f, 100f, 55.2f, 100f, 100f, 47.6f, 100f),
        )
      }
    }
  }

  private fun page() {
    val works = (state.reading + state.shelf).distinctBy { it.work }
    if (works.isEmpty()) return nothing()
    art.box(c.ground)
    val edge = 8f
    val width = w - edge * 2
    val height = h - edge * 2
    val corner = Path().apply { addRoundRect(RectF(edge, edge, w - edge, h - edge), art.corner - edge, art.corner - edge, Path.Direction.CW) }
    val inReading = state.reading.map { it.work }.toSet()
    grid(works.size).forEachIndexed { i, points ->
      val work = works[i]
      val shape = art.polygon(*FloatArray(points.size) { if (it % 2 == 0) edge + points[it] / 100 * width else edge + points[it] / 100 * height })
      shape.op(corner, Path.Op.INTERSECT)
      val bounds = RectF().also { shape.computeBounds(it, true) }
      val reading = work.work in inReading
      if (i == 0 && reading && rows > 1) scene(work, shape, bounds) else art.cover(work.cover, work.title, shape, titled = i > 0)
      art.spots += Spot(bounds, Action.Open(if (reading) work.resume else work.work), if (reading) continueLabel(work) else work.title)
      if (i == 0 && reading && rows > 1) {
        // O botão fica no canto que a inclinação deixa livre.
        val right = edge + points[4] / 100 * width
        val bottom = if (wide) bounds.bottom else edge + points[5] / 100 * height
        if (wide) {
          art.canvas.save()
          art.canvas.clipPath(shape)
          art.shade(bounds.left, bounds.bottom - 82, bounds.width(), 82f)
          art.canvas.restore()
          art.text(work.name, edge + 14, bottom - 18, Style.LABEL, Color.WHITE, right - edge - 80)
        }
        val size = if (wide) 44f else 36f
        art.play(work, right - size / 2 - if (wide) 8 else 10, bottom - size / 2 - 8, size)
      } else if (work.fresh > 0 && rows > 1) {
        val text = "+${work.fresh.coerceAtMost(99)}"
        val tag = art.width(text, Style.TAG) + 18
        // Encostada no lado reto do quadro: do outro, a inclinação cortaria a etiqueta.
        val atRight = points[2] >= 99.9f
        val x = if (atRight) bounds.right - tag - 9 else bounds.left + 10
        art.block(x, bounds.top + 10, tag, 24f, c.accent, 12f)
        art.text(text, x + tag / 2, bounds.top + 26, Style.TAG, Color.WHITE, tag, Paint.Align.CENTER)
      }
    }
  }

  // 12. Estante ------------------------------------------------------------------------------------------------------

  private fun shelf() {
    if (state.shelf.isEmpty()) return nothing()
    art.box(c.surface)
    val inset = 14f
    val columns = when {
      rows == 1 -> (w / 61).roundToInt()
      !wide -> 2
      rows == 3 -> (w / 93).roundToInt()
      else -> (w / 124).roundToInt()
    }.coerceAtLeast(2)
    val lines = when {
      rows == 1 -> 1
      !wide -> if (rows == 4) 3 else 2
      else -> if (rows == 2) 1 else 2
    }
    val gap = if (rows == 1) 7f else 10f
    val under = if (rows == 1 || !wide) 10f else 13f
    val bar = if (rows == 1 || !wide) 4f else 5f
    val width = (w - inset * 2 - gap * (columns - 1)) / columns
    val below = if (rows == 1) 8f else 12f
    val height = (h - inset * 2 - below * (lines - 1)) / lines - under
    val works = state.shelf.take(columns * lines)
    works.forEachIndexed { i, work ->
      val line = i / columns
      // Uma linha que não enche fica no meio.
      val inLine = min(columns, works.size - line * columns)
      val start = (w - inLine * width - (inLine - 1) * gap) / 2
      val x = (if (works.size < columns) start else inset) + (i % columns) * (width + gap)
      val y = inset + line * (height + under + below)
      art.cover(work.cover, work.title, x, y, width, height, if (rows == 1) 9f else 12f, titled = true)
      art.bar(x, y + height + under - bar, width, bar, work.read)
      art.spot(x - gap / 2, y - below / 2, width + gap, height + under + below, work.work, work.title)
    }
  }

  // 15. Recomendado --------------------------------------------------------------------------------------------------

  private fun suggestion() {
    val picks = state.suggestions
    if (picks.isEmpty()) return nothing()
    val pick = picks[turn.mod(picks.size)]
    val target = "series:${pick.id}"
    val mood = art.mood(pick.cover)
    val add = { x: Float, y: Float, size: Float ->
      val added = pick.id in followed
      art.button(if (added) R.drawable.widget_check else R.drawable.widget_plus, x, y, size, if (added) null else Action.Follow(pick.id), if (added) "${pick.title} já está na biblioteca" else "Acompanhar ${pick.title}", CREAM, mood)
    }
    val another = { x: Float, y: Float, size: Float, ground: Int, opacity: Float ->
      art.button(R.drawable.widget_refresh, x, y, size, Action.Another, "Outra recomendação", ground, CREAM, opacity)
    }
    val genres = pick.genres.take(2).joinToString(", ")
    art.box(mood)
    if (!wide && rows == 1) {
      art.cover(pick.cover, pick.title, art.polygon(w * .5f, 0f, w, 0f, w, h, w * .38f, h))
      all(target, pick.title)
      return add(38f, h / 2, 44f)
    }
    if (!wide) {
      art.cover(pick.cover, pick.title, 0f, 0f, w, h, focus = .1f)
      art.shade(0f, h - 130, w, 130f)
      all(target, pick.title)
      art.text(pick.title, 16f, h - 72, Style.LABEL, Color.WHITE, w - 32)
      add(38f, h - 38, 44f)
      return another(w - 38, h - 38, 44f, mood, .9f)
    }
    if (rows == 1 && w < 330) {
      val side = h * .72f
      art.cover(pick.cover, pick.title, art.polygon(0f, 0f, side + 10, 0f, side - 8, h, 0f, h))
      all(target, pick.title)
      val room = w - side - 22 - 72
      val lines = art.lines(pick.title, Style.LABEL, room, 2)
      lines.forEachIndexed { i, line -> art.text(line, side + 22, h / 2 + 5 - (lines.size - 1) * 9 + i * 18, Style.LABEL, CREAM, room) }
      return add(w - 38, h / 2, 48f)
    }
    if (rows == 1) {
      art.cover(pick.cover, pick.title, art.polygon(w - 220, 0f, w - 118, 0f, w - 136, h, w - 238, h))
      all(target, pick.title)
      val room = w - 238 - 30
      val lines = art.lines(pick.title, Style.LABEL, room, 2)
      val top = h / 2 - 4 - (lines.size - 1) * 9
      lines.forEachIndexed { i, line -> art.text(line, 20f, top + i * 18, Style.LABEL, CREAM, room) }
      art.text(genres, 20f, top + lines.size * 18 + 2, Style.NOTE, 0xB3FFFFFF.toInt(), room)
      add(w - 90, h / 2, 48f)
      return another(w - 34, h / 2, 48f, Color.WHITE, .14f)
    }
    // Com três linhas ou mais, as próximas recomendações aparecem embaixo.
    val others = if (rows >= 3 && picks.size > 3) (1..3).map { picks[(turn + it).mod(picks.size)] } else emptyList()
    val gap = 6f
    val height = if (others.isEmpty()) h else (h - gap) * .62f
    // A capa inteira na altura do widget, com o corte inclinado dos quadros.
    val small = w < 330
    val side = min(height * .72f, w * if (small) .4f else .5f)
    art.cover(pick.cover, pick.title, art.polygon(w - side, 0f, w, 0f, w, height, w - side - 26, height), .15f)
    art.spot(0f, 0f, w, height, target, pick.title)
    val room = w - side - 26 - 22 - 12
    val size = if (small) 17f else Style.TITLE.size
    val lines = art.lines(pick.title, Style.TITLE, room, if (height > 180) 3 else 2, size)
    lines.forEachIndexed { i, line -> art.text(line, 22f, 43f + i * 24, Style.TITLE, CREAM, room, size = size) }
    art.text(genres, 22f, 43f + lines.size * 24 - 3, Style.NOTE, 0xB3FFFFFF.toInt(), room)
    add(46f, height - 46, 48f)
    another(104f, height - 46, 48f, Color.WHITE, .14f)
    if (others.isEmpty()) return
    art.block(0f, height, w, h - height, c.ground)
    val width = (w - gap * 2) / 3
    others.forEachIndexed { i, other ->
      art.cover(other.cover, other.title, i * (width + gap), height + gap, width, h - height - gap, focus = .2f, titled = true)
      art.spot(i * (width + gap), height + gap, width, h - height - gap, "series:${other.id}", other.title)
    }
  }

  // 16. Sorteio ------------------------------------------------------------------------------------------------------

  private fun dice() {
    art.box(c.accent)
    val tile = { x: Float, y: Float, width: Float, height: Float, opacity: Float -> art.block(x, y, width, height, Color.WHITE, 10f, opacity) }
    val ink = c.accent
    val roll = { x: Float, y: Float, size: Float, action: Action, label: String ->
      art.button(R.drawable.widget_dices, x, y, size, action, label, Color.WHITE, ink, iconSize = size * .48f)
    }
    if (wide && rows > 1 && drawn != null) {
      val inset = 14f
      val height = h - inset * 2
      val width = min(height * .682f, w * .54f)
      art.cover(drawn.cover, drawn.title, inset, inset, width, height, 14f, .2f)
      art.spot(0f, 0f, inset + width, h, drawn.work, drawn.title)
      val x = inset + width + 10
      val room = w - x - inset
      val play = { px: Float, py: Float, size: Float -> art.button(R.drawable.widget_play, px, py, size, Action.Open(drawn.resume), "Ler ${drawn.title}", Color.WHITE, ink) }
      if (rows == 2 && w >= 330) {
        val half = (room - 8) / 2
        tile(x, inset, half, height, .16f)
        tile(x + half + 8, inset, half, height, .1f)
        val size = min(half - 14, 72f)
        play(x + half / 2, h / 2, size * .8f)
        roll(x + half * 1.5f + 8, h / 2, size, Action.Another, "Sortear outra")
      } else {
        val half = (height - 8) / 2
        tile(x, inset, room, half, .16f)
        tile(x, inset + half + 8, room, half, .1f)
        val size = min(min(room, half) - 24, 96f)
        play(x + room / 2, inset + half / 2, size * .78f)
        roll(x + room / 2, inset + half * 1.5f + 8, size, Action.Another, "Sortear outra")
      }
      return
    }
    // Nos tamanhos pequenos o dado já abre a obra sorteada. A próxima é sorteada quando a pessoa volta.
    val action = Action.Open(drawn?.work ?: "")
    val label = if (drawn == null) "Abrir o Prancha" else "Sortear uma obra"
    if (rows == 1) {
      val height = h - 24
      val half = (height - 8) / 2
      var center = w / 2
      if (wide) {
        val side = (w - 40) * .45f
        val middle = (w - 40) * .27f
        val last = w - 40 - side - middle
        tile(12f, 12f, side, height, .16f)
        tile(20 + side, 12f, middle, height, .1f)
        center = 20 + side + middle / 2
        tile(28 + side + middle, 12f, last, half, .16f)
        tile(28 + side + middle, 20 + half, last, half, .1f)
      } else {
        val side = (w - 32) / 2
        tile(12f, 12f, side, height, .16f)
        tile(20 + side, 12f, side, half, .16f)
        tile(20 + side, 20 + half, side, half, .1f)
      }
      roll(center, h / 2, min(64f, h - 28), action, label)
    } else {
      val side = (w - 36) / 2
      val half = (h - 36) / 2
      tile(14f, 14f, side, h - 28, .16f)
      tile(22 + side, 14f, side, half, .16f)
      tile(22 + side, 22 + half, side, half, .1f)
      roll(w / 2, h / 2, min(min(w, h) * .47f, 110f), action, label)
    }
    art.spots.add(0, Spot(RectF(0f, 0f, w, h), action, label))
  }

  // 17. Semana -------------------------------------------------------------------------------------------------------

  /** O dia no calendário do aparelho, contado de forma que dias seguidos são números seguidos. */
  private fun dayOf(at: Long): Int {
    val calendar = Calendar.getInstance().apply { timeInMillis = at }
    val offset = calendar.get(Calendar.ZONE_OFFSET) + calendar.get(Calendar.DST_OFFSET)
    return Math.floorDiv(at + offset, 86_400_000L).toInt()
  }

  /** De segunda (0) a domingo (6). O dia 0 da conta foi uma quinta. */
  private fun weekday(day: Int) = Math.floorMod(day + 3, 7)

  private fun week() {
    art.box(c.surface)
    val today = dayOf(now)
    val monday = today - weekday(today)
    // A última leitura do dia é a que aparece.
    val read = state.moments.sortedBy { it.at }.associate { dayOf(it.at) to it.cover }
    val letters = listOf("S", "T", "Q", "Q", "S", "S", "D")
    val slot = { day: Int, shape: Path ->
      if (day in read) art.cover(read[day], "", shape) else art.shape(shape, if (day > today) c.ground else c.raised)
    }
    val count = (0..6).count { monday + it in read }
    val summary = if (count == 1) "1 dia de leitura nesta semana" else "$count dias de leitura nesta semana"
    all("", summary)
    val inset = if (wide) 18f else 14f
    val step = (w - inset * 2) / 7
    if (wide && rows >= 3) {
      val calendar = Calendar.getInstance().apply { timeInMillis = now }
      val first = today - calendar.get(Calendar.DAY_OF_MONTH) + 1
      val length = calendar.getActualMaximum(Calendar.DAY_OF_MONTH)
      val before = weekday(first)
      val lines = (before + length + 6) / 7
      val row = (h - 36 - 12) / lines
      letters.forEachIndexed { i, letter -> letter(letter, inset + step * (i + .5f), 26f, i == weekday(today)) }
      for (day in 0 until length) {
        val x = inset + step * ((before + day) % 7)
        val y = 36 + row * ((before + day) / 7)
        slot(first + day, slant(x + 2, y, step - 7, row - 6, 7f))
      }
      return
    }
    val text = rows > 1 || wide
    val top = if (!wide && rows > 1) 84f else if (rows > 1) 16f else if (wide) 12f else 18f
    val bottom = if (text) h - 30 - (if (rows > 1) 6 else 0) else h - 18
    if (!wide && rows > 1) {
      art.text("$count", 18f, 60f, Style.NUMBER, c.text, w)
      art.text(if (count == 1) "dia" else "dias", 18 + art.width("$count", Style.NUMBER) + 6, 60f, Style.LABEL, c.muted, w)
    }
    val lean = if (!wide) 6f else if (rows > 1) 16f else 8f
    for (i in 0..6) {
      val x = inset + step * i
      slot(monday + i, slant(x, top, step - if (wide) 5 else 4, bottom - top, lean))
      if (text) letter(letters[i], x + (step - 4) / 2 - lean / 4, h - 14, i == weekday(today))
    }
  }

  private fun letter(text: String, x: Float, y: Float, today: Boolean) = art.text(text, x, y, Style.TAG, if (today) c.link else c.muted, 30f, Paint.Align.CENTER)

  private fun slant(x: Float, y: Float, width: Float, height: Float, lean: Float) =
    art.polygon(x + lean / 2, y, x + width + lean / 2, y, x + width - lean / 2, y + height, x - lean / 2, y + height)

  // 18. Relógio ------------------------------------------------------------------------------------------------------

  private fun clock() {
    art.box(c.ground)
    val work = state.reading.firstOrNull()
    all(work?.resume ?: "", work?.let(::continueLabel) ?: "Abrir o Prancha")
    val edge = 8f
    val width = w - edge * 2
    val height = h - edge * 2
    val radius = max(4f, art.corner - edge)
    val corner = Path().apply { addRoundRect(RectF(edge, edge, w - edge, h - edge), radius, radius, Path.Direction.CW) }
    val piece = { points: FloatArray ->
      art.polygon(*FloatArray(points.size) { edge + points[it] }).apply { op(corner, Path.Op.INTERSECT) }
    }
    val time = { part: Clock.Part, x: Float, y: Float, wd: Float, ht: Float, size: Float ->
      art.clocks += Clock(part, RectF(edge + x, edge + y, edge + x + wd, edge + y + ht), size, part == Clock.Part.MINUTE)
    }
    val image = { shape: Path ->
      if (work != null) {
        art.cover(work.cover, work.title, shape)
      } else {
        art.shape(shape, c.surface)
        val bounds = RectF().also { shape.computeBounds(it, true) }
        art.mark(bounds.centerX(), bounds.centerY(), min(36f, bounds.height() * .3f))
      }
    }
    if (!wide && rows > 1) {
      val y = height * .52f
      val gap = 6f
      art.shape(piece(floatArrayOf(0f, 0f, width, 0f, width, y - gap - 7, 0f, y - gap + 7)), c.raised)
      art.shape(piece(floatArrayOf(0f, y + 7, width, y - 7, width, height, 0f, height)), c.accent)
      val size = min(width * .44f, y * .72f)
      time(Clock.Part.HOUR, 0f, 0f, width, y - gap, size)
      return time(Clock.Part.MINUTE, 0f, y, width, height - y, size)
    }
    if (!wide) {
      val half = width / 2
      art.shape(piece(floatArrayOf(0f, 0f, half + 2, 0f, half - 8, height, 0f, height)), c.raised)
      art.shape(piece(floatArrayOf(half + 8, 0f, width, 0f, width, height, half - 2, height)), c.accent)
      val size = min(width * .28f, height * .56f)
      time(Clock.Part.HOUR, 0f, 0f, half - 3, height, size)
      return time(Clock.Part.MINUTE, half + 3, 0f, half - 3, height, size)
    }
    if (rows >= 3) {
      val y = height * .5f
      val half = width / 2
      art.shape(piece(floatArrayOf(0f, 0f, half + 7, 0f, half - 13, y - 6, 0f, y - 6)), c.raised)
      art.shape(piece(floatArrayOf(half + 13, 0f, width, 0f, width, y - 6, half - 7, y - 6)), c.accent)
      val size = min(width * .25f, y * .58f)
      time(Clock.Part.HOUR, 0f, 0f, half - 3, y - 22, size)
      time(Clock.Part.MINUTE, half + 3, 0f, half - 3, y - 22, size)
      time(Clock.Part.DATE, 18f, y - 34, half - 36, 20f, 12.5f)
      val picture = piece(floatArrayOf(0f, y, width, y, width, height, 0f, height))
      if (work == null) return image(picture)
      scene(work, picture, RectF(edge, edge + y, edge + width, edge + height))
      art.canvas.save()
      art.canvas.clipPath(picture)
      art.shade(edge, h - edge - 80, width, 80f)
      art.canvas.restore()
      art.text(work.name, edge + 16, h - edge - 18, Style.LABEL, Color.WHITE, width - 90)
      return art.play(work, w - edge - 34, h - edge - 34, 48f)
    }
    val lean = if (rows == 1) 10f else 24f
    // Horas e minutos do mesmo tamanho, e a capa no que sobra.
    val panel = if (rows == 1) width * .3f else width * .375f
    val gap = 6f
    art.shape(piece(floatArrayOf(0f, 0f, panel + lean / 2, 0f, panel - lean / 2, height, 0f, height)), c.raised)
    art.shape(piece(floatArrayOf(panel + gap + lean / 2, 0f, panel * 2 + gap - lean / 2 + lean, 0f, panel * 2 + gap - lean / 2, height, panel + gap - lean / 2, height)), c.accent)
    image(piece(floatArrayOf(panel * 2 + gap * 2 + lean / 2, 0f, width, 0f, width, height, panel * 2 + gap * 2 - lean / 2, height)))
    val size = min(panel * .62f, height * .6f)
    val bottom = if (rows == 1) 0f else 24f
    time(Clock.Part.HOUR, 0f, 0f, panel, height - bottom, size)
    time(Clock.Part.MINUTE, panel + gap, 0f, panel, height - bottom, size)
    if (rows > 1) time(Clock.Part.DATE, 18f, height - 38, panel - 24, 20f, 12.5f)
  }
}
