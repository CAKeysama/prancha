package eu.kanade.tachiyomi.network

import okhttp3.Dns
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.dnsoverhttps.DnsOverHttps
import java.net.InetAddress

/**
 * Adaptado do DohProviders do Mihon (Apache-2.0) para o Prancha: os mesmos provedores do computador (doh.rs) e da
 * configuração `sources.dns`, e um [Dns] que troca de provedor sem refazer o cliente. As extensões guardam o cliente
 * do [NetworkHelper] quando carregam, então a troca tem de valer para o cliente que elas já têm.
 */
object PranchaDns : Dns {
    /** Os endereços fixos de cada provedor: o nome dele não passa pelo DNS da operadora, que pode ser o bloqueio. */
    private val PROVIDERS = mapOf(
        "adguard" to ("https://dns.adguard-dns.com/dns-query" to listOf("94.140.14.14", "94.140.15.15")),
        "cloudflare" to ("https://cloudflare-dns.com/dns-query" to listOf("1.1.1.1", "1.0.0.1")),
        "google" to ("https://dns.google/dns-query" to listOf("8.8.8.8", "8.8.4.4")),
    )

    /** Só para as consultas de DNS: sem cookies, sem cache e sem os interceptadores das extensões. */
    private val bootstrap by lazy { OkHttpClient.Builder().build() }

    @Volatile
    private var current: Dns = Dns.SYSTEM

    @Volatile
    var provider: String = "system"
        private set

    /** `system`, `adguard`, `cloudflare` ou `google`, como a configuração. O que não for conhecido vale como o sistema. */
    @Synchronized
    fun use(name: String) {
        val found = PROVIDERS[name]
        if (found == null) {
            current = Dns.SYSTEM
            provider = "system"
            return
        }
        val (url, ips) = found
        current = DnsOverHttps.Builder()
            .client(bootstrap)
            .url(url.toHttpUrl())
            .bootstrapDnsHosts(ips.map { InetAddress.getByName(it) })
            .build()
        provider = name
    }

    /** Como no computador: se o provedor não responder, o DNS do sistema ainda tenta, para a fonte não parar de vez. */
    override fun lookup(hostname: String): List<InetAddress> {
        val dns = current
        if (dns === Dns.SYSTEM) return Dns.SYSTEM.lookup(hostname)
        return try {
            dns.lookup(hostname)
        } catch (e: java.net.UnknownHostException) {
            Dns.SYSTEM.lookup(hostname)
        }
    }
}
