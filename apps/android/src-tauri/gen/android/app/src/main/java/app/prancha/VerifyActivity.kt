package app.prancha

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import eu.kanade.tachiyomi.network.CloudflareChallenges
import eu.kanade.tachiyomi.network.NetworkHelper
import eu.kanade.tachiyomi.util.system.setDefaultSettings
import eu.kanade.tachiyomi.util.system.setUserAgent
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger

/**
 * A tela do site para a pessoa passar pela verificação anti-robô, como a janela do Windows. Abre quando a passagem
 * automática não deu (o site pediu um clique, ou ela está desligada). Quem responde é a pessoa, à mão. O navegador é o
 * do sistema, com o mesmo identificador, as mesmas dicas de cliente e os mesmos cookies que as extensões do Mihon
 * usam, então a liberação vale para elas. A tela fecha sozinha quando o site libera.
 *
 * O endereço aberto é o do pedido que o Cloudflare barrou, com o navegador e os cabeçalhos daquele pedido: a página
 * inicial muitas vezes abre sem verificação nenhuma, e aí o site nunca entrega a liberação. Pelo mesmo motivo, a
 * liberação antiga sai antes, como no Mihon: com ela no lugar, o site não mostra o desafio que daria uma nova.
 */
class VerifyActivity : Activity() {
  private lateinit var web: WebView
  private val poll = Handler(Looper.getMainLooper())
  private var url = ""
  private var before: String? = null

  @SuppressLint("SetJavaScriptEnabled")
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    val requested = intent.getStringExtra(URL).orEmpty()
    val challenge = CloudflareChallenges.forAddress(requested)
    url = challenge?.url ?: requested
    url.toHttpUrlOrNull()?.let(CloudflareChallenges::forget)
    before = MihonExtensions.clearance(url)
    val bar = LinearLayout(this).apply {
      orientation = LinearLayout.HORIZONTAL
      gravity = Gravity.CENTER_VERTICAL
      setPadding(32, 24, 16, 24)
      setBackgroundColor(Color.parseColor("#161B22"))
    }
    bar.addView(TextView(this).apply {
      text = "Confirme no site e toque em Pronto"
      setTextColor(Color.WHITE)
      textSize = 15f
    }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
    bar.addView(Button(this).apply {
      text = "Pronto"
      setOnClickListener { finish() }
    })
    web = WebView(this).apply {
      setDefaultSettings()
      setUserAgent(challenge?.userAgent ?: NetworkHelper.USER_AGENT)
      webViewClient = WebViewClient()
    }
    val root = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      fitsSystemWindows = true
      addView(bar, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
      addView(web, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
    }
    setContentView(root)
    if (url.startsWith("https://") || url.startsWith("http://")) web.loadUrl(url, challenge?.headers.orEmpty()) else finish()
    poll.postDelayed(object : Runnable {
      override fun run() {
        if (isFinishing) return
        if (released()) {
          finish()
        } else {
          poll.postDelayed(this, 500)
        }
      }
    }, 500)
  }

  /** Um cookie de liberação novo: o de antes pode ter vencido, e o site seguiria barrando com ele. */
  private fun released(): Boolean = MihonExtensions.clearance(url)?.let { it != before } ?: false

  override fun onDestroy() {
    poll.removeCallbacksAndMessages(null)
    CookieManager.getInstance().flush()
    val ticket = intent.getIntExtra(TICKET, -1)
    outcomes[ticket] = released()
    web.destroy()
    super.onDestroy()
    waiting.remove(ticket)?.countDown()
  }

  companion object {
    const val URL = "url"
    const val TICKET = "ticket"
    private val next = AtomicInteger()
    private val waiting = ConcurrentHashMap<Int, CountDownLatch>()
    private val outcomes = ConcurrentHashMap<Int, Boolean>()

    /** Quem abriu a tela espera neste trinco, que solta quando ela fecha. */
    fun waitFor(done: CountDownLatch): Int = next.incrementAndGet().also { waiting[it] = done }

    /** Se o site entregou uma liberação nova enquanto a tela estava aberta. */
    fun cleared(ticket: Int): Boolean = outcomes.remove(ticket) ?: false
  }
}
