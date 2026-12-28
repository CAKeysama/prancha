//! Passagem automática da verificação anti-robô (Cloudflare) para as fontes do Mihon.
//!
//! O servidor das fontes do Mihon sabe pedir a um serviço externo, no protocolo do FlareSolverr, que passe pela
//! verificação e devolva os cookies de liberação. Em vez de um serviço externo, quem atende é o próprio Prancha:
//! um endereço local (127.0.0.1, porta aleatória, caminho com um segredo) que abre o site numa janela do navegador
//! embutido do sistema, fora da tela, espera o site liberar e devolve os cookies. Quem resolve o desafio é o
//! navegador de verdade, como faria a pessoa; o Prancha não responde nada pelo site. Um desafio que pede clique
//! não passa sozinho: a resposta é um erro, e a tela oferece "Verificar no site", como antes.
//!
//! Este módulo tem o protocolo e o servidor local, sem depender do Tauri. A janela fica em `commands.rs`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Quanto o Prancha espera o site liberar sozinho antes de desistir.
pub const SOLVE_TIMEOUT: Duration = Duration::from_secs(25);
/// Quanto o servidor das fontes espera a resposta (em segundos): mais que o Prancha, para receber o erro.
pub const SERVER_TIMEOUT_SECS: u64 = 40;
/// Cookies de uma liberação recente servem para os pedidos seguintes ao mesmo site sem abrir outra janela.
const REUSE_FOR: Duration = Duration::from_secs(60);
/// Um site que não liberou sozinho não ganha outra janela logo em seguida: conferir uma lista faz um pedido por obra, e
/// cada um esperaria o tempo todo de novo, na fila dos outros.
const REFUSED_FOR: Duration = Duration::from_secs(60);
/// Só conta como recusa quando a janela chegou a esperar: "outra verificação está aberta" responde na hora.
const WAITED: Duration = Duration::from_secs(3);
/// O protocolo é pequeno: nada além disso é aceito.
const MAX_BODY: usize = 64 * 1024;
const MAX_HEAD: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct SolvedCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    /// Segundos desde a época; -1 para cookie de sessão.
    pub expires: i64,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Solved {
    pub url: String,
    pub user_agent: String,
    pub cookies: Vec<SolvedCookie>,
}

/// O que o servidor das fontes pede.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Get { url: String, max_timeout: Duration },
    SessionsCreate { session: Option<String> },
    SessionsList,
    SessionsDestroy,
    Unsupported(String),
}

pub fn parse_command(body: &[u8]) -> Result<Command, String> {
    let value: Value = serde_json::from_slice(body).map_err(|_| "pedido inválido".to_string())?;
    let cmd = value.get("cmd").and_then(Value::as_str).ok_or("pedido sem cmd")?;
    Ok(match cmd {
        "request.get" => {
            let url = value.get("url").and_then(Value::as_str).ok_or("pedido sem url")?.to_string();
            let ms = value.get("maxTimeout").and_then(Value::as_u64).unwrap_or(60_000);
            Command::Get { url, max_timeout: Duration::from_millis(ms) }
        }
        "sessions.create" => Command::SessionsCreate { session: value.get("session").and_then(Value::as_str).map(str::to_string) },
        "sessions.list" => Command::SessionsList,
        "sessions.destroy" => Command::SessionsDestroy,
        other => Command::Unsupported(other.to_string()),
    })
}

fn envelope(status: &str, message: &str, started: i64, extra: Value) -> Value {
    let mut out = json!({
        "status": status,
        "message": message,
        "startTimestamp": started,
        "endTimestamp": crate::db::now_ms(),
        "version": "3.3.21",
    });
    if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
        out.extend(extra);
    }
    out
}

/// A resposta de sucesso, no formato do FlareSolverr.
pub fn solved_reply(solved: &Solved, started: i64) -> Value {
    let cookies: Vec<Value> = solved
        .cookies
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "value": c.value,
                "domain": c.domain,
                "path": c.path,
                "expires": c.expires,
                "size": c.name.len() + c.value.len(),
                "httpOnly": c.http_only,
                "secure": c.secure,
                "session": c.expires < 0,
                "sameSite": c.same_site.clone().unwrap_or_else(|| "Lax".into()),
            })
        })
        .collect();
    envelope(
        "ok",
        "Challenge solved!",
        started,
        json!({ "solution": { "url": solved.url, "status": 200, "headers": {}, "response": "", "cookies": cookies, "userAgent": solved.user_agent } }),
    )
}

/// O erro leva "Cloudflare" no texto: é assim que o Prancha reconhece a falha quando ela volta pelo servidor das fontes.
pub fn error_reply(message: &str, started: i64) -> Value {
    envelope("error", &format!("Cloudflare: {message}"), started, json!({ "solution": Value::Null }))
}

/// Endereços que a janela pode abrir: só sites públicos em HTTPS.
pub fn checked_url(address: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(address).map_err(|_| "endereço inválido".to_string())?;
    let net = super::net::Net::new(false);
    net.check(&url, super::net::Access::Public).map_err(|e| e.to_string())?;
    Ok(url)
}

// ---------------------------------------------------------------------------
// HTTP mínimo
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

pub fn read_request(stream: impl Read) -> std::io::Result<HttpRequest> {
    let invalid = |why: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_string());
    let mut reader = BufReader::new(stream.take((MAX_HEAD + MAX_BODY) as u64));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().ok_or_else(|| invalid("sem método"))?.to_string();
    let path = parts.next().ok_or_else(|| invalid("sem caminho"))?.to_string();
    let mut length = 0usize;
    let mut head = line.len();
    loop {
        line.clear();
        let read = reader.read_line(&mut line)?;
        head += read;
        if read == 0 || head > MAX_HEAD {
            return Err(invalid("cabeçalho incompleto"));
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().map_err(|_| invalid("tamanho inválido"))?;
            }
        }
    }
    if length > MAX_BODY {
        return Err(invalid("pedido grande demais"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(HttpRequest { method, path, body })
}

pub fn write_json(mut stream: impl Write, status: u16, value: &Value) -> std::io::Result<()> {
    let body = value.to_string();
    let reason = if status == 200 { "OK" } else { "Error" };
    write!(stream, "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    stream.flush()
}

// ---------------------------------------------------------------------------
// Servidor local
// ---------------------------------------------------------------------------

/// Abre o site e espera a liberação. Devolve os cookies, ou o motivo de não ter passado.
pub type Solve = Arc<dyn Fn(&url::Url, Duration) -> Result<Solved, String> + Send + Sync>;

/// Liberações recentes por host e a fila: uma janela por vez.
#[derive(Default)]
struct Recent {
    by_host: HashMap<String, (Instant, Solved)>,
    refused: HashMap<String, (Instant, String)>,
}

impl Recent {
    fn refuse(&mut self, host: String, waited: Duration, why: &str) {
        if waited >= WAITED {
            self.refused.insert(host, (Instant::now(), why.to_string()));
        }
    }
}

pub struct Endpoint {
    /// O endereço que o servidor das fontes recebe, com o segredo no caminho.
    pub url: String,
}

/// Começa a atender em 127.0.0.1, numa porta livre. Quem não sabe o segredo recebe 404.
pub fn serve(solve: Solve) -> std::io::Result<Endpoint> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let mut secret = [0u8; 16];
    getrandom::fill(&mut secret).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let prefix = format!("/{token}");
    let recent = Arc::new(Mutex::new(Recent::default()));
    let url = format!("http://127.0.0.1:{port}{prefix}");
    std::thread::Builder::new().name("prancha-verificacao".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (solve, recent, prefix) = (solve.clone(), recent.clone(), prefix.clone());
            let _ = std::thread::Builder::new().name("prancha-verificacao-pedido".into()).spawn(move || answer(stream, &prefix, &solve, &recent));
        }
    })?;
    Ok(Endpoint { url })
}

fn answer(stream: TcpStream, prefix: &str, solve: &Solve, recent: &Mutex<Recent>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(request) = read_request(&stream) else { return };
    let started = crate::db::now_ms();
    let allowed = request.method == "POST" && (request.path == format!("{prefix}/v1") || request.path == prefix);
    if !allowed {
        let _ = write_json(&stream, 404, &json!({ "status": "error", "message": "Not found" }));
        return;
    }
    let (status, reply) = match parse_command(&request.body) {
        Ok(command) => handle(command, started, solve, recent),
        Err(why) => (400, error_reply(&why, started)),
    };
    let _ = write_json(&stream, status, &reply);
}

fn handle(command: Command, started: i64, solve: &Solve, recent: &Mutex<Recent>) -> (u16, Value) {
    match command {
        Command::SessionsCreate { session } => (200, envelope("ok", "Session created successfully.", started, json!({ "session": session.unwrap_or_else(|| "prancha".into()) }))),
        Command::SessionsList => (200, envelope("ok", "", started, json!({ "sessions": [] }))),
        Command::SessionsDestroy => (200, envelope("ok", "The session has been removed.", started, json!({}))),
        Command::Unsupported(cmd) => (400, error_reply(&format!("comando {cmd} não suportado"), started)),
        Command::Get { url, max_timeout } => {
            let url = match checked_url(&url) {
                Ok(url) => url,
                Err(why) => return (400, error_reply(&why, started)),
            };
            let host = url.host_str().unwrap_or_default().to_string();
            // Uma janela por vez; quem esperava a mesma liberação aproveita a que acabou de sair.
            let mut recent = recent.lock().unwrap_or_else(|e| e.into_inner());
            recent.by_host.retain(|_, (at, _)| at.elapsed() < REUSE_FOR);
            if let Some((_, solved)) = recent.by_host.get(&host) {
                return (200, solved_reply(solved, started));
            }
            recent.refused.retain(|_, (at, _)| at.elapsed() < REFUSED_FOR);
            if let Some((_, why)) = recent.refused.get(&host) {
                return (500, error_reply(why, started));
            }
            let asked = Instant::now();
            match solve(&url, max_timeout.min(SOLVE_TIMEOUT)) {
                Ok(solved) => {
                    recent.by_host.insert(host, (Instant::now(), solved.clone()));
                    (200, solved_reply(&solved, started))
                }
                Err(why) => {
                    recent.refuse(host, asked.elapsed(), &why);
                    (500, error_reply(&why, started))
                }
            }
        }
    }
}

/// O cookie que diz que o Cloudflare liberou o navegador.
pub fn is_clearance(name: &str) -> bool {
    name == "cf_clearance"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_follow_the_flaresolverr_protocol() {
        let get = parse_command(br#"{"cmd":"request.get","url":"https://site.com/a","maxTimeout":30000,"session":"suwayomi"}"#).unwrap();
        assert_eq!(get, Command::Get { url: "https://site.com/a".into(), max_timeout: Duration::from_secs(30) });
        assert_eq!(parse_command(br#"{"cmd":"request.get","url":"https://s.com"}"#).unwrap(), Command::Get { url: "https://s.com".into(), max_timeout: Duration::from_secs(60) });
        assert_eq!(parse_command(br#"{"cmd":"sessions.create","session":"x"}"#).unwrap(), Command::SessionsCreate { session: Some("x".into()) });
        assert_eq!(parse_command(br#"{"cmd":"request.post"}"#).unwrap(), Command::Unsupported("request.post".into()));
        assert!(parse_command(b"{}").is_err());
        assert!(parse_command(b"nada").is_err());
    }

    #[test]
    fn a_solved_challenge_returns_cookies_and_the_browser() {
        let solved = Solved {
            url: "https://site.com/".into(),
            user_agent: "UA".into(),
            cookies: vec![SolvedCookie { name: "cf_clearance".into(), value: "v".into(), domain: ".site.com".into(), path: "/".into(), expires: 1_900_000_000, http_only: true, secure: true, same_site: Some("None".into()) }],
        };
        let reply = solved_reply(&solved, 1);
        assert_eq!(reply["status"], "ok");
        assert_eq!(reply["solution"]["userAgent"], "UA");
        assert_eq!(reply["solution"]["status"], 200);
        let cookie = &reply["solution"]["cookies"][0];
        assert_eq!((cookie["name"].as_str(), cookie["domain"].as_str(), cookie["session"].as_bool()), (Some("cf_clearance"), Some(".site.com"), Some(false)));
        let error = error_reply("tempo esgotado", 1);
        assert_eq!(error["status"], "error");
        assert!(error["message"].as_str().unwrap().contains("Cloudflare"));
        assert!(error["solution"].is_null());
    }

    #[test]
    fn only_public_https_sites_open_in_the_window() {
        assert!(checked_url("https://site.com/x").is_ok());
        assert!(checked_url("http://site.com/x").is_err());
        assert!(checked_url("https://127.0.0.1/").is_err());
        assert!(checked_url("https://192.168.0.1/").is_err());
        assert!(checked_url("https://intranet/").is_err());
        assert!(checked_url("file:///c:/x").is_err());
    }

    #[test]
    fn a_site_that_just_refused_gets_no_other_window() {
        let solve: Solve = Arc::new(|_, _| Err("a janela abriu".into()));
        let recent = Mutex::new(Recent::default());
        let get = |url: &str| handle(Command::Get { url: url.into(), max_timeout: SOLVE_TIMEOUT }, 1, &solve, &recent);
        recent.lock().unwrap().refuse("trava.com".into(), Duration::from_secs(25), "o site não liberou");
        recent.lock().unwrap().refuse("ocupado.com".into(), Duration::ZERO, "outra verificação está aberta");
        let (status, reply) = get("https://trava.com/obra");
        assert_eq!((status, reply["message"].as_str()), (500, Some("Cloudflare: o site não liberou")));
        let (_, reply) = get("https://ocupado.com/obra");
        assert_eq!(reply["message"], "Cloudflare: a janela abriu", "quem nem esperou tenta de novo");
        // Depois do prazo, o site ganha outra chance.
        recent.lock().unwrap().refused.get_mut("trava.com").unwrap().0 = Instant::now().checked_sub(REFUSED_FOR).unwrap();
        assert_eq!(get("https://trava.com/obra").1["message"], "Cloudflare: a janela abriu");
    }

    #[test]
    fn requests_are_read_with_limits() {
        let raw = b"POST /abc/v1 HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\n\r\n{}{}";
        assert_eq!(read_request(&raw[..]).unwrap(), HttpRequest { method: "POST".into(), path: "/abc/v1".into(), body: b"{}{}".to_vec() });
        let huge = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(read_request(huge.as_bytes()).is_err());
        assert!(read_request(&b"POST / HTTP/1.1\r\nHost: x\r\n"[..]).is_err(), "sem fim do cabeçalho");
    }

    fn post(endpoint: &str, path_suffix: &str, body: &str) -> (u16, Value) {
        let url = url::Url::parse(endpoint).unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", url.port().unwrap())).unwrap();
        let path = format!("{}{path_suffix}", url.path());
        write!(stream, "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let status: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
        let json = text.split_once("\r\n\r\n").map(|(_, b)| serde_json::from_str(b).unwrap()).unwrap();
        (status, json)
    }

    #[test]
    fn the_local_endpoint_needs_the_secret_and_reuses_a_recent_clearance() {
        let calls = Arc::new(Mutex::new(0));
        let counted = calls.clone();
        let solve: Solve = Arc::new(move |url, timeout| {
            assert!(timeout <= SOLVE_TIMEOUT);
            *counted.lock().unwrap() += 1;
            if url.host_str() == Some("trava.com") {
                return Err("o site pediu um clique".into());
            }
            Ok(Solved { url: url.to_string(), user_agent: "UA".into(), cookies: vec![] })
        });
        let endpoint = serve(solve).unwrap();
        let body = r#"{"cmd":"request.get","url":"https://site.com/a","maxTimeout":60000}"#;
        let (status, reply) = post(&endpoint.url, "/v1", body);
        assert_eq!((status, reply["status"].as_str()), (200, Some("ok")));
        let (status, _) = post(&endpoint.url, "/v1", body);
        assert_eq!(status, 200);
        assert_eq!(*calls.lock().unwrap(), 1, "a liberação recente do mesmo site é reaproveitada");

        let (status, reply) = post(&endpoint.url, "/v1", r#"{"cmd":"request.get","url":"https://trava.com/"}"#);
        assert_eq!((status, reply["status"].as_str()), (500, Some("error")));
        let (status, _) = post(&endpoint.url, "/v1", r#"{"cmd":"request.get","url":"https://10.0.0.1/"}"#);
        assert_eq!(status, 400);
        assert_eq!(*calls.lock().unwrap(), 2, "endereço local nem abre janela");

        // Sem o segredo, nada.
        let port = url::Url::parse(&endpoint.url).unwrap().port().unwrap();
        let (status, _) = post(&format!("http://127.0.0.1:{port}/outro"), "/v1", body);
        assert_eq!(status, 404);
        let (status, reply) = post(&endpoint.url, "/v1", r#"{"cmd":"sessions.create","session":"suwayomi"}"#);
        assert_eq!((status, reply["session"].as_str()), (200, Some("suwayomi")));
    }
}
