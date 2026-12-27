package app.prancha

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.text.TextPaint
import android.text.TextUtils

/** As cores do app (apps/desktop/src/styles/index.css) que os widgets usam. */
class Palette(val ground: Int, val surface: Int, val raised: Int, val text: Int, val muted: Int, val accent: Int, val link: Int) {
  companion object {
    val DARK = Palette(0xFF0D1117.toInt(), 0xFF161B22.toInt(), 0xFF21262D.toInt(), 0xFFF0F6FC.toInt(), 0xFF9BA5B0.toInt(), 0xFF1F6FEB.toInt(), 0xFF58A6FF.toInt())
    val LIGHT = Palette(0xFFF6F8FA.toInt(), 0xFFFFFFFF.toInt(), 0xFFEAEEF2.toInt(), 0xFF1F2328.toInt(), 0xFF59636E.toInt(), 0xFF0969DA.toInt(), 0xFF0969DA.toInt())
  }
}

/** O que os desenhos de uma atualização têm em comum: as fontes e as imagens já abertas. */
class WidgetAssets(private val context: Context) {
  val medium: Typeface = font("medium")
  val semibold: Typeface = font("semibold")
  val bold: Typeface = font("bold")
  private val images = HashMap<String, Bitmap?>()

  private fun font(weight: String) = try {
    Typeface.createFromAsset(context.assets, "fonts/hanken_$weight.ttf")
  } catch (e: RuntimeException) {
    Typeface.DEFAULT_BOLD
  }

  fun icon(id: Int) = context.getDrawable(id)!!.mutate()

  /** Uma imagem do aparelho, com no máximo uns 1100 px de lado. `null` quando ela não existe mais ou não abre. */
  fun image(path: String?): Bitmap? {
    if (path == null) return null
    return images.getOrPut(path) {
      val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
      BitmapFactory.decodeFile(path, bounds)
      var sample = 1
      while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= 700) sample *= 2
      BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
    }
  }
}

/** Uma parte do widget que responde ao toque. */
class Spot(val rect: RectF, val action: Action, val label: String, val round: Boolean = false)

sealed class Action {
  /** Abre o app: `chapter:12`, `read:3`, `series:9`, `comic:3`, ou vazio para só abrir. */
  data class Open(val target: String) : Action()

  /** Passa a acompanhar uma obra recomendada. */
  data class Follow(val id: Long) : Action()

  /** Mostra outra recomendação, ou sorteia outra obra. */
  object Another : Action()
}

/** Onde o relógio escreve por cima do desenho: só o próprio Android consegue virar o minuto na hora. */
class Clock(val part: Part, val rect: RectF, val size: Float, val onAccent: Boolean) {
  enum class Part { HOUR, MINUTE, DATE }
}

/** Uma tela do tamanho do widget. Tudo em dp; o desenho sai na escala da imagem. */
class WidgetCanvas(val canvas: Canvas, val w: Float, val h: Float, val colors: Palette, val assets: WidgetAssets, val corner: Float) {
  val spots = mutableListOf<Spot>()
  val clocks = mutableListOf<Clock>()

  /** Duas colunas da tela inicial, ou mais. */
  val wide = w >= 250

  /** Quantas linhas da tela inicial o widget ocupa, pelo jeito dele: as células mudam de um celular para outro. */
  val rows = when {
    h < 150 -> 1
    h < 265 -> 2
    h < 375 -> 3
    else -> 4
  }

  private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
  private val type = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG or Paint.LINEAR_TEXT_FLAG)

  enum class Style(val size: Float) { LABEL(15f), TITLE(20f), NOTE(12.5f), NUMBER(44f), TAG(12f) }

  private fun fill(color: Int, opacity: Float = 1f) = paint.apply {
    reset()
    flags = Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG
    this.color = color
    alpha = (Color.alpha(color) * opacity).toInt()
  }

  fun box(color: Int) = canvas.drawColor(color)

  fun block(x: Float, y: Float, width: Float, height: Float, color: Int, radius: Float = 0f, opacity: Float = 1f) =
    canvas.drawRoundRect(x, y, x + width, y + height, radius, radius, fill(color, opacity))

  fun shape(points: Path, color: Int, opacity: Float = 1f) = canvas.drawPath(points, fill(color, opacity))

  fun disc(x: Float, y: Float, radius: Float, color: Int, opacity: Float = 1f) = canvas.drawCircle(x, y, radius, fill(color, opacity))

  fun bar(x: Float, y: Float, width: Float, height: Float, value: Float, track: Int = colors.raised, color: Int = colors.accent, trackOpacity: Float = 1f) {
    block(x, y, width, height, track, height / 2, trackOpacity)
    if (value > 0) block(x, y, maxOf(height, width * value.coerceIn(0f, 1f)), height, color, height / 2)
  }

  fun ring(x: Float, y: Float, size: Float, thickness: Float, value: Float) {
    val r = (size - thickness) / 2
    fill(colors.raised).apply { style = Paint.Style.STROKE; strokeWidth = thickness }
    canvas.drawCircle(x, y, r, paint)
    paint.color = colors.accent
    canvas.drawArc(x - r, y - r, x + r, y + r, -90f, 360 * value.coerceIn(0f, 1f), false, paint)
  }

  /** Escurece de cima para baixo, para o texto branco aparecer sobre qualquer capa. */
  fun shade(x: Float, y: Float, width: Float, height: Float) {
    fill(Color.BLACK).shader = LinearGradient(0f, y, 0f, y + height, 0x0005070A, 0xDB05070A.toInt(), Shader.TileMode.CLAMP)
    canvas.drawRect(x, y, x + width, y + height, paint)
  }

  private fun prepare(style: Style, color: Int, size: Float) = type.apply {
    typeface = when (style) {
      Style.NOTE -> assets.medium
      Style.LABEL, Style.TAG -> assets.semibold
      Style.TITLE, Style.NUMBER -> assets.bold
    }
    textSize = size
    this.color = color
    textAlign = Paint.Align.LEFT
  }

  fun width(text: String, style: Style, size: Float = style.size) = prepare(style, 0, size).measureText(text)

  /** Uma linha, com reticências quando passa de `max`. `y` é a base das letras. */
  fun text(text: String, x: Float, y: Float, style: Style, color: Int, max: Float, align: Paint.Align = Paint.Align.LEFT, size: Float = style.size) {
    if (max <= 0) return
    prepare(style, color, size)
    val line = TextUtils.ellipsize(text, type, max, TextUtils.TruncateAt.END).toString()
    val left = when (align) {
      Paint.Align.LEFT -> x
      Paint.Align.CENTER -> x - type.measureText(line) / 2
      Paint.Align.RIGHT -> x - type.measureText(line)
    }
    canvas.drawText(line, left, y, type)
  }

  /** O texto em até `count` linhas, cortado entre palavras. */
  fun lines(text: String, style: Style, max: Float, count: Int, size: Float = style.size, first: Float = max): List<String> {
    prepare(style, 0, size)
    val lines = mutableListOf<String>()
    var rest = text.trim()
    while (rest.isNotEmpty() && lines.size < count) {
      val room = if (lines.isEmpty()) first else max
      if (lines.size == count - 1 || type.measureText(rest) <= room) {
        lines += rest
        break
      }
      val fits = type.breakText(rest, true, room, null).coerceAtLeast(1)
      val space = if (rest.getOrNull(fits) == ' ') fits else rest.lastIndexOf(' ', fits - 1)
      val cut = if (space > 0) space else fits
      lines += rest.substring(0, cut).trim()
      rest = rest.substring(cut).trim()
    }
    return lines
  }

  /** Um caminho de cantos retos. */
  fun polygon(vararg points: Float) = Path().apply {
    moveTo(points[0], points[1])
    for (i in 2 until points.size step 2) lineTo(points[i], points[i + 1])
    close()
  }

  private fun round(rect: RectF, radius: Float) = Path().apply { addRoundRect(rect, radius, radius, Path.Direction.CW) }

  /** A imagem preenchendo a forma, cortada no que sobrar. `focus`: que altura da imagem aparece quando sobra altura. */
  fun picture(image: Bitmap, shape: Path, bounds: RectF, focus: Float = .3f, source: RectF? = null) {
    val from = source ?: RectF(0f, 0f, image.width.toFloat(), image.height.toFloat())
    val scale = maxOf(bounds.width() / from.width(), bounds.height() / from.height())
    val matrix = Matrix()
    matrix.setScale(scale, scale)
    // Da parte pedida, o que cabe; do resto da imagem, só o que faltar para preencher.
    val left = (bounds.left - (from.width() * scale - bounds.width()) / 2 - from.left * scale)
    val top = (bounds.top - (from.height() * scale - bounds.height()) * focus - from.top * scale)
    matrix.postTranslate(left, top)
    fill(Color.BLACK).shader = BitmapShader(image, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply { setLocalMatrix(matrix) }
    canvas.drawPath(shape, paint)
  }

  /** A capa numa forma qualquer. Sem capa, a forma fica com a cor de fundo e o começo do título. */
  fun cover(cover: String?, title: String, shape: Path, focus: Float = .3f, titled: Boolean = false) {
    val bounds = RectF()
    shape.computeBounds(bounds, true)
    val image = assets.image(cover)
    if (image != null) {
      picture(image, shape, bounds, focus)
      return
    }
    shape(shape, colors.raised)
    val room = minOf(bounds.width(), bounds.height())
    if (titled && bounds.width() >= 100 && bounds.height() >= 100) {
      val lines = lines(title, Style.LABEL, bounds.width() - 24, 4)
      lines.forEachIndexed { i, line -> text(line, bounds.left + 12, bounds.top + 26 + i * 19, Style.LABEL, colors.text, bounds.width() - 24) }
    } else {
      val size = (room * .42f).coerceIn(12f, 34f)
      text(title.trim().take(1).uppercase(), bounds.centerX(), bounds.centerY() + size * .36f, Style.TITLE, colors.muted, room, Paint.Align.CENTER, size)
    }
  }

  fun cover(cover: String?, title: String, x: Float, y: Float, width: Float, height: Float, radius: Float = 0f, focus: Float = .3f, titled: Boolean = false) =
    cover(cover, title, round(RectF(x, y, x + width, y + height), radius), focus, titled)

  fun roundCover(work: Work, x: Float, y: Float, size: Float) = cover(work.cover, work.title, x - size / 2, y - size / 2, size, size, size / 2, .25f)

  fun icon(id: Int, x: Float, y: Float, size: Float, color: Int, opacity: Float = 1f) {
    val icon = assets.icon(id)
    icon.setTint(color)
    icon.alpha = (255 * opacity).toInt()
    // O desenho do ícone mede em inteiros: na escala dele, para não perder a posição.
    canvas.save()
    canvas.translate(x - size / 2, y - size / 2)
    canvas.scale(size / 96, size / 96)
    icon.setBounds(0, 0, 96, 96)
    icon.draw(canvas)
    canvas.restore()
  }

  fun button(id: Int, x: Float, y: Float, size: Float, action: Action?, label: String, ground: Int = colors.accent, color: Int = Color.WHITE, opacity: Float = 1f, iconSize: Float = size * .42f) {
    disc(x, y, size / 2, ground, opacity)
    icon(id, x, y, iconSize, color)
    // O alvo do toque tem pelo menos 48 dp, como o Android recomenda.
    val reach = maxOf(size, 48f) / 2
    if (action != null) spots += Spot(RectF(x - reach, y - reach, x + reach, y + reach), action, label, round = true)
  }

  fun play(work: Work, x: Float, y: Float, size: Float, ground: Int = colors.accent, color: Int = Color.WHITE) =
    button(R.drawable.widget_play, x, y, size, Action.Open(work.resume), "Continuar ${work.title}", ground, color)

  fun spot(x: Float, y: Float, width: Float, height: Float, target: String, label: String) {
    spots += Spot(RectF(x, y, x + width, y + height), Action.Open(target), label)
  }

  /** A marca do Prancha: o que aparece enquanto não há o que mostrar. */
  fun mark(x: Float, y: Float, size: Float, color: Int = colors.muted, opacity: Float = .55f) {
    val u = size / 27
    block(x - 13 * u, y - 13.5f * u, 12 * u, 27 * u, color, 2 * u, opacity)
    block(x + 1 * u, y - 13.5f * u, 12 * u, 12.4f * u, color, 2 * u, opacity)
    block(x + 1 * u, y + 1.5f * u, 12 * u, 12 * u, color, 2 * u, opacity * .72f)
  }

  /** Recorta o widget nos cantos arredondados. */
  fun clip(shape: Path) {
    val outside = Path().apply {
      addRect(-1f, -1f, w + 1, h + 1, Path.Direction.CW)
      op(shape, Path.Op.DIFFERENCE)
    }
    fill(Color.BLACK).xfermode = PorterDuffXfermode(PorterDuff.Mode.CLEAR)
    canvas.drawPath(outside, paint)
  }

  fun clip() = clip(round(RectF(0f, 0f, w, h), corner))

  fun pill(x: Float, y: Float, width: Float, height: Float) = round(RectF(x, y, x + width, y + height), height / 2)

  /** Uma cor escura tirada da capa, para o fundo combinar com ela e o texto claro aparecer. */
  fun mood(cover: String?): Int {
    val image = assets.image(cover) ?: return 0xFF20265C.toInt()
    val small = Bitmap.createScaledBitmap(image, 12, 16, true)
    // A cor que ocupa mais espaço, e não a média: azul com amarelo daria marrom. Cada faixa de matiz soma vermelho, verde, azul e peso.
    val hues = Array(12) { FloatArray(4) }
    val hsv = FloatArray(3)
    for (i in 0 until 12 * 16) {
      val color = small.getPixel(i % 12, i / 12)
      Color.colorToHSV(color, hsv)
      // O branco do papel e o preto do traço quase não contam.
      val weight = .01f + if (hsv[1] > .25f && hsv[2] > .15f) 1f else 0f
      val hue = hues[(hsv[0] / 30).toInt().coerceIn(0, 11)]
      hue[0] += Color.red(color) * weight
      hue[1] += Color.green(color) * weight
      hue[2] += Color.blue(color) * weight
      hue[3] += weight
    }
    val (red, green, blue, total) = hues.maxByOrNull { it[3] }!!
    Color.RGBToHSV((red / total).toInt(), (green / total).toInt(), (blue / total).toInt(), hsv)
    hsv[1] = (hsv[1] * 1.15f).coerceAtMost(.62f)
    hsv[2] = .4f
    return Color.HSVToColor(hsv)
  }
}
