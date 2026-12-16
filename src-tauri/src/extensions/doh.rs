//! DNS sobre HTTPS para as fontes (X02). Alguns provedores de internet bloqueiam ou desviam os nomes de sites de
//! leitura no DNS deles; com esta opção, os nomes das fontes são resolvidos por um provedor público, por HTTPS,
//! e o provedor de internet só vê a conexão cifrada.
//!
//! Vale para tudo que passa por `net.rs` (repositórios e extensões próprias) e, pelo túnel de `dns_proxy.rs`, para o
//! servidor das fontes do Mihon. A atualização do app, o MyAnimeList e a telemetria seguem o DNS do sistema.
//!
//! A consulta usa a API JSON dos provedores, num endereço IP fixo (sem DNS para achar o DNS). Se o provedor não
//! responder, o nome é resolvido pelo sistema, para a leitura não parar; um nome que o provedor diz não existir
//! não existe.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

const QUERY_TIMEOUT: Duration = Duration::from_secs(5);
const MIN_TTL: Duration = Duration::from_secs(60);
const MAX_TTL: Duration = Duration::from_secs(3600);
const MAX_CACHED: usize = 512;
const MAX_REPLY: usize = 64 * 1024;

/// Configuração que escolhe o provedor: "system" (padrão), "cloudflare" ou "google".
pub const SETTING: &str = "sources.dns";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// O DNS do sistema, como antes.
    System,
    Cloudflare,
    Google,
}

impl Provider {
    /// Valor da configuração `sources.dns`. O que não for conhecido vale como o do sistema.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("cloudflare") => Provider::Cloudflare,
            Some("google") => Provider::Google,
            _ => Provider::System,
        }
    }

    fn endpoint(self) -> Option<&'static str> {
        match self {
            Provider::System => None,
            Provider::Cloudflare => Some("https://1.1.1.1/dns-query"),
            Provider::Google => Some("https://8.8.8.8/resolve"),
        }
    }

    fn code(self) -> u8 {
        match self {
            Provider::System => 0,
            Provider::Cloudflare => 1,
            Provider::Google => 2,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Provider::Cloudflare,
            2 => Provider::Google,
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
            reqwest::Client::builder()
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
        let (v4, v6) = both(query(&client, endpoint, &host, "A"), query(&client, endpoint, &host, "AAAA")).await;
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

async fn query(client: &reqwest::Client, endpoint: &str, host: &str, kind: &str) -> Result<(Vec<IpAddr>, Duration), DohError> {
    let unavailable = |e: reqwest::Error| DohError::Unavailable(e.to_string());
    let mut url = reqwest::Url::parse(endpoint).map_err(|e| DohError::Unavailable(e.to_string()))?;
    url.query_pairs_mut().append_pair("name", host).append_pair("type", kind);
    let response = client.get(url).header("accept", "application/dns-json").send().await.map_err(unavailable)?;
    if !response.status().is_success() {
        return Err(DohError::Unavailable(format!("o provedor respondeu {}", response.status())));
    }
    let body = response.bytes().await.map_err(unavailable)?;
    if body.len() > MAX_REPLY {
        return Err(DohError::Unavailable("resposta grande demais".into()));
    }
    parse_answer(&body)
}

/// Lê a resposta JSON (formato comum à Cloudflare e ao Google). Só registros A (1) e AAAA (28) contam.
pub fn parse_answer(body: &[u8]) -> Result<(Vec<IpAddr>, Duration), DohError> {
    let value: Value = serde_json::from_slice(body).map_err(|_| DohError::Unavailable("resposta inválida".into()))?;
    match value.get("Status").and_then(Value::as_u64) {
        Some(0) => {}
        Some(3) => return Err(DohError::NotFound),
        Some(code) => return Err(DohError::Unavailable(format!("o provedor não resolveu (código {code})"))),
        None => return Err(DohError::Unavailable("resposta sem estado".into())),
    }
    let mut addrs = Vec::new();
    let mut ttl = MAX_TTL;
    for answer in value.get("Answer").and_then(Value::as_array).into_iter().flatten() {
        let kind = answer.get("type").and_then(Value::as_u64);
        if !matches!(kind, Some(1) | Some(28)) {
            continue;
        }
        let Some(ip) = answer.get("data").and_then(Value::as_str).and_then(|d| d.parse::<IpAddr>().ok()) else { continue };
        let matches_kind = matches!((kind, ip), (Some(1), IpAddr::V4(_)) | (Some(28), IpAddr::V6(_)));
        if matches_kind && !addrs.contains(&ip) {
            addrs.push(ip);
            if let Some(seconds) = answer.get("TTL").and_then(Value::as_u64) {
                ttl = ttl.min(Duration::from_secs(seconds));
            }
        }
    }
    Ok((addrs, ttl))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_picks_the_provider_and_anything_else_is_the_system() {
        assert_eq!(Provider::from_setting(Some("cloudflare")), Provider::Cloudflare);
        assert_eq!(Provider::from_setting(Some("google")), Provider::Google);
        assert_eq!(Provider::from_setting(Some("system")), Provider::System);
        assert_eq!(Provider::from_setting(Some("qualquer")), Provider::System);
        assert_eq!(Provider::from_setting(None), Provider::System);
        let doh = Doh::default();
        assert_eq!(doh.provider(), Provider::System);
        doh.set_provider(Provider::Google);
        assert_eq!(doh.provider(), Provider::Google);
    }

    #[test]
    fn answers_keep_only_addresses_of_the_asked_kind() {
        let body = br#"{"Status":0,"Answer":[
            {"name":"site.com","type":5,"TTL":300,"data":"cdn.site.com."},
            {"name":"cdn.site.com","type":1,"TTL":120,"data":"104.16.1.1"},
            {"name":"cdn.site.com","type":1,"TTL":200,"data":"104.16.1.1"},
            {"name":"cdn.site.com","type":28,"TTL":90,"data":"2606:4700::1"},
            {"name":"cdn.site.com","type":1,"TTL":10,"data":"2606:4700::2"}
        ]}"#;
        let (addrs, ttl) = parse_answer(body).unwrap();
        assert_eq!(addrs, vec!["104.16.1.1".parse::<IpAddr>().unwrap(), "2606:4700::1".parse().unwrap()]);
        assert_eq!(ttl, Duration::from_secs(90));
        assert_eq!(parse_answer(br#"{"Status":0}"#).unwrap().0, Vec::<IpAddr>::new());
        assert_eq!(parse_answer(br#"{"Status":3}"#), Err(DohError::NotFound));
        assert!(matches!(parse_answer(br#"{"Status":2}"#), Err(DohError::Unavailable(_))));
        assert!(matches!(parse_answer(b"<html>"), Err(DohError::Unavailable(_))));
    }

    #[test]
    fn the_system_choice_never_asks_a_provider() {
        let doh = Doh::default();
        let outcome = tauri::async_runtime::block_on(doh.lookup("site.com"));
        assert!(matches!(outcome, Err(DohError::Unavailable(_))));
        assert!(doh.client.get().is_none(), "nenhum cliente criado");
    }
}
