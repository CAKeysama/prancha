//! DNS sobre HTTPS para as fontes (X02). Alguns provedores de internet bloqueiam ou desviam os nomes de sites de
//! leitura no DNS deles; com esta opção, os nomes das fontes são resolvidos por um provedor público, por HTTPS,
//! e o provedor de internet só vê a conexão cifrada.
//!
//! Vale para tudo que passa por `net.rs` (repositórios e extensões próprias) e, pelo túnel de `dns_proxy.rs`, para o
//! servidor das fontes do Mihon. A atualização do app, o MyAnimeList e a telemetria seguem o DNS do sistema.
//!
//! A consulta segue o padrão do DNS sobre HTTPS (RFC 8484, `application/dns-message` por POST), que os três
//! provedores atendem. O endereço do provedor vem fixo daqui (sem DNS para achar o DNS) e o certificado é conferido
//! pelo nome dele. Se o provedor não responder, o nome é resolvido pelo sistema, para a leitura não parar; um nome que
//! o provedor diz não existir não existe.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const QUERY_TIMEOUT: Duration = Duration::from_secs(5);
const MIN_TTL: Duration = Duration::from_secs(60);
const MAX_TTL: Duration = Duration::from_secs(3600);
const MAX_CACHED: usize = 512;
const MAX_REPLY: usize = 64 * 1024;

/// Configuração que escolhe o provedor: "system" (padrão), "adguard", "cloudflare" ou "google".
pub const SETTING: &str = "sources.dns";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// O DNS do sistema, como antes.
    System,
    /// AdGuard DNS (o antigo dns.adguard.com), que também barra domínios de anúncio e rastreamento.
    AdGuard,
    Cloudflare,
    Google,
}

/// Onde fica um provedor: o nome do certificado e os IPs que o servem.
struct Endpoint {
    host: &'static str,
    ips: [IpAddr; 2],
}

const ENDPOINTS: [(Provider, Endpoint); 3] = [
    (Provider::AdGuard, Endpoint { host: "dns.adguard-dns.com", ips: [IpAddr::V4(Ipv4Addr::new(94, 140, 14, 14)), IpAddr::V4(Ipv4Addr::new(94, 140, 15, 15))] }),
    (Provider::Cloudflare, Endpoint { host: "cloudflare-dns.com", ips: [IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1))] }),
    (Provider::Google, Endpoint { host: "dns.google", ips: [IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)), IpAddr::V4(Ipv4Addr::new(8, 8, 4, 4))] }),
];

impl Provider {
    /// Valor da configuração `sources.dns`. O que não for conhecido vale como o do sistema.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("adguard") => Provider::AdGuard,
            Some("cloudflare") => Provider::Cloudflare,
            Some("google") => Provider::Google,
            _ => Provider::System,
        }
    }

    fn endpoint(self) -> Option<&'static Endpoint> {
        ENDPOINTS.iter().find(|(provider, _)| *provider == self).map(|(_, endpoint)| endpoint)
    }

    fn code(self) -> u8 {
        match self {
            Provider::System => 0,
            Provider::Cloudflare => 1,
            Provider::Google => 2,
            Provider::AdGuard => 3,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Provider::Cloudflare,
            2 => Provider::Google,
            3 => Provider::AdGuard,
            _ => Provider::System,
        }
    }
}

/// Por que a consulta não deu um endereço.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DohError {
    /// O provedor respondeu: o nome não existe ou não tem endereço.
    NotFound,
    /// O provedor não respondeu direito. Quem chamou pode tentar o DNS do sistema.
    Unavailable(String),
}

#[derive(Default)]
pub struct Doh {
    provider: AtomicU8,
    client: OnceLock<Result<reqwest::Client, String>>,
    cache: Mutex<HashMap<(u8, String), (Instant, Vec<IpAddr>)>>,
}

impl Doh {
    pub fn provider(&self) -> Provider {
        Provider::from_code(self.provider.load(Ordering::Relaxed))
    }

    pub fn set_provider(&self, provider: Provider) {
        self.provider.store(provider.code(), Ordering::Relaxed);
    }

    fn client(&self) -> Result<reqwest::Client, DohError> {
        let built = self.client.get_or_init(|| {
            let _ = rustls::crypto::ring::default_provider().install_default();
            let mut builder = reqwest::Client::builder();
            // O nome do provedor vai direto aos IPs dele, e o certificado continua conferido por esse nome.
            for (_, endpoint) in &ENDPOINTS {
                let addrs: Vec<SocketAddr> = endpoint.ips.iter().map(|ip| SocketAddr::new(*ip, 443)).collect();
                builder = builder.resolve_to_addrs(endpoint.host, &addrs);
            }
            builder
                .user_agent(concat!("Prancha/", env!("CARGO_PKG_VERSION")))
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(QUERY_TIMEOUT)
                .build()
                .map_err(|e| e.to_string())
        });
        built.clone().map_err(DohError::Unavailable)
    }

    /// Endereços IPv4 e IPv6 do nome pelo provedor escolhido. Com o DNS do sistema escolhido, não consulta nada.
    pub async fn lookup(&self, host: &str) -> Result<Vec<IpAddr>, DohError> {
        let provider = self.provider();
        let Some(endpoint) = provider.endpoint() else { return Err(DohError::Unavailable("DNS do sistema".into())) };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let key = (provider.code(), host.clone());
        if let Some((until, addrs)) = self.cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            if Instant::now() < *until {
                return Ok(addrs.clone());
            }
        }
        let client = self.client()?;
        let url = format!("https://{}/dns-query", endpoint.host);
        let (v4, v6) = both(query(&client, &url, &host, Kind::A), query(&client, &url, &host, Kind::Aaaa)).await;
        let (mut addrs, mut ttl) = (Vec::new(), MAX_TTL);
        let mut failure = None;
        for answer in [v4, v6] {
            match answer {
                Ok((found, found_ttl)) => {
                    if !found.is_empty() {
                        ttl = ttl.min(found_ttl);
                    }
                    addrs.extend(found);
                }
                Err(e) => failure = Some(e),
            }
        }
        if addrs.is_empty() {
            return Err(failure.unwrap_or(DohError::NotFound));
        }
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= MAX_CACHED {
            let now = Instant::now();
            cache.retain(|_, (until, _)| *until > now);
            if cache.len() >= MAX_CACHED {
                cache.clear();
            }
        }
        cache.insert(key, (Instant::now() + ttl.clamp(MIN_TTL, MAX_TTL), addrs.clone()));
        Ok(addrs)
    }
}

/// As duas consultas ao mesmo tempo, sem depender de outra biblioteca.
async fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let mut a = std::pin::pin!(a);
    let mut b = std::pin::pin!(b);
    let (mut ra, mut rb) = (None, None);
    std::future::poll_fn(|cx| {
        use std::task::Poll;
        if ra.is_none() {
            if let Poll::Ready(v) = a.as_mut().poll(cx) {
                ra = Some(v);
            }
        }
        if rb.is_none() {
            if let Poll::Ready(v) = b.as_mut().poll(cx) {
                rb = Some(v);
            }
        }
        if ra.is_some() && rb.is_some() { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    (ra.expect("pronto"), rb.expect("pronto"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    A,
    Aaaa,
}

impl Kind {
    fn code(self) -> u16 {
        match self {
            Kind::A => 1,
            Kind::Aaaa => 28,
        }
    }
}

async fn query(client: &reqwest::Client, url: &str, host: &str, kind: Kind) -> Result<(Vec<IpAddr>, Duration), DohError> {
    let unavailable = |e: reqwest::Error| DohError::Unavailable(e.to_string());
    let message = build_query(host, kind).ok_or(DohError::NotFound)?;
    let response = client
        .post(url)
        .header("accept", "application/dns-message")
        .header("content-type", "application/dns-message")
        .body(message)
        .send()
        .await
        .map_err(unavailable)?;
    if !response.status().is_success() {
        return Err(DohError::Unavailable(format!("o provedor respondeu {}", response.status())));
    }
    let body = response.bytes().await.map_err(unavailable)?;
    if body.len() > MAX_REPLY {
        return Err(DohError::Unavailable("resposta grande demais".into()));
    }
    parse_answer(&body, kind)
}

/// A pergunta no formato do DNS: cabeçalho com identificador 0 (como pede a RFC 8484) e recursão, e uma questão.
/// Sem mensagem para um nome que não cabe no DNS.
fn build_query(host: &str, kind: Kind) -> Option<Vec<u8>> {
    let mut message = vec![0, 0, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        message.push(label.len() as u8);
        message.extend_from_slice(label.as_bytes());
    }
    message.push(0);
    if message.len() > 12 + 255 {
        return None;
    }
    message.extend_from_slice(&kind.code().to_be_bytes());
    message.extend_from_slice(&1u16.to_be_bytes());
    Some(message)
}

/// Lê a resposta no formato do DNS. Só registros do tipo pedido contam.
fn parse_answer(body: &[u8], kind: Kind) -> Result<(Vec<IpAddr>, Duration), DohError> {
    let invalid = || DohError::Unavailable("resposta inválida".into());
    let read_u16 = |at: usize| body.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or_else(invalid);
    if body.len() < 12 || body[2] & 0x80 == 0 {
        return Err(invalid());
    }
    match body[3] & 0x0f {
        0 => {}
        3 => return Err(DohError::NotFound),
        code => return Err(DohError::Unavailable(format!("o provedor não resolveu (código {code})"))),
    }
    let (questions, answers) = (read_u16(4)?, read_u16(6)?);
    let mut at = 12;
    for _ in 0..questions {
        at = skip_name(body, at).ok_or_else(invalid)? + 4;
    }
    let mut addrs = Vec::new();
    let mut ttl = MAX_TTL;
    for _ in 0..answers {
        at = skip_name(body, at).ok_or_else(invalid)?;
        let record = body.get(at..at + 10).ok_or_else(invalid)?;
        let record_kind = u16::from_be_bytes([record[0], record[1]]);
        let seconds = u32::from_be_bytes([record[4], record[5], record[6], record[7]]);
        let length = usize::from(u16::from_be_bytes([record[8], record[9]]));
        let data = body.get(at + 10..at + 10 + length).ok_or_else(invalid)?;
        at += 10 + length;
        if record_kind != kind.code() {
            continue;
        }
        let ip = match (kind, data.len()) {
            (Kind::A, 4) => IpAddr::V4(Ipv4Addr::new(data[0], data[1], data[2], data[3])),
            (Kind::Aaaa, 16) => IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(data).map_err(|_| invalid())?)),
            _ => continue,
        };
        if !addrs.contains(&ip) {
            addrs.push(ip);
            ttl = ttl.min(Duration::from_secs(u64::from(seconds)));
        }
    }
    Ok((addrs, ttl))
}

/// Pula um nome (rótulos ou ponteiro de compressão) e devolve onde termina.
fn skip_name(body: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let length = *body.get(at)?;
        match length {
            0 => return Some(at + 1),
            l if l & 0xc0 == 0xc0 => {
                body.get(at + 1)?;
                return Some(at + 2);
            }
            l if l & 0xc0 == 0 => at += 1 + usize::from(l),
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_picks_the_provider_and_anything_else_is_the_system() {
        assert_eq!(Provider::from_setting(Some("cloudflare")), Provider::Cloudflare);
        assert_eq!(Provider::from_setting(Some("google")), Provider::Google);
        assert_eq!(Provider::from_setting(Some("adguard")), Provider::AdGuard);
        assert_eq!(Provider::from_setting(Some("system")), Provider::System);
        assert_eq!(Provider::from_setting(Some("qualquer")), Provider::System);
        assert_eq!(Provider::from_setting(None), Provider::System);
        let doh = Doh::default();
        assert_eq!(doh.provider(), Provider::System);
        doh.set_provider(Provider::Google);
        assert_eq!(doh.provider(), Provider::Google);
    }

    /// Uma resposta como a dos provedores: a questão e os registros com o nome comprimido (ponteiro para a questão).
    fn reply(rcode: u8, records: &[(u16, u32, &[u8])]) -> Vec<u8> {
        let mut body = vec![0, 0, 0x81, 0x80 | rcode, 0, 1, 0, records.len() as u8, 0, 0, 0, 0];
        body.extend_from_slice(&build_query("site.com", Kind::A).unwrap()[12..]);
        for (kind, ttl, data) in records {
            body.extend_from_slice(&[0xc0, 12]);
            body.extend_from_slice(&kind.to_be_bytes());
            body.extend_from_slice(&1u16.to_be_bytes());
            body.extend_from_slice(&ttl.to_be_bytes());
            body.extend_from_slice(&(data.len() as u16).to_be_bytes());
            body.extend_from_slice(data);
        }
        body
    }

    #[test]
    fn the_question_follows_the_dns_format() {
        let message = build_query("Site.com", Kind::Aaaa).unwrap();
        assert_eq!(&message[..12], &[0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&message[12..], b"\x04Site\x03com\x00\x00\x1c\x00\x01");
        assert!(build_query("a..b", Kind::A).is_none());
        assert!(build_query(&"a".repeat(64), Kind::A).is_none());
        assert!(build_query(&["abc"; 80].join("."), Kind::A).is_none());
    }

    #[test]
    fn answers_keep_only_addresses_of_the_asked_kind() {
        let cname: &[u8] = b"\x03cdn\xc0\x0c";
        let body = reply(0, &[(5, 300, cname), (1, 120, &[104, 16, 1, 1]), (1, 200, &[104, 16, 1, 1]), (28, 90, &[0x26, 0x06, 0x47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]), (1, 60, &[104, 16, 1, 2])]);
        let (addrs, ttl) = parse_answer(&body, Kind::A).unwrap();
        assert_eq!(addrs, vec!["104.16.1.1".parse::<IpAddr>().unwrap(), "104.16.1.2".parse().unwrap()]);
        assert_eq!(ttl, Duration::from_secs(60));
        let (v6, _) = parse_answer(&body, Kind::Aaaa).unwrap();
        assert_eq!(v6, vec!["2606:4700::1".parse::<IpAddr>().unwrap()]);
        assert_eq!(parse_answer(&reply(0, &[]), Kind::A).unwrap().0, Vec::<IpAddr>::new());
        assert_eq!(parse_answer(&reply(3, &[]), Kind::A), Err(DohError::NotFound));
        assert!(matches!(parse_answer(&reply(2, &[]), Kind::A), Err(DohError::Unavailable(_))));
        assert!(matches!(parse_answer(b"<html>", Kind::A), Err(DohError::Unavailable(_))));
        let mut cut = reply(0, &[(1, 60, &[1, 2, 3, 4])]);
        cut.truncate(cut.len() - 2);
        assert!(matches!(parse_answer(&cut, Kind::A), Err(DohError::Unavailable(_))));
    }

    #[test]
    fn every_provider_has_a_fixed_address() {
        for provider in [Provider::AdGuard, Provider::Cloudflare, Provider::Google] {
            let endpoint = provider.endpoint().expect("provedor com endereço");
            assert!(endpoint.ips.iter().all(|ip| crate::extensions::net::is_public_ip(*ip)));
            assert_eq!(Provider::from_code(provider.code()), provider);
        }
        assert!(Provider::System.endpoint().is_none());
    }

    #[test]
    fn the_system_choice_never_asks_a_provider() {
        let doh = Doh::default();
        let outcome = crate::extensions::net::runtime().block_on(doh.lookup("site.com"));
        assert!(matches!(outcome, Err(DohError::Unavailable(_))));
        assert!(doh.client.get().is_none(), "nenhum cliente criado");
    }
}
