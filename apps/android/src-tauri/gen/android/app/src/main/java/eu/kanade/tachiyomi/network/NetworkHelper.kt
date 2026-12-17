package eu.kanade.tachiyomi.network

import android.content.Context
import eu.kanade.tachiyomi.network.interceptor.UncaughtExceptionInterceptor
import eu.kanade.tachiyomi.network.interceptor.UserAgentInterceptor
import okhttp3.Cache
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/**
 * Adaptado do NetworkHelper do Mihon para o Prancha: sem injeção de dependências, com o DNS escolhido nas
 * configurações do Prancha ([PranchaDns]) no lugar das preferências de rede do Mihon, e sem o resolvedor automático
 * do Cloudflare. Como no computador, a verificação anti-robô é feita pela pessoa, numa tela
 * do site (VerifyActivity), e os cookies dela ficam no CookieManager que o [cookieJar] lê.
 */
class NetworkHelper(context: Context) {

    val cookieJar = AndroidCookieJar()

    val client: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .cookieJar(cookieJar)
            // DNS sobre HTTPS, como em Fontes de leitura no computador (sources.dns). Ver DohProviders.kt.
            .dns(PranchaDns)
            .connectTimeout(30.seconds)
            .readTimeout(30.seconds)
            .callTimeout(2.minutes)
            .cache(Cache(directory = File(context.cacheDir, "mihon_rede"), maxSize = 5L * 1024 * 1024))
            .addInterceptor(UncaughtExceptionInterceptor())
            .addInterceptor(UserAgentInterceptor(::defaultUserAgentProvider))
            .addInterceptor(CloudflareCheck())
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
        /** O mesmo navegador da tela de verificação: a liberação de um site vale só para quem passou por ela. */
        @Volatile
        var USER_AGENT = "Mozilla/5.0 (Linux; Android 14; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36"
    }
}

/** A página de desafio do Cloudflare vira um erro com o nome dele, que o núcleo traduz para "verificação anti-robô". */
private class CloudflareCheck : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val response = chain.proceed(chain.request())
        if (response.header("cf-mitigated") == "challenge" && response.header("Server") in setOf("cloudflare-nginx", "cloudflare")) {
            response.close()
            CloudflareChallenges.record(chain.request().url, chain.request().header("User-Agent"))
            throw IOException("Cloudflare: verificação anti-robô pedida por ${chain.request().url.host}")
        }
        return response
    }
}

/**
 * O último pedido de cada site que o Cloudflare barrou. A tela de verificação abre esse endereço, e não a página
 * inicial, com o mesmo navegador do pedido: muitos sites só pedem a verificação em alguns caminhos, e a liberação vale
 * só para o navegador que passou por ela.
 */
object CloudflareChallenges {
    class Challenge(val url: String, val userAgent: String?, val at: Long)

    private const val VALID_FOR = 60L * 60 * 1000
    private val SECOND_LEVEL = setOf("com", "net", "org", "co", "gov", "edu", "ac", "or", "ne")
    private val bySite = ConcurrentHashMap<String, Challenge>()

    fun record(url: HttpUrl, userAgent: String?) {
        bySite[site(url.host)] = Challenge(url.toString(), userAgent, System.currentTimeMillis())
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
