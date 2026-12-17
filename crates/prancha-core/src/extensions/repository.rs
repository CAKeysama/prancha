//! Repositórios de extensões: manifesto, índice assinado, confiança e catálogo local.
//! Formato documentado em `docs/extensions/REPOSITORY_FORMAT.md`.

use std::collections::HashSet;
use std::time::Duration;

use ed25519_dalek::VerifyingKey;
use reqwest::Url;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::mihon_store::{self, DecodeError, Document};
use super::net::{Access, Limits, Net, NetError, Request, Response};
use super::{signing, suwayomi};
use crate::core::Core;
use crate::db::now_ms;
use crate::error::{AppError, AppResult};

pub const MANIFEST_FILE: &str = "prancha-repo.json";
pub const RUNTIME: &str = "wasm-component";
pub const API_VERSION: &str = "1";
pub const MAX_ARTIFACT_BYTES: u64 = 32 * 1024 * 1024;
pub const MIHON_MESSAGE: &str = "Este repositório distribui extensões para Mihon e não possui pacotes compatíveis com o Prancha.";

const SCHEMA_VERSION: u64 = 1;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// Vale para o índice assinado e para a loja do Mihon, contado depois de descomprimir.
/// O Keiyoushi de 17/12/2026 tem 1731 extensões: 0,9 MB em protobuf (128 KB em gzip) e 1,8 MB em JSON.
pub const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
/// O endereço que o Mihon e o Keiyoushi divulgam para a loja de extensões.
const MIHON_STORE_FILE: &str = "index.pb";
const MAX_SIGNATURE_BYTES: u64 = 1024;
const MAX_ICON_CHARS: usize = 44 * 1024; // 32 KB em base64
pub const MAX_TEXT_CHARS: usize = 2000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Repositórios sincronizados ao mesmo tempo.
const SYNC_CONCURRENCY: usize = 4;

// ---------------------------------------------------------------------------
// Formatos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    website: Option<String>,
    index_url: String,
    public_key: String,
    /// A loja do Mihon já traz a lista: o catálogo vem do mesmo download.
    #[serde(skip)]
    catalog: Option<Fetched>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    schema_version: u64,
    repository_id: String,
    generated_at: String,
    extensions: Vec<ExtensionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    pub languages: Vec<String>,
    pub runtime: String,
    pub api_version: String,
    pub min_app_version: String,
    #[serde(default)]
    pub max_app_version: Option<String>,
    pub artifact_url: String,
    pub size: u64,
    pub sha256: String,
    pub signature_url: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub supported_kinds: Vec<String>,
    pub content_rating: String,
    pub sources: Vec<EntrySource>,
    pub capabilities: Capabilities,
}

/// A chave fixada de um repositório. No Mihon é a impressão digital do certificado que assina os pacotes:
/// quem confere o pacote seria o Mihon, e o Prancha só garante que o repositório continua anunciando a mesma.
#[derive(PartialEq)]
enum Key {
    Signed(VerifyingKey),
    Mihon(String),
}

impl Key {
    fn parse(text: &str) -> Option<Key> {
        signing::parse_public_key(text).map(Key::Signed).or_else(|| is_sha256_hex(text).then(|| Key::Mihon(text.to_string())))
    }

    fn fingerprint(&self) -> String {
        match self {
            Key::Signed(key) => signing::fingerprint(key),
            Key::Mihon(fingerprint) => fingerprint.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EntrySource {
    pub id: String,
    pub name: String,
    pub language: String,
    pub content_rating: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub network: bool,
    pub storage: bool,
    pub authentication: bool,
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
}

// ---------------------------------------------------------------------------
// Validação
// ---------------------------------------------------------------------------

fn invalid(message: impl Into<String>) -> AppError {
    AppError::user("repo_invalid", message)
}

fn mihon() -> AppError {
    AppError::user("repo_mihon", MIHON_MESSAGE)
}

fn megabytes(bytes: u64) -> String {
    if bytes < 1024 * 1024 { format!("{} KB", bytes / 1024) } else { format!("{} MB", bytes / (1024 * 1024)) }
}

fn network_error(error: NetError, url: &str, max_bytes: u64) -> AppError {
    match error {
        NetError::Blocked(why) => AppError::user("repo_blocked", format!("Endereço não permitido: {why}.")),
        NetError::TooLarge => invalid(format!("O arquivo {url} passa do limite de {} para este tipo de arquivo.", megabytes(max_bytes))),
        NetError::Cancelled => AppError::user("cancelled", "Operação cancelada."),
        NetError::Timeout => AppError::user("repo_network", "O servidor demorou demais para responder."),
        NetError::Network(why) => {
            log::warn!("repositório: {why}");
            AppError::user("repo_network", "Não foi possível conectar ao repositório.")
        }
    }
}

/// Identificadores estáveis: letras minúsculas, dígitos, `.`, `-` e `_`, sem começar por pontuação.
pub fn is_valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
}

pub fn short_text(text: &str, limit: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= limit && !text.chars().any(char::is_control)
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// `exemplo.com` ou `*.exemplo.com`, sem esquema, porta ou caminho.
fn is_valid_host_pattern(pattern: &str, net: &Net) -> bool {
    if net.allows_loopback() && pattern == "127.0.0.1" {
        return true;
    }
    let host = pattern.strip_prefix("*.").unwrap_or(pattern);
    host.contains('.')
        && host.len() <= 253
        && host.split('.').all(|label| !label.is_empty() && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        && !host.rsplit('.').next().unwrap_or_default().chars().all(|c| c.is_ascii_digit())
}

fn is_valid_icon(icon: &str) -> bool {
    icon.len() <= MAX_ICON_CHARS && ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/webp;base64,"].iter().any(|p| icon.starts_with(p))
}

fn check_public_url(net: &Net, url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| net.check(&u, Access::Public).is_ok())
}

fn validate_entry(net: &Net, entry: &ExtensionEntry) -> Result<(), String> {
    if !is_valid_id(&entry.id) {
        return Err(format!("o identificador `{}` não é válido", entry.id));
    }
    let name = &entry.id;
    if !short_text(&entry.name, 120) {
        return Err(format!("{name}: nome inválido"));
    }
    if semver::Version::parse(&entry.version).is_err() {
        return Err(format!("{name}: versão inválida"));
    }
    if semver::Version::parse(&entry.min_app_version).is_err() || entry.max_app_version.as_deref().is_some_and(|v| semver::Version::parse(v).is_err()) {
        return Err(format!("{name}: versão do Prancha inválida"));
    }
    if entry.description.as_deref().is_some_and(|d| !d.is_empty() && !short_text(d, MAX_TEXT_CHARS)) || entry.authors.iter().any(|a| !short_text(a, 120)) {
        return Err(format!("{name}: texto inválido"));
    }
    if entry.languages.is_empty() || entry.languages.iter().any(|l| !short_text(l, 20)) {
        return Err(format!("{name}: idiomas inválidos"));
    }
    if !check_public_url(net, &entry.artifact_url) || !check_public_url(net, &entry.signature_url) {
        return Err(format!("{name}: endereço de pacote não permitido"));
    }
    if entry.size == 0 || entry.size > MAX_ARTIFACT_BYTES {
        return Err(format!("{name}: tamanho de pacote fora do limite"));
    }
    if !is_sha256_hex(&entry.sha256) {
        return Err(format!("{name}: SHA-256 inválido"));
    }
    // Um índice assinado não pode pedir para rodar fora do isolamento.
    if entry.runtime == suwayomi::RUNTIME {
        return Err(format!("{name}: runtime exclusivo de repositórios do Mihon"));
    }
    if entry.icon.as_deref().is_some_and(|icon| !is_valid_icon(icon)) {
        return Err(format!("{name}: ícone inválido"));
    }
    if !is_known_rating(&entry.content_rating) {
        return Err(format!("{name}: classificação de conteúdo inválida"));
    }
    if entry.sources.is_empty() {
        return Err(format!("{name}: nenhuma fonte declarada"));
    }
    for source in &entry.sources {
        if !is_valid_id(&source.id) || !short_text(&source.name, 120) || !short_text(&source.language, 20) || !is_known_rating(&source.content_rating) {
            return Err(format!("{name}: fonte inválida"));
        }
    }
    let capabilities = &entry.capabilities;
    if capabilities.allowed_hosts.iter().any(|h| !is_valid_host_pattern(h, net)) {
        return Err(format!("{name}: host autorizado inválido"));
    }
    if capabilities.network && capabilities.allowed_hosts.is_empty() {
        return Err(format!("{name}: acesso à rede sem hosts autorizados"));
    }
    // A tela diria "sem rede", e o Prancha ainda baixaria capas e páginas desses hosts.
    if !capabilities.network && !capabilities.allowed_hosts.is_empty() {
        return Err(format!("{name}: hosts autorizados sem acesso à rede"));
    }
    if !short_text(&entry.runtime, 40) || !short_text(&entry.api_version, 20) || entry.supported_kinds.iter().any(|kind| !short_text(kind, 40)) {
        return Err(format!("{name}: runtime, API ou tipos de conteúdo inválidos"));
    }
    Ok(())
}

fn is_known_rating(rating: &str) -> bool {
    matches!(rating, "general" | "teen" | "adult" | "unknown")
}

/// Motivo pelo qual esta versão do Prancha não pode usar a extensão.
pub fn incompatibility(entry: &ExtensionEntry, app_version: &str) -> Option<String> {
    if entry.runtime != RUNTIME && entry.runtime != suwayomi::RUNTIME {
        return Some(format!("Usa o runtime “{}”, que o Prancha não conhece.", entry.runtime));
    }
    if entry.api_version != API_VERSION {
        return Some(format!("Usa a versão {} da API de extensões. Esta versão do Prancha usa a {API_VERSION}.", entry.api_version));
    }
    let app = semver::Version::parse(app_version).ok()?;
    if semver::Version::parse(&entry.min_app_version).is_ok_and(|min| app < min) {
        return Some(format!("Exige o Prancha {} ou mais novo.", entry.min_app_version));
    }
    if entry.max_app_version.as_deref().and_then(|v| semver::Version::parse(v).ok()).is_some_and(|max| app > max) {
        return Some(format!("Funciona até o Prancha {}.", entry.max_app_version.as_deref().unwrap_or_default()));
    }
    None
}

/// `2026-11-01T12:00:00Z`, com frações de segundo opcionais, em milissegundos Unix.
fn parse_utc(text: &str) -> Option<i64> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (date.next()??, date.next()??, date.next()??);
    let (time, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut time = time.splitn(3, ':').map(|p| p.parse::<i64>().ok());
    let (hh, mm, ss) = (time.next()??, time.next()??, time.next()??);
    if !(0..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 || hh < 0 || mm < 0 || ss < 0 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis = if fraction.is_empty() { 0 } else { format!("{fraction:0<3}")[..3].parse::<i64>().ok()? };
    // Dias desde a época (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + hh * 3600 + mm * 60 + ss) * 1000 + millis)
}

// ---------------------------------------------------------------------------
// Rede
// ---------------------------------------------------------------------------

fn fetch(net: &Net, url: &str, max_bytes: u64, etag: Option<&str>) -> AppResult<Response> {
    let response = net.get(url, Access::Public, Limits { max_bytes, timeout: REQUEST_TIMEOUT }, Request { etag, ..Default::default() }).map_err(|e| network_error(e, url, max_bytes))?;
    log::debug!("repositório: GET {url} -> {} ({} bytes)", response.status, response.body.len());
    Ok(response)
}

/// O servidor respondeu, mas não com o arquivo.
fn status_error(url: &str, status: u16) -> AppError {
    log::warn!("repositório: GET {url} respondeu HTTP {status}");
    AppError::user("repo_missing", format!("O repositório respondeu HTTP {status} em {url}."))
}

fn store_error(url: &str, error: DecodeError) -> AppError {
    match error {
        DecodeError::TooLarge => invalid(format!("O arquivo {url} passa do limite de {} depois de descomprimido.", megabytes(MAX_INDEX_BYTES))),
        DecodeError::Invalid(why) => invalid(format!("O arquivo {url} não é válido: {why}.")),
    }
}

fn parse_address(address: &str) -> AppResult<Url> {
    let text = address.trim();
    let with_scheme = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    Url::parse(&with_scheme)
        .ok()
        .filter(|url| url.host_str().is_some_and(|host| host.contains('.') || host == "localhost"))
        .ok_or_else(|| AppError::user("repo_address", "Esse endereço não é válido. Informe algo como https://exemplo.com/prancha-repo.json."))
}

fn sibling(base: &Url, file: &str) -> Option<Url> {
    let mut url = base.clone();
    url.path_segments_mut().ok()?.pop_if_empty().push(file);
    Some(url)
}

fn names_a_mihon_file(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    path.ends_with(".apk") || path.ends_with("/index.min.json") || path.ends_with("/index.pb")
}

/// `repo.json` do Mihon (`{"meta": {...}}`), a loja nova em JSON (`signingKey` e a lista) ou `index.min.json` (lista com `pkg` e `apk`).
fn is_mihon_document(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.first().is_some_and(|item| item.get("pkg").is_some() && item.get("apk").is_some()),
        Value::Object(fields) => {
            !fields.contains_key("schemaVersion")
                && (fields.get("meta").is_some_and(|meta| meta.get("name").is_some())
                    || (fields.contains_key("signingKey") && (fields.contains_key("extensionList") || fields.contains_key("extensionListUrl"))))
        }
        _ => false,
    }
}

/// A pasta de um arquivo.
fn folder_of(url: &Url) -> Url {
    let mut folder = url.clone();
    if let Ok(mut segments) = folder.path_segments_mut() {
        segments.pop();
    }
    folder
}

fn is_legacy_mihon_file(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    path.ends_with("/repo.json") || path.ends_with("/index.min.json")
}

/// Endereço guardado antes da loja v2 (`repo.json` ou `index.min.json`). O componente das extensões não lê mais esses arquivos
/// quando o repositório os apaga, então a instalação sincroniza antes para levar o endereço atual.
pub fn is_legacy_mihon_address(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| is_legacy_mihon_file(&url))
}

/// Onde procurar a loja, na ordem. O primeiro que existir vale.
///
/// O Keiyoushi apagou o `repo.json` e o `index.min.json` em 16/12/2026 (commit 37b9fa6 do branch `repo`). O último `repo.json`
/// publicado apontava, em `index_v2`, para o `index.pb` da mesma pasta, que é o endereço divulgado desde então. Quem guardou o
/// endereço antigo segue para a loja da mesma pasta, e a chave fixada continua sendo conferida antes de qualquer troca.
fn mihon_candidates(address: &Url) -> Vec<Url> {
    let path = address.path();
    let is_folder = path.ends_with('/') || !path.rsplit('/').next().unwrap_or_default().contains('.');
    if is_legacy_mihon_file(address) {
        let folder = folder_of(address);
        [sibling(&folder, "repo.json"), sibling(&folder, MIHON_STORE_FILE)].into_iter().flatten().collect()
    } else if is_folder {
        [sibling(address, MIHON_STORE_FILE), sibling(address, "repo.json")].into_iter().flatten().collect()
    } else {
        vec![address.clone()]
    }
}

/// Procura a loja de um repositório do Mihon. `None` quando nenhum arquivo do Mihon existe no endereço.
/// `first` é a resposta do primeiro candidato, quando quem chamou já a baixou.
fn find_mihon(net: &Net, address: &Url, mut first: Option<Response>) -> AppResult<Option<(String, Manifest, Key)>> {
    if address.path().to_ascii_lowercase().ends_with(".apk") {
        return Err(mihon());
    }
    let candidates = mihon_candidates(address);
    for (at, candidate) in candidates.iter().enumerate() {
        let response = match first.take() {
            Some(response) if at == 0 => response,
            _ => fetch(net, candidate.as_str(), MAX_INDEX_BYTES, None)?,
        };
        if matches!(response.status, 404 | 410) {
            log::info!("repositório do Mihon: {candidate} respondeu HTTP {}", response.status);
            continue;
        }
        if !response.is_success() {
            return Err(status_error(candidate.as_str(), response.status));
        }
        return read_mihon_document(net, candidate, &response).map(Some);
    }
    // Só a lista antiga, sem chave nem pacotes para o Suwayomi.
    let only_old_list = sibling(&if is_legacy_mihon_file(address) { folder_of(address) } else { address.clone() }, "index.min.json")
        .and_then(|url| fetch(net, url.as_str(), MAX_INDEX_BYTES, None).ok())
        .is_some_and(|r| r.is_success() && serde_json::from_slice::<Value>(&r.body).is_ok_and(|v| is_mihon_document(&v)));
    if only_old_list { Err(mihon()) } else { Ok(None) }
}

fn read_mihon_document(net: &Net, url: &Url, response: &Response) -> AppResult<(String, Manifest, Key)> {
    let document = match mihon_store::decode_document(&response.body, MAX_INDEX_BYTES) {
        Ok(document) => document,
        // A lista antiga (`[...]`) não tem a chave do repositório.
        Err(DecodeError::Invalid(_)) if response.body.first() == Some(&b'[') => return Err(mihon()),
        Err(error) => return Err(store_error(url.as_str(), error)),
    };
    match document {
        Document::Store(store) => store_manifest(net, url, store, response.etag.clone()),
        Document::Legacy(legacy) => match legacy.index_v2 {
            Some(index_v2) => {
                let store_url = url.join(&index_v2).map_err(|_| invalid(format!("O repo.json aponta para um endereço inválido: {index_v2}.")))?;
                log::info!("repositório do Mihon: {url} aponta para a loja {store_url}");
                let response = fetch(net, store_url.as_str(), MAX_INDEX_BYTES, None)?;
                if !response.is_success() {
                    return Err(status_error(store_url.as_str(), response.status));
                }
                match mihon_store::decode_document(&response.body, MAX_INDEX_BYTES).map_err(|e| store_error(store_url.as_str(), e))? {
                    Document::Store(store) => store_manifest(net, &store_url, store, response.etag.clone()),
                    Document::Legacy(_) => Err(invalid(format!("O index_v2 de {url} aponta para outro repo.json."))),
                }
            }
            None => legacy_manifest(net, url, legacy),
        },
    }
}

/// Pelo endereço, e não pela chave: se a chave mudar, continua sendo o mesmo repositório, e a pessoa revisa a nova.
fn mihon_id(store_url: &Url) -> String {
    format!("mihon-{}", &signing::sha256_hex(folder_of(store_url).as_str().trim_end_matches('/').as_bytes())[..16])
}

fn check_mihon_identity(net: &Net, name: &str, fingerprint: &str, index_url: &Url) -> AppResult<()> {
    if !is_sha256_hex(fingerprint) || !short_text(name, 120) || !check_public_url(net, index_url.as_str()) {
        return Err(mihon());
    }
    Ok(())
}

fn https_only(website: Option<String>) -> Option<String> {
    website.filter(|w| Url::parse(w).is_ok_and(|u| u.scheme() == "https"))
}

/// A loja do Mihon vista como o manifesto que o resto do fluxo já entende.
fn store_manifest(net: &Net, store_url: &Url, store: mihon_store::Store, etag: Option<String>) -> AppResult<(String, Manifest, Key)> {
    let index_url = match &store.extension_list_url {
        Some(list) => store_url.join(list).map_err(|_| invalid(format!("A loja aponta para uma lista com endereço inválido: {list}.")))?,
        None => store_url.clone(),
    };
    check_mihon_identity(net, &store.name, &store.signing_key, &index_url)?;
    let catalog = store.extensions.map(|extensions| Fetched { generated_at: now_ms(), etag, entries: mihon_entries(extensions) });
    let manifest = Manifest {
        id: mihon_id(store_url),
        name: store.name,
        description: None,
        website: https_only(store.website),
        index_url: index_url.to_string(),
        public_key: store.signing_key.clone(),
        catalog,
    };
    Ok((store_url.to_string(), manifest, Key::Mihon(store.signing_key)))
}

/// `repo.json` sem `index_v2`: o formato do Keiyoushi até agosto de 2026, com a loja em JSON no `index.json` da mesma pasta.
fn legacy_manifest(net: &Net, url: &Url, legacy: mihon_store::Legacy) -> AppResult<(String, Manifest, Key)> {
    let index_url = sibling(&folder_of(url), "index.json").ok_or_else(mihon)?;
    check_mihon_identity(net, &legacy.name, &legacy.fingerprint, &index_url)?;
    let manifest = Manifest {
        id: mihon_id(url),
        name: legacy.name,
        description: None,
        website: https_only(legacy.website),
        index_url: index_url.to_string(),
        public_key: legacy.fingerprint.clone(),
        catalog: None,
    };
    Ok((url.to_string(), manifest, Key::Mihon(legacy.fingerprint)))
}

fn fetch_manifest(net: &Net, address: &str) -> AppResult<(String, Manifest, Key)> {
    let url = parse_address(address)?;
    if names_a_mihon_file(&url) {
        return find_mihon(net, &url, None)?.ok_or_else(|| status_error(url.as_str(), 404));
    }
    let direct = url.path().to_ascii_lowercase().ends_with(".json");
    let target = if direct { url.clone() } else { sibling(&url, MANIFEST_FILE).ok_or_else(|| invalid("Esse endereço não é válido."))? };
    // Um JSON qualquer pode ser a loja do Mihon, com a lista inteira dentro: o limite do manifesto só vale depois de saber o que é.
    let response = fetch(net, target.as_str(), if direct { MAX_INDEX_BYTES } else { MAX_MANIFEST_BYTES }, None)?;
    if !response.is_success() {
        if direct && is_legacy_mihon_file(&url) {
            return find_mihon(net, &url, Some(response))?.ok_or_else(|| status_error(url.as_str(), 404));
        }
        if !direct {
            if let Some(found) = find_mihon(net, &url, None)? {
                return Ok(found);
            }
        }
        return Err(AppError::user("repo_missing", format!("Não há um {MANIFEST_FILE} nesse endereço (resposta {}).", response.status)));
    }
    if response.body.first() == Some(&0x1f) {
        // Conteúdo em gzip: só a loja do Mihon é publicada assim.
        return read_mihon_document(net, &target, &response);
    }
    let value: Value = serde_json::from_slice(&response.body).map_err(|_| invalid(format!("O {MANIFEST_FILE} não é um JSON válido.")))?;
    if is_mihon_document(&value) {
        return if direct { read_mihon_document(net, &target, &response) } else { find_mihon(net, &url, None)?.ok_or_else(mihon) };
    }
    if response.body.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(invalid(format!("O {MANIFEST_FILE} passa do limite de {}.", megabytes(MAX_MANIFEST_BYTES))));
    }
    match value.get("schemaVersion").and_then(Value::as_u64) {
        Some(SCHEMA_VERSION) => {}
        Some(_) => return Err(AppError::user("repo_incompatible", "Este repositório usa um formato que esta versão do Prancha não entende.")),
        None => return Err(invalid(format!("O {MANIFEST_FILE} não tem uma versão de formato válida."))),
    }
    let manifest: Manifest = serde_json::from_value(value).map_err(|e| invalid(format!("O {MANIFEST_FILE} está incompleto: {e}.")))?;
    if !is_valid_id(&manifest.id) || !short_text(&manifest.name, 120) || manifest.description.as_deref().is_some_and(|d| !d.is_empty() && !short_text(d, MAX_TEXT_CHARS)) {
        return Err(invalid(format!("O {MANIFEST_FILE} tem identificador, nome ou descrição inválidos.")));
    }
    if manifest.website.as_deref().is_some_and(|w| !Url::parse(w).is_ok_and(|u| u.scheme() == "https")) {
        return Err(invalid("O site do repositório precisa ser um endereço HTTPS."));
    }
    if !check_public_url(net, &manifest.index_url) {
        return Err(invalid("O endereço do índice não é permitido."));
    }
    let key = signing::parse_public_key(&manifest.public_key).ok_or_else(|| invalid("A chave pública do repositório não é válida."))?;
    Ok((target.to_string(), manifest, Key::Signed(key)))
}

#[derive(Debug, Clone)]
struct Fetched {
    generated_at: i64,
    etag: Option<String>,
    entries: Vec<ExtensionEntry>,
}

/// Uma extensão da loja do Mihon, ou nada. Este formato é de terceiros: um item estranho não derruba os outros.
fn mihon_entry(extension: mihon_store::Extension) -> Option<ExtensionEntry> {
    // `MIXED` também traz obras adultas, e o que não se conhece conta como adulto.
    let rating = if extension.warning == mihon_store::Warning::Safe { "general" } else { "adult" };
    let id = extension.package_name;
    let id_is_valid = (1..=128).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !id_is_valid || !short_text(&extension.name, 120) || semver::Version::parse(&extension.version_name).is_err() {
        return None;
    }
    // O Android carrega o APK direto (`mihon.rs`); no Windows quem baixa é o Suwayomi, pela loja dele, e o endereço é só informativo.
    let artifact_url = if cfg!(target_os = "android") { extension.apk_url } else { extension.jar_url.unwrap_or(extension.apk_url) };
    let sources: Vec<EntrySource> = extension
        .sources
        .into_iter()
        .filter(|s| is_valid_id(&s.id) && short_text(&s.name, 120) && short_text(&s.language, 20))
        .map(|s| EntrySource { id: s.id, name: s.name, language: s.language, content_rating: rating.into() })
        .collect();
    let mut languages: Vec<String> = sources.iter().map(|s| s.language.clone()).collect();
    languages.sort();
    languages.dedup();
    (!sources.is_empty()).then(|| ExtensionEntry {
        id,
        name: extension.name,
        version: extension.version_name,
        description: None,
        authors: Vec::new(),
        languages,
        runtime: suwayomi::RUNTIME.into(),
        api_version: API_VERSION.into(),
        min_app_version: env!("CARGO_PKG_VERSION").into(),
        max_app_version: None,
        artifact_url,
        size: 0,
        sha256: String::new(),
        signature_url: String::new(),
        icon: None,
        supported_kinds: Vec::new(),
        content_rating: rating.into(),
        sources,
        capabilities: Capabilities { network: true, storage: false, authentication: false, allowed_hosts: Vec::new() },
    })
}

fn mihon_entries(extensions: Vec<mihon_store::Extension>) -> Vec<ExtensionEntry> {
    let total = extensions.len();
    let mut seen = HashSet::new();
    let entries: Vec<ExtensionEntry> = extensions.into_iter().filter_map(mihon_entry).filter(|entry| seen.insert(entry.id.clone())).collect();
    if entries.len() < total {
        log::info!("loja do Mihon: {} de {total} extensões ficaram de fora por dados inválidos ou repetidos", total - entries.len());
    }
    entries
}

/// A lista de um repositório do Mihon: a própria loja, quando o índice é ela, ou a lista separada (`extensionListUrl`).
fn fetch_mihon_index(net: &Net, store_url: &str, index_url: &str, etag: Option<&str>) -> AppResult<Option<Fetched>> {
    let response = fetch(net, index_url, MAX_INDEX_BYTES, etag)?;
    if response.status == 304 {
        return Ok(None);
    }
    if !response.is_success() {
        return Err(status_error(index_url, response.status));
    }
    let extensions = if index_url == store_url {
        match mihon_store::decode_document(&response.body, MAX_INDEX_BYTES).map_err(|e| store_error(index_url, e))? {
            Document::Store(mihon_store::Store { extensions: Some(extensions), .. }) => extensions,
            _ => return Err(invalid(format!("O arquivo {index_url} não traz a lista de extensões."))),
        }
    } else {
        mihon_store::decode_list(&response.body, MAX_INDEX_BYTES).map_err(|e| store_error(index_url, e))?
    };
    Ok(Some(Fetched { generated_at: now_ms(), etag: response.etag, entries: mihon_entries(extensions) }))
}

/// Índice validado por inteiro: uma única entrada errada recusa o arquivo todo.
/// `None` quando o servidor responde que nada mudou.
fn fetch_index(net: &Net, key: &Key, repository_id: &str, url: &str, index_url: &str, etag: Option<&str>) -> AppResult<Option<Fetched>> {
    let key = match key {
        Key::Signed(key) => key,
        Key::Mihon(_) => return fetch_mihon_index(net, url, index_url, etag),
    };
    let response = fetch(net, index_url, MAX_INDEX_BYTES, etag)?;
    if response.status == 304 {
        return Ok(None);
    }
    if !response.is_success() {
        return Err(AppError::user("repo_missing", format!("O índice do repositório não foi encontrado (resposta {}).", response.status)));
    }
    let signature = fetch(net, &format!("{index_url}.sig"), MAX_SIGNATURE_BYTES, None)?;
    if !signature.is_success() {
        return Err(AppError::user("repo_signature", "O índice não tem assinatura."));
    }
    if !signing::verify_index(key, &response.body, &signature.body) {
        return Err(AppError::user("repo_signature", "A assinatura do índice não confere. O catálogo não foi alterado."));
    }
    let index: IndexFile = serde_json::from_slice(&response.body).map_err(|e| invalid(format!("O índice não é válido: {e}.")))?;
    if index.schema_version != SCHEMA_VERSION {
        return Err(AppError::user("repo_incompatible", "O índice usa um formato que esta versão do Prancha não entende."));
    }
    if index.repository_id != repository_id {
        return Err(invalid("O índice pertence a outro repositório."));
    }
    let generated_at = parse_utc(&index.generated_at).ok_or_else(|| invalid("A data do índice não é válida."))?;
    let mut seen = HashSet::new();
    for entry in &index.extensions {
        validate_entry(net, entry).map_err(|why| invalid(format!("O índice não é válido: {why}.")))?;
        if !seen.insert(entry.id.as_str()) {
            return Err(invalid(format!("O índice não é válido: {} aparece duas vezes.", entry.id)));
        }
    }
    Ok(Some(Fetched { generated_at, etag: response.etag, entries: index.extensions }))
}

// ---------------------------------------------------------------------------
// Consulta
// ---------------------------------------------------------------------------

/// O que a pessoa revisa antes de confiar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryPreview {
    pub url: String,
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub website: Option<String>,
    pub public_key: String,
    pub fingerprint: String,
    pub extension_count: usize,
    pub already_added: bool,
    /// Repositório do Mihon: as extensões rodam no Suwayomi (no Android, dentro do app), sem o isolamento do Prancha.
    pub external: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryInfo {
    pub id: String,
    pub url: String,
    pub name: String,
    pub description: Option<String>,
    pub website: Option<String>,
    pub public_key: String,
    pub fingerprint: String,
    pub pending_public_key: Option<String>,
    pub pending_fingerprint: Option<String>,
    pub enabled: bool,
    pub status: String,
    pub last_error: Option<String>,
    pub last_sync_at: Option<i64>,
    pub last_success_at: Option<i64>,
    pub extension_count: i64,
    pub added_at: i64,
}

const INFO_COLUMNS: &str = "id, url, name, description, website, public_key, key_fingerprint, pending_public_key, enabled, status, last_error, last_sync_at, last_success_at,
    (SELECT count(*) FROM repository_extensions e WHERE e.repository_id = source_repositories.id),
    added_at";

fn info_from_row(row: &Row) -> rusqlite::Result<RepositoryInfo> {
    let pending_public_key: Option<String> = row.get(7)?;
    let pending_fingerprint = pending_public_key.as_deref().and_then(Key::parse).map(|key| key.fingerprint());
    Ok(RepositoryInfo {
        id: row.get(0)?,
        url: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        website: row.get(4)?,
        public_key: row.get(5)?,
        fingerprint: row.get(6)?,
        pending_public_key,
        pending_fingerprint,
        enabled: row.get::<_, i64>(8)? != 0,
        status: row.get(9)?,
        last_error: row.get(10)?,
        last_sync_at: row.get(11)?,
        last_success_at: row.get(12)?,
        extension_count: row.get(13)?,
        added_at: row.get(14)?,
    })
}

pub fn list(conn: &Connection) -> AppResult<Vec<RepositoryInfo>> {
    let mut statement = conn.prepare(&format!("SELECT {INFO_COLUMNS} FROM source_repositories ORDER BY name COLLATE NATSORT"))?;
    let rows = statement.query_map([], info_from_row)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<RepositoryInfo> {
    conn.query_row(&format!("SELECT {INFO_COLUMNS} FROM source_repositories WHERE id = ?1"), [id], info_from_row)
        .optional()?
        .ok_or_else(|| AppError::user("repo_not_found", "Esse repositório não está mais na lista."))
}

// ---------------------------------------------------------------------------
// Confiança
// ---------------------------------------------------------------------------

/// Consulta o endereço sem gravar nada. Nada aqui é prova de confiança: é o que a pessoa vai avaliar.
pub fn preview(core: &Core, address: &str) -> AppResult<RepositoryPreview> {
    let (url, mut manifest, key) = fetch_manifest(&core.net, address)?;
    let fetched = read_catalog(&core.net, &key, &url, &mut manifest, None)?.ok_or_else(|| invalid("O índice não pôde ser lido."))?;
    let already_added = core.db().query_row("SELECT 1 FROM source_repositories WHERE id = ?1 OR url = ?2", [&manifest.id, &url], |_| Ok(())).optional()?.is_some();
    Ok(RepositoryPreview {
        url,
        id: manifest.id,
        name: manifest.name,
        description: manifest.description,
        website: manifest.website,
        public_key: manifest.public_key,
        fingerprint: key.fingerprint(),
        extension_count: fetched.entries.len(),
        already_added,
        external: matches!(key, Key::Mihon(_)),
    })
}

/// Fixa a chave que a pessoa revisou. Se o endereço passou a anunciar outra, nada é gravado.
pub fn add(core: &Core, address: &str, confirmed_fingerprint: &str) -> AppResult<RepositoryInfo> {
    let (url, mut manifest, key) = fetch_manifest(&core.net, address)?;
    let fingerprint = key.fingerprint();
    if fingerprint != confirmed_fingerprint {
        return Err(AppError::user("repo_fingerprint", "A chave deste repositório mudou desde a revisão. Revise de novo antes de confiar."));
    }
    let fetched = read_catalog(&core.net, &key, &url, &mut manifest, None)?.ok_or_else(|| invalid("O índice não pôde ser lido."))?;
    let mut conn = core.db();
    let exists = conn.query_row("SELECT 1 FROM source_repositories WHERE id = ?1 OR url = ?2", [&manifest.id, &url], |_| Ok(())).optional()?.is_some();
    if exists {
        return Err(AppError::user("repo_exists", "Esse repositório já está na lista."));
    }
    let now = now_ms();
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO source_repositories (id, url, name, description, website, index_url, public_key, key_fingerprint, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![manifest.id, url, manifest.name, manifest.description, manifest.website, manifest.index_url, manifest.public_key, fingerprint, now],
    )?;
    store_catalog(&tx, &manifest.id, &url, &manifest, &fetched, now)?;
    tx.commit()?;
    get(&conn, &manifest.id)
}

/// A pessoa confirmou a chave nova. Só vale para a impressão digital que ela viu.
pub fn accept_key(core: &Core, id: &str, confirmed_fingerprint: &str) -> AppResult<RepositoryInfo> {
    {
        let conn = core.db();
        let repository = get(&conn, id)?;
        if repository.pending_fingerprint.as_deref() != Some(confirmed_fingerprint) {
            return Err(AppError::user("repo_fingerprint", "A chave pendente mudou. Sincronize e revise de novo."));
        }
        conn.execute(
            "UPDATE source_repositories SET public_key = pending_public_key, key_fingerprint = ?2, pending_public_key = NULL, status = 'pending', last_error = NULL, index_etag = NULL WHERE id = ?1",
            params![id, confirmed_fingerprint],
        )?;
    }
    sync(core, id)
}

pub fn remove(conn: &Connection, id: &str) -> AppResult<()> {
    // As extensões instaladas guardam a própria procedência e continuam funcionando.
    conn.execute("DELETE FROM source_repositories WHERE id = ?1", [id])?;
    Ok(())
}

pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> AppResult<RepositoryInfo> {
    conn.execute("UPDATE source_repositories SET enabled = ?2 WHERE id = ?1", params![id, enabled])?;
    get(conn, id)
}

// ---------------------------------------------------------------------------
// Sincronização
// ---------------------------------------------------------------------------

/// O catálogo que veio com a loja do Mihon, ou o índice baixado agora.
fn read_catalog(net: &Net, key: &Key, url: &str, manifest: &mut Manifest, etag: Option<&str>) -> AppResult<Option<Fetched>> {
    match manifest.catalog.take() {
        Some(fetched) => Ok(Some(fetched)),
        None => fetch_index(net, key, &manifest.id, url, &manifest.index_url, etag),
    }
}

/// O endereço passa a ser o que o repositório divulga hoje, se nenhum outro da lista já usa esse endereço.
fn move_address(conn: &Connection, id: &str, url: &str) -> AppResult<()> {
    let moved = conn.execute("UPDATE source_repositories SET url = ?2 WHERE id = ?1 AND url <> ?2 AND NOT EXISTS (SELECT 1 FROM source_repositories WHERE url = ?2 AND id <> ?1)", params![id, url])?;
    if moved > 0 {
        log::info!("repositório {id}: endereço atualizado para {url}");
    }
    Ok(())
}

/// Troca o catálogo de uma vez: um índice recusado nunca chega aqui.
fn store_catalog(conn: &Connection, id: &str, url: &str, manifest: &Manifest, fetched: &Fetched, now: i64) -> AppResult<()> {
    conn.execute("DELETE FROM repository_extensions WHERE repository_id = ?1", [id])?;
    let mut insert = conn.prepare("INSERT INTO repository_extensions (repository_id, extension_id, name, version, entry) VALUES (?1, ?2, ?3, ?4, ?5)")?;
    for entry in &fetched.entries {
        let json = serde_json::to_string(entry).map_err(|e| invalid(e.to_string()))?;
        insert.execute(params![id, entry.id, entry.name, entry.version, json])?;
    }
    conn.execute(
        "UPDATE source_repositories SET name = ?2, description = ?3, website = ?4, index_url = ?5, status = 'ok', last_error = NULL, pending_public_key = NULL,
            last_sync_at = ?6, last_success_at = ?6, index_generated_at = ?7, index_etag = ?8, extension_count = ?9 WHERE id = ?1",
        params![id, manifest.name, manifest.description, manifest.website, manifest.index_url, now, fetched.generated_at, fetched.etag, fetched.entries.len() as i64],
    )?;
    move_address(conn, id, url)
}

fn sync_inner(core: &Core, id: &str) -> AppResult<()> {
    let (url, pinned, index_url, etag, last_generated) = core.db().query_row(
        "SELECT url, public_key, index_url, index_etag, index_generated_at FROM source_repositories WHERE id = ?1",
        [id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<i64>>(4)?)),
    )?;
    let (current_url, mut manifest, announced) = fetch_manifest(&core.net, &url)?;
    let pinned_key = Key::parse(&pinned).ok_or_else(|| invalid("A chave registrada não é válida."))?;
    // No Mihon o identificador é do Prancha, tirado do endereço: quem identifica o repositório é a chave fixada.
    if !matches!(pinned_key, Key::Mihon(_)) && manifest.id != id {
        return Err(invalid("O manifesto agora declara outro repositório."));
    }
    if announced != pinned_key {
        let message = "A chave deste repositório mudou. A sincronização foi interrompida até você revisar a chave nova.";
        core.db().execute(
            "UPDATE source_repositories SET status = 'key_changed', pending_public_key = ?2, last_error = ?3, last_sync_at = ?4 WHERE id = ?1",
            params![id, manifest.public_key, message, now_ms()],
        )?;
        return Err(AppError::user("repo_key_changed", message));
    }
    // Um ETag só vale para o índice de onde veio.
    let etag = etag.filter(|_| index_url == manifest.index_url);
    let now = now_ms();
    let Some(fetched) = read_catalog(&core.net, &pinned_key, &current_url, &mut manifest, etag.as_deref())? else {
        let conn = core.db();
        conn.execute("UPDATE source_repositories SET status = 'ok', last_error = NULL, pending_public_key = NULL, last_sync_at = ?2, last_success_at = ?2 WHERE id = ?1", params![id, now])?;
        return move_address(&conn, id, &current_url);
    };
    if last_generated.is_some_and(|last| fetched.generated_at < last) {
        return Err(AppError::user("repo_stale", "O índice recebido é mais antigo que o último aceito e foi recusado."));
    }
    let mut conn = core.db();
    let tx = conn.transaction()?;
    store_catalog(&tx, id, &current_url, &manifest, &fetched, now)?;
    tx.commit()?;
    Ok(())
}

/// Sincroniza um repositório. Qualquer falha fica registrada e o último catálogo válido é mantido.
pub fn sync(core: &Core, id: &str) -> AppResult<RepositoryInfo> {
    get(&core.db(), id)?;
    let outcome = sync_inner(core, id);
    let conn = core.db();
    if let Err(error) = &outcome {
        if error.code() != "repo_key_changed" {
            conn.execute("UPDATE source_repositories SET status = 'error', last_error = ?2, last_sync_at = ?3 WHERE id = ?1", params![id, error.to_string(), now_ms()])?;
        }
    }
    let info = get(&conn, id)?;
    outcome.map(|()| info)
}

/// Sincroniza os habilitados. Cada um registra o próprio resultado: um erro não atrapalha os outros.
pub fn sync_all(core: &Core) -> AppResult<Vec<RepositoryInfo>> {
    let ids: Vec<String> = list(&core.db())?.into_iter().filter(|r| r.enabled).map(|r| r.id).collect();
    for group in ids.chunks(SYNC_CONCURRENCY) {
        std::thread::scope(|scope| {
            for id in group {
                scope.spawn(move || {
                    if let Err(error) = sync(core, id) {
                        log::warn!("repositório {id}: {error}");
                    }
                });
            }
        });
    }
    list(&core.db())
}

// ---------------------------------------------------------------------------
// Catálogo
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogQuery {
    pub text: Option<String>,
    pub language: Option<String>,
    /// `name` (padrão) ou `repository`.
    pub sort: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    #[serde(flatten)]
    pub entry: ExtensionEntry,
    pub repository_id: String,
    pub repository_name: String,
    pub installed_version: Option<String>,
    /// A instalada veio deste repositório.
    pub installed_here: bool,
    pub update_available: bool,
    pub incompatible: Option<String>,
}

pub fn catalog(conn: &Connection, query: &CatalogQuery, app_version: &str) -> AppResult<Vec<CatalogItem>> {
    let order = if query.sort.as_deref() == Some("repository") { "s.name COLLATE NATSORT, r.name COLLATE NATSORT" } else { "r.name COLLATE NATSORT, s.name COLLATE NATSORT" };
    let text = query.text.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(|t| format!("%{}%", t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let mut statement = conn.prepare(&format!(
        "SELECT r.entry, s.id, s.name, i.version, i.repository_id
         FROM repository_extensions r
         JOIN source_repositories s ON s.id = r.repository_id AND s.enabled = 1
         LEFT JOIN installed_extensions i ON i.id = r.extension_id
         WHERE (?1 IS NULL OR r.name LIKE ?1 ESCAPE '\\' OR r.extension_id LIKE ?1 ESCAPE '\\')
           AND (?2 IS NULL OR EXISTS (SELECT 1 FROM json_each(r.entry, '$.languages') WHERE value = ?2))
         ORDER BY {order} LIMIT ?3 OFFSET ?4",
    ))?;
    let rows = statement.query_map(params![text, query.language, query.limit.unwrap_or(200).clamp(1, 5000), query.offset.unwrap_or(0).max(0)], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, Option<String>>(3)?, row.get::<_, Option<String>>(4)?))
    })?;
    let mut items = Vec::new();
    for row in rows {
        let (json, repository_id, repository_name, installed_version, installed_from) = row?;
        let entry: ExtensionEntry = serde_json::from_str(&json).map_err(|e| invalid(e.to_string()))?;
        let installed_here = installed_from.as_deref() == Some(repository_id.as_str());
        let incompatible = incompatibility(&entry, app_version);
        let newer = |installed: &str| matches!((semver::Version::parse(&entry.version), semver::Version::parse(installed)), (Ok(a), Ok(b)) if a > b);
        let update_available = installed_here && incompatible.is_none() && installed_version.as_deref().is_some_and(newer);
        items.push(CatalogItem { entry, repository_id, repository_name, installed_version, installed_here, update_available, incompatible });
    }
    Ok(items)
}

/// Idiomas do catálogo, para o filtro.
pub fn catalog_languages(conn: &Connection) -> AppResult<Vec<String>> {
    let mut statement = conn.prepare(
        "SELECT DISTINCT j.value FROM repository_extensions r JOIN source_repositories s ON s.id = r.repository_id AND s.enabled = 1, json_each(r.entry, '$.languages') j
         ORDER BY 1",
    )?;
    let rows = statement.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_read_as_utc_milliseconds() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc("2026-11-01T12:00:00Z"), Some(1_793_534_400_000));
        assert_eq!(parse_utc("2024-02-29T00:00:01.5Z"), Some(1_709_164_801_500));
        for bad in ["2026-11-01", "2026-13-01T00:00:00Z", "2026-11-01T25:00:00Z", "2026-11-01T12:00:00+03:00", "ontem", "2026-11-01T12:00:00.12éZ", "2026-11-01T12:00:00.-1Z", "99999999999999-01-01T00:00:00Z"] {
            assert_eq!(parse_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn identifiers_are_restricted() {
        for good in ["com.exemplo.fonte", "a", "demo-1_2"] {
            assert!(is_valid_id(good), "{good}");
        }
        for bad in ["", "Com.Exemplo", ".oculto", "a/b", "a b", "..", "é"] {
            assert!(!is_valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn host_patterns_have_no_scheme_port_or_address() {
        let net = Net::new(false);
        for good in ["exemplo.com", "*.cdn.exemplo.com", "a-b.exemplo.com.br"] {
            assert!(is_valid_host_pattern(good, &net), "{good}");
        }
        for bad in ["", "*", "*.com.", "localhost", "https://exemplo.com", "exemplo.com:8080", "exemplo.com/x", "127.0.0.1", "10.0.0.1", "*.exemplo.*", "EXEMPLO.com"] {
            assert!(!is_valid_host_pattern(bad, &net), "{bad}");
        }
        assert!(is_valid_host_pattern("127.0.0.1", &Net::new(true)));
    }

    #[test]
    fn the_real_mihon_files_are_recognized() {
        let repo: Value = serde_json::from_str(r#"{"index_v2":"https://github.com/keiyoushi/extensions/raw/repo/index.pb","meta":{"name":"Keiyoushi","website":"https://keiyoushi.github.io","signingKeyFingerprint":"abc"}}"#).unwrap();
        assert!(is_mihon_document(&repo));
        let index: Value = serde_json::from_str(r#"[{"name":"Tachiyomi: X","pkg":"eu.kanade.tachiyomi.extension.all.x","apk":"x.apk","lang":"all","code":1,"version":"1.4.1","nsfw":0,"sources":[]}]"#).unwrap();
        assert!(is_mihon_document(&index));
        let native: Value = serde_json::from_str(r#"{"schemaVersion":1,"id":"a","name":"b"}"#).unwrap();
        assert!(!is_mihon_document(&native));
        assert!(names_a_mihon_file(&Url::parse("https://raw.githubusercontent.com/keiyoushi/extensions/repo/index.min.json").unwrap()));
        assert!(names_a_mihon_file(&Url::parse("https://exemplo.com/apk/x.APK").unwrap()));
        assert!(names_a_mihon_file(&Url::parse("https://github.com/keiyoushi/extensions/raw/repo/index.pb").unwrap()));
    }

    #[test]
    fn a_pinned_key_is_read_by_its_form() {
        let fingerprint = "9add655a78e96c4ec7a53ef89dccb557cb5d767489fac5e785d671a5a75d4da2";
        assert!(matches!(Key::parse(fingerprint), Some(Key::Mihon(_))));
        assert_eq!(Key::parse(fingerprint).unwrap().fingerprint(), fingerprint);
        assert!(matches!(Key::parse("11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo="), Some(Key::Signed(_))));
        for bad in ["", "abc", &fingerprint.to_uppercase(), &fingerprint[..63]] {
            assert!(Key::parse(bad).is_none(), "{bad}");
        }
    }

    fn entry_of(value: Value) -> Option<ExtensionEntry> {
        mihon_store::extension_from_json(&value).and_then(mihon_entry)
    }

    // Cópia de uma entrada real do índice do Keiyoushi.
    fn keiyoushi_entry() -> Value {
        serde_json::from_str(
            r#"{"name":"Webtoons.com","packageName":"eu.kanade.tachiyomi.extension.all.webtoons","resources":{"apkUrl":"https://github.com/keiyoushi/extensions/raw/repo/apk/x.apk","iconUrl":"https://cdn.jsdelivr.net/x.png","jarUrl":"https://github.com/keiyoushi/extensions/releases/download/fc7a827-0/tachiyomi-all.webtoons-v1.6.3.jar"},"extensionLib":"1.6","versionCode":"106003","versionName":"1.6.3","contentWarning":"CONTENT_WARNING_SAFE","sources":[{"id":"2522335540328470744","name":"Webtoons.com","language":"en","homeUrl":"https://www.webtoons.com"},{"id":"123","name":"Webtoons.com","language":"pt-BR","homeUrl":"https://www.webtoons.com"}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn a_real_keiyoushi_entry_becomes_a_catalog_entry() {
        let entry = entry_of(keiyoushi_entry()).unwrap();
        assert_eq!(entry.id, "eu.kanade.tachiyomi.extension.all.webtoons");
        assert_eq!(entry.version, "1.6.3");
        assert_eq!(entry.runtime, suwayomi::RUNTIME);
        assert_eq!(entry.languages, ["en", "pt-BR"]);
        assert_eq!(entry.sources.len(), 2);
        assert!(incompatibility(&entry, env!("CARGO_PKG_VERSION")).is_none());
    }

    #[test]
    fn only_entries_marked_safe_count_as_safe() {
        assert_eq!(entry_of(keiyoushi_entry()).unwrap().content_rating, "general");
        for warning in ["CONTENT_WARNING_MIXED", "CONTENT_WARNING_NSFW", "CONTENT_WARNING_NOVO", ""] {
            let mut entry = keiyoushi_entry();
            entry["contentWarning"] = warning.into();
            let entry = entry_of(entry).unwrap();
            assert_eq!(entry.content_rating, "adult", "{warning}");
            assert!(entry.sources.iter().all(|source| source.content_rating == "adult"), "{warning}");
        }
        let mut entry = keiyoushi_entry();
        entry.as_object_mut().unwrap().remove("contentWarning");
        assert!(entry_of(entry).is_none_or(|entry| entry.content_rating == "adult"));
    }

    #[test]
    fn a_strange_mihon_entry_is_skipped_without_harm() {
        let changed = |field: &str, value: Value| {
            let mut entry = keiyoushi_entry();
            entry[field] = value;
            entry_of(entry)
        };
        assert!(changed("packageName", "a/../b".into()).is_none());
        assert!(changed("versionName", "1.6".into()).is_none());
        assert!(changed("name", "".into()).is_none());
        assert!(changed("sources", serde_json::json!([])).is_none());
        assert!(changed("sources", serde_json::json!([{"id":"A B","name":"x","language":"en"}])).is_none());
        assert!(changed("resources", serde_json::json!({})).is_none());
        // O nome real de um pacote do índice, com maiúscula, continua valendo.
        assert!(changed("packageName", "eu.kanade.tachiyomi.extension.all.vinnieVeritas".into()).is_some());
    }

    #[test]
    fn a_signed_index_cannot_ask_to_run_outside_the_sandbox() {
        let entry = ExtensionEntry {
            id: "e".into(),
            name: "E".into(),
            version: "1.0.0".into(),
            description: None,
            authors: vec![],
            languages: vec!["pt-BR".into()],
            runtime: suwayomi::RUNTIME.into(),
            api_version: API_VERSION.into(),
            min_app_version: "0.1.0".into(),
            max_app_version: None,
            artifact_url: "https://exemplo.com/a.wasm".into(),
            size: 1,
            sha256: "a".repeat(64),
            signature_url: "https://exemplo.com/a.sig".into(),
            icon: None,
            supported_kinds: vec![],
            content_rating: "general".into(),
            sources: vec![EntrySource { id: "f".into(), name: "F".into(), language: "pt-BR".into(), content_rating: "general".into() }],
            capabilities: Capabilities { network: false, storage: false, authentication: false, allowed_hosts: vec![] },
        };
        assert!(validate_entry(&Net::new(false), &entry).unwrap_err().contains("runtime"));
    }

    #[test]
    fn compatibility_covers_runtime_api_and_app_versions() {
        let entry = |runtime: &str, api: &str, min: &str, max: Option<&str>| ExtensionEntry {
            id: "e".into(),
            name: "E".into(),
            version: "1.0.0".into(),
            description: None,
            authors: vec![],
            languages: vec!["pt-BR".into()],
            runtime: runtime.into(),
            api_version: api.into(),
            min_app_version: min.into(),
            max_app_version: max.map(str::to_string),
            artifact_url: String::new(),
            size: 1,
            sha256: String::new(),
            signature_url: String::new(),
            icon: None,
            supported_kinds: vec![],
            content_rating: "general".into(),
            sources: vec![],
            capabilities: Capabilities { network: false, storage: false, authentication: false, allowed_hosts: vec![] },
        };
        assert!(incompatibility(&entry(RUNTIME, "1", "0.2.0", None), "0.2.0").is_none());
        assert!(incompatibility(&entry(RUNTIME, "1", "0.1.0", Some("0.2.0")), "0.2.0").is_none());
        assert!(incompatibility(&entry("apk", "1", "0.2.0", None), "0.2.0").is_some());
        assert!(incompatibility(&entry(RUNTIME, "2", "0.2.0", None), "0.2.0").is_some());
        assert!(incompatibility(&entry(RUNTIME, "1", "0.3.0", None), "0.2.0").is_some());
        assert!(incompatibility(&entry(RUNTIME, "1", "0.1.0", Some("0.1.9")), "0.2.0").is_some());
    }
}
