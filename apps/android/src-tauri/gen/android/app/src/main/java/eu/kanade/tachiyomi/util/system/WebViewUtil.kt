package eu.kanade.tachiyomi.util.system

import android.annotation.SuppressLint
import android.util.Log
import android.webkit.CookieManager
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.UserAgentMetadata
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewFeature
import okhttp3.Headers
import java.util.Locale

/**
 * Adaptado do WebViewUtil do Mihon (Apache-2.0): o identificador de navegador que as fontes usam e o navegador do
 * sistema configurado para combinar com ele.
 *
 * O Prancha usava o identificador do próprio WebView (com "; wv" e "Version/4.0"), que muitos sites e o Cloudflare
 * tratam como app embutido e barram, e o navegador da verificação anunciava outra versão nas dicas de cliente
 * (`Sec-CH-UA`). O Mihon se apresenta como o Chrome do Android, na versão do WebView instalado, e põe as mesmas dicas no
 * navegador da verificação: a liberação que o site dá a ele vale para as fontes.
 */
object WebViewUtil {
    private const val TAG = "PranchaWebView"

    /** O Mihon nunca anuncia um Chrome mais velho que este: versões antigas são as que o Cloudflare mais barra. */
    private const val MINIMUM_USER_AGENT_CHROME_VERSION = 149

    /** O Chrome do Android na versão do WebView instalado, como o padrão do Mihon. */
    fun getDefaultUserAgent(): String {
        val webViewVersion = try {
            WebView.getCurrentWebViewPackage()?.versionName?.substringBefore('.')?.toIntOrNull()
        } catch (e: Throwable) {
            Log.w(TAG, "versão do WebView indisponível", e)
            null
        }
        val chromeVersion = maxOf(webViewVersion ?: 0, MINIMUM_USER_AGENT_CHROME_VERSION)
        return "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) " +
            "Chrome/$chromeVersion.0.0.0 Mobile Safari/537.36"
    }
}

/** As configurações do navegador da verificação, como as do Mihon. */
@SuppressLint("SetJavaScriptEnabled")
fun WebView.setDefaultSettings() {
    with(settings) {
        javaScriptEnabled = true
        domStorageEnabled = true
        useWideViewPort = true
        loadWithOverviewMode = true
        cacheMode = WebSettings.LOAD_DEFAULT
        setSupportZoom(true)
        builtInZoomControls = true
        displayZoomControls = false
    }
    CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
}

/**
 * Troca o identificador e as dicas de cliente que o Chromium monta a partir dele (`Sec-CH-UA`). Sem isso, as dicas
 * continuam anunciando o WebView e a versão real, contradizendo o identificador, e o site percebe.
 */
fun WebView.setUserAgent(userAgent: String) {
    settings.userAgentString = userAgent

    if (!WebViewFeature.isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) return

    val versionMatch = CHROME_VERSION_REGEX.find(userAgent) ?: return
    val majorVersion = versionMatch.groupValues[1]
    val fullVersion = majorVersion + versionMatch.groupValues[2].ifEmpty { ".0.0.0" }

    try {
        val metadata = WebSettingsCompat.getUserAgentMetadata(settings)
        // O Chrome reduz o identificador a "<major>.0.0.0", mas as dicas levam a versão exata
        val hintFullVersion = metadata.fullVersion?.takeIf { it.substringBefore('.') == majorVersion } ?: fullVersion
        val brandVersionList = chromeBrandVersions(majorVersion.toInt(), hintFullVersion).map { (brand, major, full) ->
            UserAgentMetadata.BrandVersion.Builder()
                .setBrand(brand)
                .setMajorVersion(major)
                .setFullVersion(full)
                .build()
        }
        WebSettingsCompat.setUserAgentMetadata(
            settings,
            UserAgentMetadata.Builder(metadata)
                .setBrandVersionList(brandVersionList)
                .setFullVersion(hintFullVersion)
                .build(),
        )
    } catch (e: Exception) {
        Log.w("PranchaWebView", "dicas de cliente não trocadas", e)
    }
}

/** Os cabeçalhos do pedido que o navegador aceita receber de fora: os outros fazem o carregamento falhar. */
fun Headers.toWebViewHeaders(): Map<String, String> {
    return this
        .filter { (name, value) -> isRequestHeaderSafe(name, value) }
        .groupBy(keySelector = { (name, _) -> name }) { (_, value) -> value }
        .mapValues { it.value.getOrNull(0).orEmpty() }
}

// Como o IsRequestHeaderSafe do Chromium (services/network/public/cpp/header_util.cc)
private fun isRequestHeaderSafe(rawName: String, rawValue: String): Boolean {
    val name = rawName.lowercase(Locale.ENGLISH)
    val value = rawValue.lowercase(Locale.ENGLISH)
    if (name in unsafeHeaderNames || name.startsWith("proxy-")) return false
    if (name == "connection" && value == "upgrade") return false
    return true
}

private val unsafeHeaderNames = listOf(
    "content-length", "host", "trailer", "te", "upgrade", "cookie2", "keep-alive", "transfer-encoding", "set-cookie",
    // O processo da página é encerrado se não bater com quem iniciou o pedido
    "origin",
)

/**
 * As marcas que o Chrome [major] envia, como (marca, versão principal, versão completa), na ordem do Chrome. O Chromium
 * deriva a marca GREASE, a versão dela e a ordem da versão principal (`GenerateBrandVersionList`).
 */
internal fun chromeBrandVersions(major: Int, fullVersion: String): List<Triple<String, String, String>> {
    val greaseVersion = GREASED_VERSIONS[major % GREASED_VERSIONS.size]
    val first = GREASEY_CHARS[major % GREASEY_CHARS.size]
    val second = GREASEY_CHARS[(major + 1) % GREASEY_CHARS.size]
    val grease = "Not${first}A${second}Brand"
    val order = BRAND_ORDERS[major % BRAND_ORDERS.size]
    val brands = arrayOfNulls<Triple<String, String, String>>(3)
    brands[order[0]] = Triple(grease, greaseVersion, "$greaseVersion.0.0.0")
    brands[order[1]] = Triple("Chromium", "$major", fullVersion)
    brands[order[2]] = Triple("Google Chrome", "$major", fullVersion)
    return brands.requireNoNulls().toList()
}

private val GREASEY_CHARS = listOf(" ", "(", ":", "-", ".", "/", ")", ";", "=", "?", "_")
private val GREASED_VERSIONS = listOf("8", "99", "24")
private val BRAND_ORDERS = listOf(
    intArrayOf(0, 1, 2),
    intArrayOf(0, 2, 1),
    intArrayOf(1, 0, 2),
    intArrayOf(1, 2, 0),
    intArrayOf(2, 0, 1),
    intArrayOf(2, 1, 0),
)
private val CHROME_VERSION_REGEX = """Chrome/(\d+)(\.[\d.]+)?""".toRegex()
