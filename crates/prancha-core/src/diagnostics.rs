//! Diagnóstico: registro em arquivo com rotação, pânicos, filtro de dados pessoais, marca de sessão
//! e o relatório que a pessoa copia para relatar um problema. Nada daqui sai do computador sozinho.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::AppResult;
use crate::{db, library};

/// Pasta dos registros, dentro da pasta de dados.
pub const LOG_DIR: &str = "logs";
/// Nome do arquivo atual (`prancha.log`); os antigos ganham a data no nome.
pub const LOG_FILE: &str = "prancha";
/// Tamanho de cada arquivo antes de girar.
const MAX_FILE_BYTES: u128 = 2_000_000;
/// Arquivos antigos guardados além do atual: 5 no total, cerca de 10 MB.
const KEEP_OLD_FILES: usize = 4;
/// Registro detalhado (nível `debug` do Prancha). Vale a partir da próxima abertura.
pub const VERBOSE_KEY: &str = "diagnostics.verbose";
/// Marca de que o app está aberto. Independente da telemetria, que tem a sua.
const RUNNING_KEY: &str = "diagnostics.running";
/// O processo e a hora da sessão marcada, para achar o motivo do encerramento dela no Android (`exit_reason`).
const SESSION_KEY: &str = "diagnostics.session";
/// Alvo dos registros que vêm da interface.
const UI_TARGET: &str = "interface";
/// Registros da interface aceitos por minuto; o excedente vira uma linha de aviso.
const UI_PER_MINUTE: usize = 30;
const UI_MESSAGE_MAX: usize = 1024;
const UI_DETAIL_MAX: usize = 4096;
/// Linhas e tamanho do relatório.
const REPORT_LOG_LINES: usize = 300;
const REPORT_UPDATES_LINES: usize = 20;
const REPORT_MAX_BYTES: usize = 64 * 1024;
/// Uma linha de registro nunca passa disto.
const LINE_MAX: usize = 2048;

/// Bibliotecas que falam demais no nível `info`.
const NOISY: &[&str] = &["wasmtime", "cranelift_codegen", "cranelift_frontend", "reqwest", "rustls", "hyper", "hyper_util", "tao", "wry", "tauri", "tracing"];

// ---------------------------------------------------------------------------
// Filtro de dados pessoais
// ---------------------------------------------------------------------------

/// Pastas trocadas por apelidos antes de qualquer coisa ser gravada.
struct Places {
    /// (texto em minúsculas ASCII, apelido), da mais específica para a mais geral.
    prefixes: Vec<(String, &'static str)>,
}

static PLACES: OnceLock<Places> = OnceLock::new();

impl Places {
    fn new(data_dir: Option<&Path>, home: Option<&Path>) -> Self {
        let mut prefixes = Vec::new();
        for (path, alias) in [(data_dir, "<dados>"), (home, "~")] {
            let Some(path) = path else { continue };
            let text = path.to_string_lossy().trim_end_matches(['/', '\\']).to_string();
            // Muito curto, trocaria pedaços de outras palavras.
            if text.len() < 4 {
                continue;
            }
            for variant in [text.replace('/', "\\"), text.replace('\\', "/")] {
                let lower = variant.to_ascii_lowercase();
                if !prefixes.iter().any(|(p, _)| *p == lower) {
                    prefixes.push((lower, alias));
                }
            }
        }
        Places { prefixes }
    }
}

/// Liga o filtro às pastas desta instalação. Chamado uma vez, antes do registro começar.
pub fn init_filter(data_dir: &Path) {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    let _ = PLACES.set(Places::new(Some(data_dir), home.as_deref()));
}

/// Tira de um texto o que identifica a pessoa: pastas dela, consultas de endereços, chaves, e-mails.
/// Devolve o próprio texto, sem cópia, quando não há nada a tirar.
pub fn redact(text: &str) -> Cow<'_, str> {
    redact_with(text, PLACES.get())
}

fn redact_with<'a>(text: &'a str, places: Option<&Places>) -> Cow<'a, str> {
    let mut out = Cow::Borrowed(text);
    if let Some(places) = places {
        for (prefix, alias) in &places.prefixes {
            if let Some(changed) = replace_ascii_ci(&out, prefix, alias) {
                out = Cow::Owned(changed);
            }
        }
    }
    if let Some(changed) = strip_url_queries(&out) {
        out = Cow::Owned(changed);
    }
    if let Some(changed) = mask_secrets(&out) {
        out = Cow::Owned(changed);
    }
    if let Some(changed) = mask_emails(&out) {
        out = Cow::Owned(changed);
    }
    if out.len() > LINE_MAX {
        let mut cut = LINE_MAX;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out = Cow::Owned(format!("{}…", &out[..cut]));
    }
    out
}

/// Troca `needle` (já em minúsculas ASCII) sem diferenciar maiúsculas ASCII. `None` se não achou.
fn replace_ascii_ci(text: &str, needle: &str, with: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains(needle) {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (at, _) in lower.match_indices(needle) {
        if at < last {
            continue;
        }
        out.push_str(&text[last..at]);
        out.push_str(with);
        last = at + needle.len();
    }
    out.push_str(&text[last..]);
    Some(out)
}

fn ends_url(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}' | '`')
}

/// Corta `?…` e `#…` de endereços `http(s)://`, onde costumam ir chaves e códigos.
fn strip_url_queries(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("http://") && !lower.contains("https://") {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut rest = 0;
    let mut search = 0;
    while let Some(found) = find_scheme(&lower[search..]) {
        let start = search + found;
        let end = text[start..].find(ends_url).map_or(text.len(), |e| start + e);
        let url = &text[start..end];
        if let Some(cut) = url.find(['?', '#']) {
            out.push_str(&text[rest..start + cut]);
            out.push_str("?…");
            rest = end;
            changed = true;
        }
        search = end.max(start + 1);
    }
    if !changed {
        return None;
    }
    out.push_str(&text[rest..]);
    Some(out)
}

fn find_scheme(lower: &str) -> Option<usize> {
    match (lower.find("http://"), lower.find("https://")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Palavra-chave e o que precisa vir depois dela para o valor seguinte ser mascarado.
const SECRET_KEYS: &[(&str, Sep)] = &[
    ("bearer ", Sep::None),
    ("authorization", Sep::Assign),
    ("access_token", Sep::Assign),
    ("refresh_token", Sep::Assign),
    ("id_token", Sep::Assign),
    ("client_secret", Sep::Assign),
    ("code_verifier", Sep::Assign),
    ("password", Sep::Assign),
    ("senha", Sep::Assign),
    ("token", Sep::Assign),
    ("secret", Sep::Assign),
    ("code", Sep::Equals),
];

#[derive(Clone, Copy)]
enum Sep {
    /// O valor vem logo depois.
    None,
    /// `=` ou `:`, com aspas e espaços em volta.
    Assign,
    /// Só `=`: "code: 42" é um código de erro, não um segredo.
    Equals,
}

fn ends_secret(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '&' | ',' | ';' | '}' | ')' | ']' | '<' | '>')
}

fn mask_secrets(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (key, sep) in SECRET_KEYS {
        for (at, _) in lower.match_indices(key) {
            // A palavra precisa começar ali: "notoken=" não conta, "access_token" é tratado pela chave dele.
            if lower[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            let mut i = at + key.len();
            let bytes = lower.as_bytes();
            match sep {
                Sep::None => {}
                Sep::Assign | Sep::Equals => {
                    while i < bytes.len() && matches!(bytes[i], b'"' | b'\'') {
                        i += 1;
                    }
                    let ok = match sep {
                        Sep::Equals => bytes.get(i) == Some(&b'='),
                        _ => matches!(bytes.get(i), Some(b'=' | b':')),
                    };
                    if !ok {
                        continue;
                    }
                    i += 1;
                    while i < bytes.len() && matches!(bytes[i], b' ' | b'"' | b'\'') {
                        i += 1;
                    }
                    // "Authorization: Bearer x": a chave "bearer " cuida do valor.
                    if lower[i..].starts_with("bearer ") {
                        continue;
                    }
                }
            }
            let end = text[i..].find(ends_secret).map_or(text.len(), |e| i + e);
            if end > i {
                ranges.push((i, end));
            }
        }
    }
    if ranges.is_empty() {
        return None;
    }
    ranges.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end) in ranges {
        if start < last {
            continue;
        }
        out.push_str(&text[last..start]);
        out.push_str("***");
        last = end;
    }
    out.push_str(&text[last..]);
    Some(out)
}

fn email_local(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

fn email_domain(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-')
}

/// `fulano@exemplo.com` vira `f***@exemplo.com`.
fn mask_emails(text: &str) -> Option<String> {
    if !text.contains('@') {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut changed = false;
    for (at, _) in text.match_indices('@') {
        if at < last {
            continue;
        }
        let start = text[..at].char_indices().rev().take_while(|(_, c)| email_local(*c)).last().map_or(at, |(i, _)| i);
        let domain_end = text[at + 1..].find(|c: char| !email_domain(c)).map_or(text.len(), |e| at + 1 + e);
        let domain = text[at + 1..domain_end].trim_end_matches('.');
        // O fim precisa parecer um domínio (`.com`, `.br`): `pacote@1.2` é versão, não e-mail.
        let tld_ok = domain.rsplit_once('.').is_some_and(|(_, tld)| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()));
        if start == at || start < last || !tld_ok || domain.starts_with('.') {
            continue;
        }
        let first = text[start..].chars().next().unwrap_or('*');
        out.push_str(&text[last..start]);
        out.push(first);
        out.push_str("***");
        last = at;
        changed = true;
    }
    if !changed {
        return None;
    }
    out.push_str(&text[last..]);
    Some(out)
}

// ---------------------------------------------------------------------------
// Registro em arquivo
// ---------------------------------------------------------------------------

pub fn log_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(LOG_DIR)
}

fn log_file(data_dir: &Path) -> PathBuf {
    log_dir(data_dir).join(format!("{LOG_FILE}.log"))
}

/// Lê a preferência de registro detalhado direto do banco, antes de o núcleo abrir.
/// Qualquer falha aqui só significa o nível normal.
pub fn verbose_from_db(db_path: &Path) -> bool {
    let Ok(conn) = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return false };
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [VERBOSE_KEY], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Os alvos do `log` que só fazem barulho: ficam em aviso. O plugin de registro mora no app (`prancha-app`).
pub const NOISY_TARGETS: &[&str] = NOISY;
/// Tamanho máximo de cada arquivo do registro e quantos antigos ficam.
pub const MAX_LOG_FILE_BYTES: u128 = MAX_FILE_BYTES;
pub const KEEP_OLD_LOG_FILES: usize = KEEP_OLD_FILES;
/// Os crates do Prancha, que o registro detalhado abre em depuração.
pub const OWN_TARGETS: &[&str] = &["prancha_core", "prancha_app", "prancha_lib"];

/// Uma linha do registro, já sem dados pessoais.
pub fn format_line(level: log::Level, target: &str, message: &str) -> String {
    format!("{} {:<5} {}: {}", timestamp(), level, short_target(target), redact(message))
}

/// `2026-12-14T19:44:05.123-03:00`, no fuso do computador (UTC se não der para saber).
fn timestamp() -> String {
    use time::macros::format_description;
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let format = format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3][offset_hour sign:mandatory]:[offset_minute]");
    now.format(&format).unwrap_or_default()
}

/// `prancha_core::extensions::downloads` vira `extensions::downloads`.
fn short_target(target: &str) -> &str {
    OWN_TARGETS.iter().find_map(|own| target.strip_prefix(own).and_then(|rest| rest.strip_prefix("::"))).unwrap_or(target)
}

/// Pânicos vão para o registro antes do comportamento padrão.
pub fn install_panic_hook(verbose: bool) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_else(|| "?".into());
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "pânico sem mensagem".into());
        let thread = std::thread::current().name().unwrap_or("sem nome").to_string();
        if verbose {
            let mut trace = std::backtrace::Backtrace::force_capture().to_string();
            trace.truncate(8 * 1024);
            log::error!(target: "panic", "thread {thread} em {place}: {what}\n{trace}");
        } else {
            log::error!(target: "panic", "thread {thread} em {place}: {what}");
        }
        previous(info);
    }));
}

// ---------------------------------------------------------------------------
// Registros vindos da interface
// ---------------------------------------------------------------------------

/// De onde a interface relata. Lista fechada: nada livre vira alvo de registro.
const UI_SCOPES: &[&str] = &["app", "screen", "reader", "window", "promise", "page"];

struct UiGate {
    window: VecDeque<Instant>,
    dropped: usize,
}

static UI_GATE: Mutex<UiGate> = Mutex::new(UiGate { window: VecDeque::new(), dropped: 0 });

/// Quantos registros da interface cabem agora, e quantos foram omitidos desde o último aceito.
fn ui_admit(now: Instant) -> Option<usize> {
    let mut gate = UI_GATE.lock().unwrap_or_else(|e| e.into_inner());
    while gate.window.front().is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60)) {
        gate.window.pop_front();
    }
    if gate.window.len() >= UI_PER_MINUTE {
        gate.dropped += 1;
        return None;
    }
    gate.window.push_back(now);
    Some(std::mem::take(&mut gate.dropped))
}

fn clip(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut cut = max;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    &text[..cut]
}

/// Grava um erro relatado pela interface. Nunca falha: registro não pode virar um segundo erro.
pub fn log_from_ui(level: &str, scope: &str, message: &str, detail: Option<&str>) {
    let Some(scope) = UI_SCOPES.iter().find(|s| **s == scope) else { return };
    let Some(dropped) = ui_admit(Instant::now()) else { return };
    let level = if level == "error" { log::Level::Error } else { log::Level::Warn };
    if dropped > 0 {
        log::warn!(target: UI_TARGET, "{dropped} mensagens da interface omitidas");
    }
    let message = clip(message, UI_MESSAGE_MAX);
    match detail.map(|d| clip(d, UI_DETAIL_MAX)).filter(|d| !d.trim().is_empty()) {
        Some(detail) => log::log!(target: UI_TARGET, level, "[{scope}] {message}\n{}", detail.trim_end()),
        None => log::log!(target: UI_TARGET, level, "[{scope}] {message}"),
    }
}

// ---------------------------------------------------------------------------
// Sessão interrompida
// ---------------------------------------------------------------------------

/// (a sessão anterior terminou sem fechar, o aviso ainda não foi mostrado).
static PREVIOUS_RUN: Mutex<(bool, bool)> = Mutex::new((false, false));

/// Na abertura: lembra se a sessão anterior não fechou direito e marca esta como aberta.
pub fn on_launch(conn: &Connection) -> AppResult<bool> {
    let crashed = library::get_setting(conn, RUNNING_KEY)?.and_then(|v| v.as_bool()).unwrap_or(false);
    mark_running(conn)?;
    *PREVIOUS_RUN.lock().unwrap_or_else(|e| e.into_inner()) = (crashed, crashed);
    if crashed {
        log::warn!("a sessão anterior terminou sem fechar o Prancha");
    }
    Ok(crashed)
}

/// A sessão que está com a marca de aberta.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub pid: u32,
    pub started_at: i64,
}

pub fn mark_running(conn: &Connection) -> AppResult<()> {
    let session = Session { pid: std::process::id(), started_at: db::now_ms() };
    library::set_setting(conn, SESSION_KEY, &json!(session))?;
    library::set_setting(conn, RUNNING_KEY, &json!(true))
}

/// Antes de [`on_launch`]: a sessão anterior, se ela não fechou normalmente.
pub fn open_session(conn: &Connection) -> AppResult<Option<Session>> {
    if !library::get_setting(conn, RUNNING_KEY)?.and_then(|v| v.as_bool()).unwrap_or(false) {
        return Ok(None);
    }
    Ok(Some(library::get_setting(conn, SESSION_KEY)?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()))
}

/// No fechamento normal.
pub fn on_exit(conn: &Connection) -> AppResult<()> {
    conn.execute("DELETE FROM settings WHERE key IN (?1, ?2)", [RUNNING_KEY, SESSION_KEY])?;
    Ok(())
}

/// Se a sessão anterior terminou sem fechar o app (para o relatório).
pub fn previous_run_crashed() -> bool {
    PREVIOUS_RUN.lock().unwrap_or_else(|e| e.into_inner()).0
}

/// O aviso para a interface sai uma vez só por abertura.
fn take_crash_notice() -> bool {
    std::mem::take(&mut PREVIOUS_RUN.lock().unwrap_or_else(|e| e.into_inner()).1)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub previous_run_crashed: bool,
    pub verbose: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub e2e_fault: Option<String>,
}

pub fn status(conn: &Connection) -> AppResult<Status> {
    let verbose = library::get_setting(conn, VERBOSE_KEY)?.and_then(|v| v.as_bool()).unwrap_or(false);
    Ok(Status { previous_run_crashed: take_crash_notice(), verbose, e2e_fault: e2e_fault() })
}

/// Só em builds de depuração (E2E): `PRANCHA_E2E_FAULT=screen|reader` faz uma tela falhar de propósito.
#[cfg(debug_assertions)]
fn e2e_fault() -> Option<String> {
    let fault = std::env::var("PRANCHA_E2E_FAULT").ok()?;
    matches!(fault.as_str(), "screen" | "reader").then_some(fault)
}

#[cfg(not(debug_assertions))]
fn e2e_fault() -> Option<String> {
    None
}

// ---------------------------------------------------------------------------
// Relatório
// ---------------------------------------------------------------------------

/// As últimas `max` linhas de um arquivo, sem carregar o arquivo inteiro na memória.
pub fn tail(path: &Path, max: usize) -> Vec<String> {
    let Ok(file) = File::open(path) else { return Vec::new() };
    let mut lines = VecDeque::with_capacity(max + 1);
    for line in BufReader::new(file).split(b'\n').map_while(Result::ok) {
        lines.push_back(String::from_utf8_lossy(&line).trim_end_matches('\r').to_string());
        if lines.len() > max {
            lines.pop_front();
        }
    }
    lines.into()
}

/// O que o relatório precisa saber do app, além do banco.
pub struct ReportMeta {
    pub version: String,
    pub tauri: String,
    pub webview: String,
    pub os: String,
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(-1)
}

fn number(n: i64) -> String {
    if n < 0 {
        return "?".into();
    }
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn yes_no(on: bool) -> &'static str {
    if on { "sim" } else { "não" }
}

/// Texto pronto para colar numa issue: versões, sistema, contagens e o fim do registro.
/// Sem títulos, caminhos, nomes de coleção nem identificador da telemetria.
pub fn report(conn: &Connection, data_dir: &Path, meta: &ReportMeta, telemetry_on: bool, crashed: bool) -> String {
    let mut out = String::new();
    let schema: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap_or(-1);
    out.push_str(&format!("Prancha {} (banco {}, Tauri {}, WebView2 {})\n", meta.version, schema, meta.tauri, meta.webview));
    out.push_str(&format!("{}, {}\n", meta.os, std::env::consts::ARCH));
    out.push_str(&format!("Gerado em {}\n", timestamp()));
    let verbose = library::get_setting(conn, VERBOSE_KEY).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false);
    let mal = count(conn, "SELECT count(*) FROM mal_account WHERE state = 'connected'") > 0;
    out.push_str(&format!("Sessão anterior terminou de forma inesperada: {}\n", yes_no(crashed)));
    out.push_str(&format!("Telemetria: {} · MyAnimeList conectado: {} · Registro detalhado: {}\n\n", yes_no(telemetry_on), yes_no(mal), yes_no(verbose)));

    out.push_str(&format!(
        "Biblioteca: {} HQs ({} ausentes), {} obras online acompanhadas, {} coleções\n",
        number(count(conn, "SELECT count(*) FROM comics")),
        number(count(conn, "SELECT count(*) FROM comics WHERE missing = 1")),
        number(count(conn, "SELECT count(*) FROM online_series WHERE following = 1")),
        number(count(conn, "SELECT count(*) FROM collections")),
    ));
    out.push_str(&format!(
        "Downloads: {} na fila, {} pausados, {} com falha\n",
        number(count(conn, "SELECT count(*) FROM chapter_downloads WHERE status IN ('queued', 'running')")),
        number(count(conn, "SELECT count(*) FROM chapter_downloads WHERE status = 'paused'")),
        number(count(conn, "SELECT count(*) FROM chapter_downloads WHERE status = 'failed'")),
    ));
    let extensions: Vec<String> = conn
        .prepare("SELECT id, version FROM installed_extensions ORDER BY id")
        .and_then(|mut s| s.query_map([], |r| Ok(format!("{} {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect())
        .unwrap_or_default();
    if extensions.is_empty() {
        out.push_str("Extensões: nenhuma\n");
    } else {
        out.push_str(&format!("Extensões: {}\n", extensions.join(", ")));
    }

    let header_len = out.len();
    let mut section = |title: &str, lines: Vec<String>| {
        if lines.is_empty() {
            return;
        }
        out.push_str(&format!("\n{title}\n"));
        for line in lines {
            out.push_str(&redact(&line));
            out.push('\n');
        }
    };
    section(&format!("Últimas linhas de {LOG_FILE}.log"), tail(&log_file(data_dir), REPORT_LOG_LINES));
    section("Últimas linhas de updates.log", tail(&data_dir.join("updates.log"), REPORT_UPDATES_LINES));

    if out.len() > REPORT_MAX_BYTES {
        // Fica o cabeçalho e o fim do registro, que é o que importa.
        let keep_from = out.len() - (REPORT_MAX_BYTES - header_len - 64);
        let mut cut = keep_from;
        while !out.is_char_boundary(cut) {
            cut += 1;
        }
        let tail_text = out[cut..].to_string();
        out.truncate(header_len);
        out.push_str("\n[início do registro omitido por tamanho]\n");
        out.push_str(&tail_text);
    }
    out
}

/// Versão do Windows, como `Windows 10.0.26100.2605`, ou da distribuição, como `Linux (Ubuntu 24.04.5 LTS)`. Nos outros, o nome do sistema.
pub fn os_description() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("cmd").args(["/c", "ver"]).creation_flags(CREATE_NO_WINDOW).output() {
            // A saída vem na página de código do console ("versão" quebra em UTF-8): fica só o número.
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(number) = text.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|part| part.contains('.')).max_by_key(|part| part.len()) {
                return format!("Windows {number}");
            }
        }
        "Windows".into()
    }
    #[cfg(target_os = "linux")]
    {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        linux_name(&release).map_or_else(|| "Linux".into(), |name| format!("Linux ({name})"))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        std::env::consts::OS.to_string()
    }
}

/// O nome da distribuição no `/etc/os-release`.
#[cfg(target_os = "linux")]
fn linux_name(release: &str) -> Option<String> {
    let name = release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="))?.trim().trim_matches(['"', '\'']);
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places() -> Places {
        Places::new(Some(Path::new(r"C:\Users\Joana\AppData\Roaming\app.prancha")), Some(Path::new(r"C:\Users\Joana")))
    }

    fn clean(text: &str) -> String {
        redact_with(text, Some(&places())).into_owned()
    }

    #[test]
    fn troca_pastas_da_pessoa_sem_diferenciar_maiusculas() {
        assert_eq!(clean(r"falhou em C:\Users\Joana\Downloads\hq.cbz"), r"falhou em ~\Downloads\hq.cbz");
        assert_eq!(clean("falhou em c:/users/JOANA/Downloads"), "falhou em ~/Downloads");
        assert_eq!(clean(r"banco em C:\Users\Joana\AppData\Roaming\app.prancha\prancha.db"), r"banco em <dados>\prancha.db");
    }

    #[test]
    fn corta_consulta_e_fragmento_de_enderecos() {
        assert_eq!(clean("GET https://site.com/a/b?token=abc&x=1 falhou"), "GET https://site.com/a/b?… falhou");
        assert_eq!(clean("volta para http://localhost:3641/callback#access_token=xyz"), "volta para http://localhost:3641/callback?…");
        assert_eq!(clean("sem consulta: https://site.com/a"), "sem consulta: https://site.com/a");
    }

    #[test]
    fn mascara_chaves_e_tokens() {
        assert_eq!(clean("Authorization: Bearer abc.def"), "Authorization: Bearer ***");
        assert_eq!(clean(r#"{"access_token":"abc","expires":1}"#), r#"{"access_token":"***","expires":1}"#);
        assert_eq!(clean("refresh_token=xyz&a=1"), "refresh_token=***&a=1");
        assert_eq!(clean("senha: 1234"), "senha: ***");
        assert_eq!(clean("code=AbC123 recebido"), "code=*** recebido");
        // Texto comum com as mesmas palavras fica como está.
        assert_eq!(clean("o token expirou; código: database"), "o token expirou; código: database");
        assert_eq!(clean("myanimelist: capítulo não enfileirado: database"), "myanimelist: capítulo não enfileirado: database");
    }

    #[test]
    fn mascara_emails() {
        assert_eq!(clean("conta fulano.silva@exemplo.com.br conectada"), "conta f***@exemplo.com.br conectada");
        assert_eq!(clean("usuário @alguem no fórum"), "usuário @alguem no fórum");
        assert_eq!(clean("pacote foo@1.2"), "pacote foo@1.2");
    }

    #[test]
    fn texto_sem_nada_a_tirar_nao_e_copiado() {
        let p = places();
        assert!(matches!(redact_with("verificação da biblioteca: 12 obras consultadas", Some(&p)), Cow::Borrowed(_)));
    }

    #[test]
    fn linha_longa_e_cortada_em_limite_de_caractere() {
        let long = "á".repeat(LINE_MAX);
        let out = clean(&long);
        assert!(out.len() <= LINE_MAX + "…".len());
        assert!(out.ends_with('…'));
    }

    #[test]
    fn tail_devolve_as_ultimas_linhas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.log");
        assert!(tail(&path, 3).is_empty());
        std::fs::write(&path, "1\n2\r\n3\n4").unwrap();
        assert_eq!(tail(&path, 3), ["2", "3", "4"]);
        assert_eq!(tail(&path, 10), ["1", "2", "3", "4"]);
    }

    #[test]
    fn marca_de_sessao_detecta_saida_inesperada() {
        let conn = db::open_in_memory().unwrap();
        assert!(!on_launch(&conn).unwrap());
        // Sem fechar: a próxima abertura sabe.
        assert!(on_launch(&conn).unwrap());
        on_exit(&conn).unwrap();
        assert!(!on_launch(&conn).unwrap());
        // A telemetria tem a própria chave e não interfere.
        library::set_setting(&conn, "telemetry.running", &json!(true)).unwrap();
        on_exit(&conn).unwrap();
        assert!(!on_launch(&conn).unwrap());
    }

    #[test]
    fn status_entrega_o_aviso_uma_vez() {
        let conn = db::open_in_memory().unwrap();
        on_launch(&conn).unwrap();
        on_launch(&conn).unwrap();
        assert!(status(&conn).unwrap().previous_run_crashed);
        assert!(!status(&conn).unwrap().previous_run_crashed);
    }

    #[test]
    fn interface_tem_limite_por_minuto() {
        let start = Instant::now();
        {
            let mut gate = UI_GATE.lock().unwrap();
            gate.window.clear();
            gate.dropped = 0;
        }
        for _ in 0..UI_PER_MINUTE {
            assert_eq!(ui_admit(start), Some(0));
        }
        assert_eq!(ui_admit(start), None);
        assert_eq!(ui_admit(start), None);
        // Passado um minuto, o próximo entra e conta os omitidos.
        assert_eq!(ui_admit(start + Duration::from_secs(61)), Some(2));
    }

    #[test]
    fn relatorio_nao_leva_titulos_caminhos_nem_identificador() {
        let dir = tempfile::tempdir().unwrap();
        let conn = db::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO comics (path, file_name, format, fingerprint, title, added_at, updated_at) VALUES ('C:\\Users\\Joana\\hq\\Segredo.cbz', 'Segredo.cbz', 'cbz', 'f', 'Título Secreto', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO collections (name, created_at, updated_at) VALUES ('Coleção Íntima', 1, 1)", []).unwrap();
        library::set_setting(&conn, "telemetry.installId", &json!("id-de-instalacao-123")).unwrap();
        std::fs::create_dir_all(log_dir(dir.path())).unwrap();
        std::fs::write(log_file(dir.path()), "linha 1\nlinha 2\n").unwrap();
        let meta = ReportMeta { version: "9.9.9".into(), tauri: "2".into(), webview: "131".into(), os: "Windows".into() };
        let text = report(&conn, dir.path(), &meta, false, true);
        assert!(text.starts_with("Prancha 9.9.9 (banco "));
        assert!(text.contains("Biblioteca: 1 HQs"));
        assert!(text.contains("terminou de forma inesperada: sim"));
        assert!(text.contains("linha 2"));
        for secret in ["Título Secreto", "Segredo.cbz", "Joana", "Coleção Íntima", "id-de-instalacao-123"] {
            assert!(!text.contains(secret), "o relatório vazou {secret}");
        }
    }

    #[test]
    fn relatorio_respeita_o_tamanho_maximo() {
        let dir = tempfile::tempdir().unwrap();
        let conn = db::open_in_memory().unwrap();
        std::fs::create_dir_all(log_dir(dir.path())).unwrap();
        let line = format!("{}\n", "x".repeat(1000));
        std::fs::write(log_file(dir.path()), line.repeat(REPORT_LOG_LINES)).unwrap();
        let meta = ReportMeta { version: "1".into(), tauri: "2".into(), webview: "3".into(), os: "Windows".into() };
        let text = report(&conn, dir.path(), &meta, false, false);
        assert!(text.len() <= REPORT_MAX_BYTES);
        assert!(text.contains("[início do registro omitido por tamanho]"));
        assert!(text.starts_with("Prancha 1"));
    }

    #[test]
    fn numeros_com_separador_de_milhar() {
        assert_eq!(number(0), "0");
        assert_eq!(number(1204), "1.204");
        assert_eq!(number(1_234_567), "1.234.567");
        assert_eq!(number(-1), "?");
    }
}
