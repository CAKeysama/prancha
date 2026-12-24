package eu.kanade.tachiyomi.network

import android.content.Context
import android.webkit.CookieManager
import eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor
import eu.kanade.tachiyomi.network.interceptor.UncaughtExceptionInterceptor
import eu.kanade.tachiyomi.network.interceptor.UserAgentInterceptor
import eu.kanade.tachiyomi.util.system.WebViewUtil
import eu.kanade.tachiyomi.util.system.toWebViewHeaders
import okhttp3.Cache
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/**
 * Adaptado do NetworkHelper do Mihon para o Prancha: sem injeção de dependências e com o DNS escolhido nas
 * configurações do Prancha ([PranchaDns]) no lugar das preferências de rede do Mihon. Como no Mihon, o cliente passa
 * sozinho pela verificação anti-robô quando o navegador consegue ([CloudflareInterceptor]); quando o site pede um
 * clique, a verificação fica para a pessoa, numa tela do site (VerifyActivity). Os cookies dos dois ficam no
 * CookieManager que o [cookieJar] lê.
 */
class NetworkHelper(context: Context) {

    val cookieJar = AndroidCookieJar()

    val client: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .cookieJar(cookieJar)
            // DNS sobre HTTPS, como em Configurações › Rede (sources.dns). Ver DohProviders.kt.
            .dns(PranchaDns)
            .connectTimeout(30.seconds)
            .readTimeout(30.seconds)
            .callTimeout(2.minutes)
            .cache(Cache(directory = File(context.cacheDir, "mihon_rede"), maxSize = 5L * 1024 * 1024))
            .addInterceptor(UncaughtExceptionInterceptor())
            .addInterceptor(UserAgentInterceptor(::defaultUserAgentProvider))
            .addInterceptor(CloudflareInterceptor(context, cookieJar, ::defaultUserAgentProvider))
            .build()
    }

    /**
     * @deprecated Since extension-lib 1.5
     */
    @Deprecated("The regular client handles Cloudflare by default")
    @Suppress("UNUSED")
    val cloudflareClient: OkHttpClient get() = client

    fun defaultUserAgentProvider() = USER_AGENT

    companion object {
        /**
         * O Chrome do Android na versão do WebView, como o padrão do Mihon ([WebViewUtil.getDefaultUserAgent]). O
         * identificador do próprio WebView ("; wv") faz o site tratar as fontes como app embutido e barrar.
         */
        @Volatile
        var USER_AGENT = WebViewUtil.getDefaultUserAgent()
    }
}

/**
 * O último pedido de cada site que o Cloudflare barrou. A tela de verificação abre esse endereço, e não a página
 * inicial, com o mesmo navegador do pedido: muitos sites só pedem a verificação em alguns caminhos, e a liberação vale
 * só para o navegador que passou por ela.
 */
object CloudflareChallenges {
    /** [headers]: os do pedido que o navegador aceita receber, para a tela abrir o site como a fonte abriu. */
    class Challenge(val url: String, val userAgent: String?, val headers: Map<String, String>, val at: Long)

    const val CLEARANCE = "cf_clearance"
    private const val VALID_FOR = 60L * 60 * 1000
    private val SECOND_LEVEL = setOf("com", "net", "org", "co", "gov", "edu", "ac", "or", "ne")
    private val bySite = ConcurrentHashMap<String, Challenge>()

    fun record(request: Request) {
        // O navegador só abre páginas com GET; a liberação vale para o site inteiro, então outro método abre a raiz
        val url = if (request.method == "GET") request.url else request.url.newBuilder().encodedPath("/").query(null).fragment(null).build()
        val headers = if (request.method == "GET") request.headers.toWebViewHeaders() else emptyMap()
        bySite[site(url.host)] = Challenge(url.toString(), request.header("User-Agent"), headers, System.currentTimeMillis())
    }

    /**
     * Apaga a liberação do Cloudflare de [url]. Uma liberação velha, ou de outro navegador, só seria recusada de novo,
     * e com ela no lugar o site nem mostra o desafio que daria uma nova. O cookie vem com `Path=/` e quase sempre com
     * `Domain` do site; apagar só o do endereço exato (como o Mihon faz) deixaria esse no lugar.
     */
    fun forget(url: HttpUrl) {
        val manager = CookieManager.getInstance()
        val address = url.toString()
        manager.setCookie(address, "$CLEARANCE=; Max-Age=0; Path=/")
        val labels = url.host.split('.')
        for (start in 0..labels.size - 2) {
            manager.setCookie(address, "$CLEARANCE=; Max-Age=0; Path=/; Domain=.${labels.drop(start).joinToString(".")}")
        }
    }

    /** O pedido barrado do mesmo site que [address] na última hora, se houve um. */
    fun forAddress(address: String): Challenge? {
        val host = address.toHttpUrlOrNull()?.host ?: return null
        return bySite[site(host)]?.takeIf { System.currentTimeMillis() - it.at < VALID_FOR }
    }

    /** O site sem os subdomínios: "site.com.br" para "api.site.com.br" e "site.io" para "www.site.io". */
    fun site(host: String): String {
        val labels = host.lowercase().split('.')
        if (labels.size <= 2) return labels.joinToString(".")
        val keep = if (labels.last().length == 2 && labels[labels.size - 2] in SECOND_LEVEL) 3 else 2
        return labels.takeLast(keep).joinToString(".")
    }
}
