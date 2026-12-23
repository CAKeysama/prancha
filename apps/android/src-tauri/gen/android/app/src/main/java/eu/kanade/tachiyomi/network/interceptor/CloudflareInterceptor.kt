package eu.kanade.tachiyomi.network.interceptor

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import eu.kanade.tachiyomi.network.AndroidCookieJar
import eu.kanade.tachiyomi.network.CloudflareChallenges
import eu.kanade.tachiyomi.util.system.setDefaultSettings
import eu.kanade.tachiyomi.util.system.setUserAgent
import eu.kanade.tachiyomi.util.system.toWebViewHeaders
import okhttp3.HttpUrl
import okhttp3.Interceptor
import okhttp3.Request
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write

/**
 * Adaptado do CloudflareInterceptor do Mihon (Apache-2.0). Quando o Cloudflare pede a verificação, o site abre no
 * navegador do sistema, fora da tela, com o mesmo pedido, e o próprio navegador passa pelo desafio que não pede clique.
 * Com a liberação nova, o pedido segue. Quem resolve é o navegador, como no Mihon e na passagem automática do
 * computador; se o site pedir um clique, ou a opção estiver desligada, a verificação fica para a pessoa
 * ("Verificar no site", VerifyActivity).
 *
 * Diferenças do Mihon: a opção "Passar sozinho pela verificação" das Fontes de leitura liga e desliga ([enabled]); a
 * ponte com a página é sempre a interface JavaScript (a do mundo isolado pede um androidx.webkit mais novo); e, sem
 * liberação, o erro é o que o núcleo traduz para "verificação anti-robô", com o pedido guardado para a tela manual.
 */
class CloudflareInterceptor(
    private val context: Context,
    private val cookieManager: AndroidCookieJar,
    private val defaultUserAgentProvider: () -> String,
) : Interceptor {

    private val main = Handler(Looper.getMainLooper())

    // Os pedidos a um host dividem a trava dele e o desafio é resolvido só com ela, então pedidos ao mesmo tempo
    // esperam um navegador só em vez de cada um abrir o seu
    private val hostLocks = ConcurrentHashMap<String, ReentrantReadWriteLock>()

    private val listenerScript = """
        addEventListener("message", ({data}) => {
            if (data?.source === "cloudflare-challenge") {
                prancha?.postMessage(data.event);
            }
        })
    """.trimIndent()

    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val lock = hostLocks.computeIfAbsent(request.url.host) { ReentrantReadWriteLock() }

        val (response, clearance) = lock.read {
            val response = chain.proceed(request)
            if (!isChallenge(response)) return response
            response to clearance(request.url)
        }

        // A escrita solta a leitura de um pedido feito de dentro de outro ao mesmo host, como uma extensão renovando
        // um token, que senão esperaria por si mesmo
        lock.write {
            // Outro pedido pode ter passado pelo desafio enquanto este esperava
            response.close()
            if (!isCleared(request.url, clearance)) {
                if (!enabled || Looper.myLooper() == Looper.getMainLooper() || !solve(request)) {
                    throw challenged(request)
                }
            }
        }

        val retried = chain.proceed(request)
        if (isChallenge(retried)) {
            retried.close()
            throw challenged(request)
        }
        return retried
    }

    private fun clearance(url: HttpUrl): String? = cookieManager.get(url).firstOrNull { it.name == CloudflareChallenges.CLEARANCE }?.value

    private fun isCleared(url: HttpUrl, previousClearance: String?): Boolean {
        val clearance = clearance(url)
        return !clearance.isNullOrBlank() && clearance != previousClearance
    }

    /** O pedido fica guardado para a tela da verificação, que abre o mesmo endereço com o mesmo navegador. */
    private fun challenged(request: Request): IOException {
        CloudflareChallenges.record(request)
        return IOException("Cloudflare: verificação anti-robô pedida por ${request.url.host}")
    }

    /** Diz se o navegador trouxe uma liberação nova. Uma liberação antiga seria recusada de novo, então sai antes. */
    @SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
    private fun solve(originalRequest: Request): Boolean {
        CloudflareChallenges.forget(originalRequest.url)

        // Este pedido espera o navegador, porque o OkHttp não aceita interceptadores assíncronos
        val latch = CountDownLatch(1)

        // Lidos depois do trinco, que garante que as escritas da thread principal já aparecem aqui
        var webview: WebView? = null
        var challengeFound = false
        var cloudflareBypassed = false
        var challengeFailed = false
        var isRenderProcessGone = false

        val origRequestUrl = originalRequest.url.toString()
        // O navegador só abre uma página com GET, e o endereço de outro método costuma responder ao GET sem desafio.
        // A liberação vale para o site inteiro, então ela é ganha na página inicial
        val challengeUrl = if (originalRequest.method == "GET") {
            origRequestUrl
        } else {
            originalRequest.url.newBuilder().encodedPath("/").query(null).fragment(null).build().toString()
        }
        val headers = originalRequest.headers.toWebViewHeaders()

        main.post {
            val view = try {
                WebView(context)
            } catch (e: Throwable) {
                // Sem navegador do sistema (ou ele está sendo atualizado)
                Log.w(TAG, "navegador do sistema indisponível", e)
                latch.countDown()
                return@post
            }
            webview = view
            view.setDefaultSettings()
            // Sem identificador vazio: o WebView voltaria ao dele
            view.setUserAgent(originalRequest.header("User-Agent") ?: defaultUserAgentProvider())

            fun onChallengeEvent(event: String) {
                when (event) {
                    // O desafio pede um clique: fica para a pessoa
                    "interactiveBegin" -> latch.countDown()
                    "fail" -> {
                        challengeFailed = true
                        latch.countDown()
                    }
                }
            }

            view.addJavascriptInterface(
                object {
                    @Suppress("unused")
                    @JavascriptInterface
                    fun postMessage(event: String) {
                        main.post { onChallengeEvent(event) }
                    }
                },
                "prancha",
            )

            view.webViewClient = object : WebViewClient() {
                override fun onPageFinished(view: WebView, url: String) {
                    if (!challengeFailed && isCleared(originalRequest.url, null)) {
                        cloudflareBypassed = true
                        latch.countDown()
                    }
                    if (url == challengeUrl) {
                        if (!challengeFound) {
                            // A primeira resposta não trouxe o desafio
                            latch.countDown()
                        } else {
                            view.evaluateJavascript(listenerScript, null)
                        }
                    }
                }

                override fun onReceivedHttpError(view: WebView?, request: WebResourceRequest?, errorResponse: WebResourceResponse?) {
                    if (request?.isForMainFrame == true) {
                        if (errorResponse?.responseHeaders?.get("cf-mitigated") == "challenge") {
                            challengeFound = true
                        } else {
                            latch.countDown()
                        }
                    }
                }

                override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                    // Sem tratar, o app inteiro fecha; basta a passagem falhar
                    Log.w(TAG, "navegador da verificação caiu: crashed=${detail.didCrash()}, url=$origRequestUrl")
                    isRenderProcessGone = true
                    latch.countDown()
                    return true
                }
            }

            view.loadUrl(challengeUrl, headers)
        }

        latch.await(30, TimeUnit.SECONDS)

        main.post {
            webview?.run {
                // Só destroy pode ser chamado num WebView cujo processo caiu
                if (!isRenderProcessGone) {
                    removeJavascriptInterface("prancha")
                    stopLoading()
                }
                destroy()
            }
        }

        if (!cloudflareBypassed) {
            // A liberação de um desafio que falhou só seria recusada de novo
            CloudflareChallenges.forget(originalRequest.url)
        }
        return cloudflareBypassed
    }

    companion object {
        private const val TAG = "PranchaCloudflare"
        private val SERVER_CHECK = setOf("cloudflare-nginx", "cloudflare")

        /** "Passar sozinho pela verificação anti-robô" (`sources.autoVerify`), que o núcleo entrega ao abrir e ao mudar. */
        @Volatile
        var enabled = true

        /** O jeito oficial de reconhecer o desafio do Cloudflare: o cabeçalho cf-mitigated. */
        fun isChallenge(response: Response): Boolean =
            response.header("cf-mitigated") == "challenge" && response.header("Server") in SERVER_CHECK
    }
}
