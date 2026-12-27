package app.prancha

import java.io.File
import org.json.JSONArray
import org.json.JSONObject

/** Uma obra num widget. O núcleo escreve (crates/prancha-core/src/widgets.rs), e lá está o que é cada campo. */
class Work(
  val work: String,
  val resume: String,
  val title: String,
  val label: String,
  val page: Int,
  val pages: Int,
  val read: Float,
  val fresh: Int,
  val cover: String?,
  val seenAt: Long,
) {
  /** O capítulo, ou o título quando a obra não tem número. */
  val name get() = label.ifEmpty { title }

  /** Quanto do capítulo ou do arquivo foi lido. */
  val pageRatio get() = if (pages > 0) (page.toFloat() / pages).coerceIn(0f, 1f) else 0f

  val pageText get() = if (pages > 0) "$page de $pages" else ""
}

class Pick(val id: Long, val title: String, val genres: List<String>, val cover: String?)

class Moment(val at: Long, val cover: String?)

/** A página onde a leitura parou, com os quadros dela em `[x, y, largura, altura]` de 0 a 1. */
class Panel(val file: String, val panels: List<FloatArray>)

/** O que os widgets mostram: o `widgets/estado.json` da pasta de dados. */
class WidgetState(
  val theme: String,
  val reading: List<Work>,
  val news: List<Work>,
  val newsTotal: Int,
  val shelf: List<Work>,
  val draw: List<Work>,
  val suggestions: List<Pick>,
  val moments: List<Moment>,
  val panel: Panel?,
) {
  companion object {
    fun file(dataDir: String) = File(dataDir, "widgets/estado.json")

    /** Sem o arquivo, ou com um que não dá para ler, os widgets aparecem vazios. */
    fun read(dataDir: String): WidgetState {
      val json = try {
        JSONObject(file(dataDir).readText())
      } catch (e: Exception) {
        JSONObject()
      }
      return parse(json)
    }

    fun parse(json: JSONObject) = WidgetState(
      theme = json.optString("theme", "dark"),
      reading = json.list("reading", ::work),
      news = json.list("news", ::work),
      newsTotal = json.optInt("news_total"),
      shelf = json.list("shelf", ::work),
      draw = json.list("draw", ::work),
      suggestions = json.list("suggestions") { Pick(it.optLong("id"), it.optString("title"), it.optJSONArray("genres").texts(), it.text("cover")) },
      moments = json.list("moments") { Moment(it.optLong("at"), it.text("cover")) },
      panel = json.optJSONObject("panel")?.let { panel ->
        val rects = panel.optJSONArray("panels") ?: JSONArray()
        Panel(panel.optString("file"), (0 until rects.length()).map { i -> FloatArray(4) { rects.getJSONArray(i).getDouble(it).toFloat() } })
      },
    )

    private fun work(json: JSONObject) = Work(
      work = json.optString("work"),
      resume = json.optString("resume"),
      title = json.optString("title"),
      label = json.optString("label"),
      page = json.optInt("page"),
      pages = json.optInt("pages"),
      read = json.optDouble("read", 0.0).toFloat(),
      fresh = json.optInt("fresh"),
      cover = json.text("cover"),
      seenAt = json.optLong("seenAt"),
    )

    private fun <T> JSONObject.list(name: String, read: (JSONObject) -> T): List<T> {
      val items = optJSONArray(name) ?: return emptyList()
      return (0 until items.length()).mapNotNull { items.optJSONObject(it) }.map(read)
    }

    /** O `optString` do Android devolve o texto "null" para um campo nulo. */
    private fun JSONObject.text(name: String): String? = if (isNull(name)) null else optString(name).ifEmpty { null }

    private fun JSONArray?.texts(): List<String> = if (this == null) emptyList() else (0 until length()).map { optString(it) }
  }
}
