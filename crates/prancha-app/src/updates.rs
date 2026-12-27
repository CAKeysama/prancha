//! Atualizações do aplicativo. As GitHub Releases são a fonte oficial: o plugin do Tauri lê o `latest.json`
//! da release estável mais recente (ou, com o Early Access ligado, da prévia mais nova) e confere a assinatura do pacote. Aqui ficam a decisão do que oferecer,
//! as conferências extras e o estado que precisa sobreviver a um fechamento no meio da atualização.

use std::fs::{self, OpenOptions};
#[cfg(desktop)]
use std::io::ErrorKind;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::Connection;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
#[cfg(desktop)]
use tauri_plugin_updater::{Error as UpdaterError, Update};

use crate::db::now_ms;
use crate::diagnostics;
#[cfg(desktop)]
use crate::error::AppError;
use crate::error::AppResult;
use crate::library;
use crate::notifications::{self, Event, Kind, NewNotification};
use crate::telemetry;

const STATE_KEY: &str = "updates.state";
const RELEASES_KEY: &str = "updates.releases";
/// A opção "Early Access" das Configurações. Vale só para este aparelho.
const EARLY_ACCESS_KEY: &str = "updates.earlyAccess";
/// `set_setting` recusa valores acima de 64 KB.
const MAX_CACHE_BYTES: usize = 60 * 1024;
const MAX_NOTES_BYTES: usize = 16 * 1024;
const HISTORY_TTL_MS: i64 = 60 * 60 * 1000;
const MAX_LOG_BYTES: u64 = 256 * 1024;

pub const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
/// O prazo do plugin vale para o download inteiro, então precisa caber uma conexão lenta.
pub const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Builds de depuração não usam a internet: testes e desenvolvimento ficam isolados. No Android, sem o plugin,
/// o APK é procurado, baixado e conferido aqui (ver [`apk_from_manifest`]).
pub const ENABLED: bool = !cfg!(debug_assertions) && (cfg!(desktop) || cfg!(target_os = "android"));

/// Uma versão publicada, com as notas como estão na release.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReleaseInfo {
    pub version: String,
    pub name: String,
    pub date: Option<String>,
    pub notes: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateState {
    /// Última versão confirmada em execução.
    pub installed_version: Option<String>,
    pub updated_at: Option<i64>,
    pub last_check_at: Option<i64>,
    pub last_seen_version: Option<String>,
    pub available: Option<ReleaseInfo>,
    pub declined_version: Option<String>,
    pub downloaded_version: Option<String>,
    /// O instalador foi aberto, mas a nova versão ainda não rodou.
    pub pending_version: Option<String>,
    pub failed_version: Option<String>,
    pub welcome_version: Option<String>,
    pub notes_shown_version: Option<String>,
    pub history_fetched_at: Option<i64>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    pub version: String,
    pub release: Option<ReleaseInfo>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub current_version: String,
    pub available: Option<ReleaseInfo>,
    pub declined_version: Option<String>,
    pub failed_version: Option<String>,
    pub welcome: Option<Welcome>,
    pub updated_at: Option<i64>,
    pub last_check_at: Option<i64>,
    pub needs_admin: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub releases: Vec<ReleaseInfo>,
    /// A consulta falhou: a lista é a última guardada neste computador.
    pub stale: bool,
}

#[derive(Clone, Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum Progress {
    Downloading { downloaded: u64, total: Option<u64> },
    Verifying,
    Installing,
}

/// O que só vale enquanto o aplicativo está aberto.
#[derive(Default)]
pub struct Session {
    #[cfg(desktop)]
    pub update: Mutex<Option<Update>>,
    #[cfg(target_os = "android")]
    pub apk: Mutex<Option<ApkUpdate>>,
    pub abort_download: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

// ---------------------------------------------------------------------------
// Versões
// ---------------------------------------------------------------------------

/// Uma prévia do branch `early-access`: X.Y.Z-ea.N. Outros sufixos nunca são oferecidos.
fn is_preview(version: &Version) -> bool {
    version.pre.strip_prefix("ea.").is_some_and(|n| n.parse::<u64>().is_ok())
}

/// Quem pode receber a versão: a estável, todo mundo; a prévia, só quem está no Early Access.
fn is_offered(version: &Version, early_access: bool) -> bool {
    version.pre.is_empty() || (early_access && is_preview(version))
}

/// Só versão oferecida neste canal e maior que a instalada vira atualização. A oficial é maior que as prévias dela
/// (0.20.0 > 0.20.0-ea.2), então quem está numa prévia sempre chega à oficial, mesmo depois de sair do Early Access.
pub fn is_newer(current: &Version, remote: &Version, early_access: bool) -> bool {
    is_offered(remote, early_access) && remote > current
}

pub fn early_access(conn: &Connection) -> AppResult<bool> {
    Ok(library::get_setting(conn, EARLY_ACCESS_KEY)?.and_then(|v| v.as_bool()).unwrap_or(false))
}

fn parse(version: &Option<String>) -> Option<Version> {
    Version::parse(version.as_deref()?).ok()
}

// ---------------------------------------------------------------------------
// Estado
// ---------------------------------------------------------------------------

fn load_state(conn: &Connection) -> AppResult<UpdateState> {
    let value = library::get_setting(conn, STATE_KEY)?;
    Ok(value.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

fn save_state(conn: &Connection, state: &UpdateState) -> AppResult<()> {
    library::set_setting(conn, STATE_KEY, &json!(state))
}

fn change_state(conn: &Connection, change: impl FnOnce(&mut UpdateState)) -> AppResult<()> {
    let mut state = load_state(conn)?;
    change(&mut state);
    save_state(conn, &state)
}

fn had_previous_use(conn: &Connection) -> AppResult<bool> {
    let used = conn.query_row("SELECT EXISTS(SELECT 1 FROM settings) OR EXISTS(SELECT 1 FROM comics)", [], |r| r.get(0))?;
    Ok(used)
}

/// Antes de conferir a marca da sessão anterior: se a versão mudou, quem encerrou o app foi o instalador (no Windows e
/// no Android, sem fechamento normal), e isso não é uma queda. Precisa vir antes de [`reconcile`], que troca o registro.
pub fn forgive_exit(conn: &Connection, current: &Version) -> AppResult<()> {
    if parse(&load_state(conn)?.installed_version).as_ref() != Some(current) {
        diagnostics::on_exit(conn)?;
        telemetry::forget_running(conn)?;
    }
    Ok(())
}

/// Roda a cada início: compara a versão em execução com o que estava registrado. É o único
/// lugar que dá uma atualização por concluída, e a prova é a versão nova estar rodando.
pub fn reconcile(conn: &Connection, current: &Version) -> AppResult<()> {
    let mut state = load_state(conn)?;
    let updated = match parse(&state.installed_version) {
        Some(previous) => previous < *current,
        // Sem registro: primeira execução, ou uma instalação anterior ao atualizador.
        None => had_previous_use(conn)?,
    };
    if updated {
        state.welcome_version = Some(current.to_string());
        state.updated_at = Some(now_ms());
    }
    state.installed_version = Some(current.to_string());
    if let Some(pending) = state.pending_version.take() {
        if parse(&Some(pending.clone())).is_some_and(|p| p > *current) {
            state.failed_version = Some(pending);
        }
    }
    let settled = |version: &Option<String>| parse(version).is_none_or(|v| v <= *current);
    if settled(&state.declined_version) {
        state.declined_version = None;
    }
    if settled(&state.downloaded_version) {
        state.downloaded_version = None;
    }
    if settled(&state.failed_version) {
        state.failed_version = None;
    }
    if state.available.as_ref().is_some_and(|a| settled(&Some(a.version.clone()))) {
        state.available = None;
    }
    if parse(&state.welcome_version).is_some_and(|v| v != *current) {
        state.welcome_version = None;
    }
    save_state(conn, &state)?;
    // A central guarda o resultado. A chave é a versão: reabrir o app não repete o aviso.
    let now = now_ms();
    if updated {
        notifications::record(conn, &update_notice(Kind::UpdateInstalled, &current.to_string()), now)?;
    }
    if let Some(failed) = &state.failed_version {
        notifications::record(conn, &update_notice(Kind::UpdateFailed, failed), now)?;
    }
    Ok(())
}

/// Aviso de uma versão, com a chave de deduplicação pelo tipo e pelo número.
pub fn update_notice(kind: Kind, version: &str) -> NewNotification {
    NewNotification::new(kind).extra(json!({ "version": version })).event(Event::new(format!("{}:{version}", kind.as_str())))
}

pub fn snapshot(conn: &Connection, current: &Version, needs_admin: bool) -> AppResult<Snapshot> {
    let state = load_state(conn)?;
    let releases = load_releases(conn)?;
    let welcome = state.welcome_version.map(|version| Welcome {
        release: releases.iter().find(|r| r.version == version).cloned(),
        version,
    });
    // Quem acabou de sair do Early Access não vê mais a prévia encontrada antes.
    let early = early_access(conn)?;
    let available = state.available.filter(|a| Version::parse(&a.version).is_ok_and(|v| is_offered(&v, early)));
    Ok(Snapshot {
        current_version: current.to_string(),
        available,
        declined_version: state.declined_version,
        failed_version: state.failed_version,
        welcome,
        updated_at: state.updated_at,
        last_check_at: state.last_check_at,
        needs_admin,
    })
}

/// `found` vazio confirma que não há nada a instalar, e o indicador some.
pub fn record_check(conn: &Connection, current: &Version, found: Option<ReleaseInfo>) -> AppResult<()> {
    change_state(conn, |state| {
        state.last_check_at = Some(now_ms());
        state.last_seen_version = Some(found.as_ref().map_or_else(|| current.to_string(), |r| r.version.clone()));
        state.available = found;
    })
}

pub fn decline(conn: &Connection, version: &str) -> AppResult<()> {
    change_state(conn, |state| {
        state.declined_version = Some(version.to_string());
        state.failed_version = None;
    })
}

pub fn notes_shown(conn: &Connection, version: &str) -> AppResult<()> {
    change_state(conn, |state| {
        state.notes_shown_version = Some(version.to_string());
        state.welcome_version = None;
    })
}

/// Registrado antes de abrir o instalador: se a nova versão não rodar depois disso, a próxima abertura sabe que falhou.
pub fn mark_ready_to_install(conn: &Connection, version: &str) -> AppResult<()> {
    change_state(conn, |state| {
        state.downloaded_version = Some(version.to_string());
        state.pending_version = Some(version.to_string());
        state.failed_version = None;
    })
}

pub fn install_not_started(conn: &Connection) -> AppResult<()> {
    change_state(conn, |state| {
        state.downloaded_version = None;
        state.pending_version = None;
    })
}

// ---------------------------------------------------------------------------
// Notas guardadas localmente
// ---------------------------------------------------------------------------

pub fn load_releases(conn: &Connection) -> AppResult<Vec<ReleaseInfo>> {
    let value = library::get_setting(conn, RELEASES_KEY)?;
    Ok(value.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

/// Guarda as versões mais novas que couberem: `releases` vem em ordem da mais nova para a mais antiga.
fn save_releases(conn: &Connection, releases: &[ReleaseInfo]) -> AppResult<()> {
    let mut kept = releases.len();
    let mut value = json!(releases);
    while value.to_string().len() > MAX_CACHE_BYTES && kept > 0 {
        kept -= 1;
        value = json!(releases[..kept]);
    }
    library::set_setting(conn, RELEASES_KEY, &value)
}

/// Guarda as notas de uma versão antes do download: a janela de novidades precisa delas mesmo sem internet.
pub fn remember_release(conn: &Connection, release: &ReleaseInfo) -> AppResult<()> {
    let mut releases = load_releases(conn)?;
    releases.retain(|r| r.version != release.version);
    releases.insert(0, release.clone());
    save_releases(conn, &releases)
}

pub fn history_is_fresh(conn: &Connection) -> AppResult<bool> {
    Ok(load_state(conn)?.history_fetched_at.is_some_and(|at| now_ms() - at < HISTORY_TTL_MS))
}

pub fn store_history(conn: &Connection, releases: &[ReleaseInfo]) -> AppResult<()> {
    save_releases(conn, releases)?;
    change_state(conn, |state| state.history_fetched_at = Some(now_ms()))
}

// ---------------------------------------------------------------------------
// Origem dos pacotes
// ---------------------------------------------------------------------------

/// `https://github.com/<dono>/<repo>/releases/latest/download/latest.json` vira `https://github.com/<dono>/<repo>/releases`.
fn releases_base(endpoint: &str) -> Option<&str> {
    endpoint.split_once("/latest/download/").map(|(base, _)| base)
}

/// O nome do arquivo, quando ele está na pasta da versão anunciada, nas releases configuradas no próprio aplicativo.
fn official_file<'a>(endpoint: &str, version: &str, url: &'a str) -> Option<&'a str> {
    let base = releases_base(endpoint)?;
    url.strip_prefix(&format!("{base}/download/v{version}/")).filter(|file| !file.contains('/'))
}

/// O pacote precisa estar na pasta da versão anunciada, nas releases configuradas no próprio aplicativo.
pub fn is_official_package(endpoint: &str, version: &str, url: &str) -> bool {
    official_file(endpoint, version, url).is_some_and(|file| file.ends_with(".exe") || file.ends_with(".msi"))
}

/// O mesmo para o APK do Android, que só o app Android aceita.
#[cfg(any(test, target_os = "android"))]
pub fn is_official_apk(endpoint: &str, version: &str, url: &str) -> bool {
    official_file(endpoint, version, url).is_some_and(|file| file.ends_with(".apk"))
}

pub fn release_page(endpoint: &str, version: &str) -> Option<String> {
    Some(format!("{}/tag/v{version}", releases_base(endpoint)?))
}

pub fn releases_api(endpoint: &str) -> Option<String> {
    let base = releases_base(endpoint)?;
    let repo = base.strip_prefix("https://github.com/").and_then(|b| b.strip_suffix("/releases"));
    Some(match repo {
        Some(repo) => format!("https://api.github.com/repos/{repo}/releases?per_page=100"),
        // Só o servidor local do teste de atualização cai aqui: ver apps/desktop/tests/update/.
        None => format!("{base}/api"),
    })
}

fn clip_notes(mut notes: String) -> String {
    if notes.len() > MAX_NOTES_BYTES {
        let mut end = MAX_NOTES_BYTES;
        while !notes.is_char_boundary(end) {
            end -= 1;
        }
        notes.truncate(end);
    }
    notes
}

#[cfg(desktop)]
pub fn release_from_update(update: &Update, endpoint: &str) -> ReleaseInfo {
    ReleaseInfo {
        version: update.version.clone(),
        name: format!("Prancha v{}", update.version),
        date: update.raw_json["pub_date"].as_str().map(str::to_string),
        notes: clip_notes(update.body.clone().unwrap_or_default()),
        url: release_page(endpoint, &update.version).unwrap_or_default(),
    }
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
}

impl GithubRelease {
    /// A versão publicada: uma estável, ou uma prévia marcada como pré-lançamento. O resto não conta.
    fn published_version(&self) -> Option<Version> {
        let version = Version::parse(self.tag_name.trim_start_matches('v')).ok()?;
        (!self.draft && if self.prerelease { is_preview(&version) } else { version.pre.is_empty() }).then_some(version)
    }
}

/// O `latest.json` da maior versão publicada, contando as prévias. O endereço fixo `releases/latest` do GitHub nunca
/// aponta para um pré-lançamento, então quem está no Early Access procura pela lista de releases.
pub fn early_access_endpoint(endpoint: &str, raw: &str) -> Result<Option<String>, serde_json::Error> {
    let list: Vec<GithubRelease> = serde_json::from_str(raw)?;
    let with_manifest = list.iter().filter(|r| r.assets.iter().any(|a| a.name == "latest.json"));
    let newest = with_manifest.filter_map(GithubRelease::published_version).max();
    Ok(newest.and_then(|v| Some(format!("{}/download/v{v}/latest.json", releases_base(endpoint)?))))
}

/// Lê a resposta da API do GitHub, da versão mais nova para a mais antiga: as estáveis, a instalada e, no Early Access,
/// as prévias que ainda não viraram versão oficial.
pub fn parse_releases(raw: &str, current: &Version, early_access: bool) -> Result<Vec<ReleaseInfo>, serde_json::Error> {
    let list: Vec<GithubRelease> = serde_json::from_str(raw)?;
    let newest_stable = list.iter().filter_map(GithubRelease::published_version).filter(|v| v.pre.is_empty()).max();
    let listed = |v: &Version| v.pre.is_empty() || v == current || (early_access && Some(v) > newest_stable.as_ref());
    let mut releases: Vec<(Version, ReleaseInfo)> = list
        .into_iter()
        .filter_map(|r| {
            let version = r.published_version().filter(listed)?;
            let info = ReleaseInfo {
                version: version.to_string(),
                name: r.name.unwrap_or_else(|| format!("Prancha v{version}")),
                date: r.published_at,
                notes: clip_notes(r.body.unwrap_or_default()),
                url: r.html_url,
            };
            Some((version, info))
        })
        .collect();
    releases.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(releases.into_iter().map(|(_, info)| info).collect())
}

/// A lista de releases, como a API do GitHub responde.
pub async fn fetch_releases(url: &str) -> Result<String, String> {
    // O plugin instala este mesmo provedor TLS ao consultar; quem chegar primeiro vale.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder().user_agent("Prancha").timeout(CHECK_TIMEOUT).build().map_err(|e| e.to_string())?;
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    response.text().await.map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Integridade
// ---------------------------------------------------------------------------

/// O SHA-256 do pacote anunciado no `latest.json`. A assinatura continua sendo a garantia principal.
pub fn expected_sha256(manifest: &Value, url: &str) -> Option<String> {
    let platforms = manifest["platforms"].as_object()?;
    let platform = platforms.values().find(|p| p["url"] == url)?;
    platform["sha256"].as_str().map(str::to_string)
}

pub fn sha256_matches(bytes: &[u8], expected: &str) -> bool {
    let actual: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    actual.eq_ignore_ascii_case(expected)
}

// ---------------------------------------------------------------------------
// Android
// ---------------------------------------------------------------------------

/// Uma versão nova com APK para este celular, como o `latest.json` anuncia em `android-<arquitetura>`.
#[cfg(any(test, target_os = "android"))]
#[derive(Clone, Debug, PartialEq)]
pub struct ApkUpdate {
    pub release: ReleaseInfo,
    pub url: String,
    pub signature: String,
    pub sha256: String,
}

/// As mesmas regras do desktop: versão do canal e maior, pacote nas releases oficiais, assinatura e SHA-256 anunciados.
#[cfg(any(test, target_os = "android"))]
pub fn apk_from_manifest(manifest: &Value, current: &Version, endpoint: &str, arch: &str, early_access: bool) -> Option<ApkUpdate> {
    let version = Version::parse(manifest["version"].as_str()?.trim_start_matches('v')).ok()?;
    if !is_newer(current, &version, early_access) {
        return None;
    }
    let version = version.to_string();
    let platform = &manifest["platforms"][format!("android-{arch}")];
    let url = platform["url"].as_str().filter(|url| is_official_apk(endpoint, &version, url))?;
    let signature = platform["signature"].as_str().filter(|s| !s.is_empty())?;
    let sha256 = platform["sha256"].as_str().filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(ApkUpdate {
        release: ReleaseInfo {
            name: format!("Prancha v{version}"),
            date: manifest["pub_date"].as_str().map(str::to_string),
            notes: clip_notes(manifest["notes"].as_str().unwrap_or_default().to_string()),
            url: release_page(endpoint, &version).unwrap_or_default(),
            version,
        },
        url: url.to_string(),
        signature: signature.to_string(),
        sha256: sha256.to_ascii_lowercase(),
    })
}

/// Por que um APK baixado foi descartado. Os códigos são os mesmos dos erros do desktop.
#[cfg(any(test, target_os = "android"))]
#[derive(Debug, PartialEq)]
pub enum ApkRejected {
    Signature,
    Hash,
    Io(String),
}

/// Confere o arquivo inteiro contra a assinatura minisign (que também declara a versão, como o `requireSignedVersion`
/// do desktop) e contra o SHA-256 anunciado. A chave pública é a mesma do `tauri.conf.json` do desktop.
#[cfg(any(test, target_os = "android"))]
pub fn verify_apk(path: &Path, update: &ApkUpdate, pubkey: &str) -> Result<(), ApkRejected> {
    use base64::Engine as _;
    use minisign_verify::{PublicKey, Signature};
    use std::io::Read as _;

    let text = |b64: &str| {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| ApkRejected::Signature)?;
        String::from_utf8(bytes).map_err(|_| ApkRejected::Signature)
    };
    let key = PublicKey::decode(&text(pubkey)?).map_err(|_| ApkRejected::Signature)?;
    let signature = Signature::decode(&text(&update.signature)?).map_err(|_| ApkRejected::Signature)?;
    let mut verifier = key.verify_stream(&signature).map_err(|_| ApkRejected::Signature)?;
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(path).map_err(|e| ApkRejected::Io(e.to_string()))?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf).map_err(|e| ApkRejected::Io(e.to_string()))?;
        if read == 0 {
            break;
        }
        verifier.update(&buf[..read]);
        hasher.update(&buf[..read]);
    }
    verifier.finalize().map_err(|_| ApkRejected::Signature)?;
    // O comentário confiável só vale depois de a assinatura global passar, e é ela que cobre o comentário.
    let signed = signature.trusted_comment().split('\t').find_map(|field| field.strip_prefix("version:"));
    let signed = signed.and_then(|v| Version::parse(v.trim_start_matches('v')).ok());
    if signed.is_none_or(|v| v.to_string() != update.release.version) {
        return Err(ApkRejected::Signature);
    }
    let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual != update.sha256 {
        return Err(ApkRejected::Hash);
    }
    Ok(())
}

/// O `latest.json` de uma release, o mesmo que o plugin lê no desktop.
#[cfg(target_os = "android")]
pub async fn fetch_manifest(endpoint: &str) -> Result<Value, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder().user_agent("Prancha").timeout(CHECK_TIMEOUT).build().map_err(|e| e.to_string())?;
    let response = client.get(endpoint).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let body = response.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

/// Baixa direto para o arquivo, sem guardar o APK inteiro na memória do celular.
#[cfg(target_os = "android")]
pub async fn download_to(url: &str, path: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder().user_agent("Prancha").timeout(DOWNLOAD_TIMEOUT).build().map_err(|e| e.to_string())?;
    let mut response = client.get(url).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let total = response.content_length();
    let mut file = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut downloaded = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        progress(downloaded, total);
    }
    file.sync_all().map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Erros
// ---------------------------------------------------------------------------

#[cfg(desktop)]
pub fn describe(error: &UpdaterError) -> AppError {
    match error {
        UpdaterError::Reqwest(_) | UpdaterError::Network(_) | UpdaterError::ReleaseNotFound => {
            AppError::user("network", "Não foi possível falar com o GitHub. Verifique sua conexão e tente novamente.")
        }
        UpdaterError::Minisign(_)
        | UpdaterError::Base64(_)
        | UpdaterError::SignatureUtf8(_)
        | UpdaterError::SignedVersionMismatch { .. }
        | UpdaterError::MissingSignedVersion => {
            AppError::user("signature", "A atualização não passou na verificação de segurança e foi descartada. Nada foi alterado.")
        }
        UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_) => {
            AppError::user("no_package", "Esta versão não tem pacote para o seu sistema.")
        }
        UpdaterError::Io(e) if e.kind() == ErrorKind::StorageFull => {
            AppError::user("disk", "Falta espaço em disco para instalar a atualização. Libere espaço e tente novamente.")
        }
        UpdaterError::Io(e) if e.kind() == ErrorKind::PermissionDenied => {
            AppError::user("permission", "O sistema não permitiu abrir o instalador. Verifique suas permissões e tente novamente.")
        }
        _ => AppError::user("install", "Não foi possível abrir o instalador. A versão atual continua funcionando."),
    }
}

/// Detalhes técnicos para diagnóstico, sem incomodar quem está lendo. Recomeça ao passar do limite.
pub fn log(data_dir: &Path, message: &str) {
    let path = data_dir.join("updates.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = fs::remove_file(&path);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{} {message}", now_ms());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn release(version: &str) -> ReleaseInfo {
        ReleaseInfo { version: version.into(), name: format!("Prancha v{version}"), date: None, notes: "## Novidades\n- Algo".into(), url: String::new() }
    }

    #[test]
    fn compares_versions_by_number_and_never_offers_previews() {
        assert!(!is_newer(&v("1.2.3"), &v("1.2.3"), false), "igual");
        assert!(!is_newer(&v("1.2.3"), &v("1.2.2"), false), "inferior");
        assert!(is_newer(&v("1.2.3"), &v("1.2.4"), false), "PATCH");
        assert!(is_newer(&v("1.2.3"), &v("1.3.0"), false), "MINOR");
        assert!(is_newer(&v("1.2.3"), &v("2.0.0"), false), "MAJOR");
        assert!(is_newer(&v("1.2.9"), &v("1.2.10"), false), "dois dígitos em PATCH");
        assert!(is_newer(&v("1.9.0"), &v("1.10.0"), false), "dois dígitos em MINOR");
        assert!(is_newer(&v("9.0.0"), &v("10.0.0"), false), "dois dígitos em MAJOR");
        assert!(!is_newer(&v("1.2.10"), &v("1.2.9"), false), "texto diria o contrário");
        assert!(!is_newer(&v("1.2.3"), &v("1.3.0-beta.1"), false), "pré-lançamento");
    }

    #[test]
    fn early_access_also_offers_previews_and_always_reaches_the_official_version() {
        assert!(is_newer(&v("0.19.0"), &v("0.20.0-ea.1"), true), "prévia da próxima versão");
        assert!(is_newer(&v("0.20.0-ea.1"), &v("0.20.0-ea.2"), true), "prévia seguinte");
        assert!(is_newer(&v("0.20.0-ea.9"), &v("0.20.0-ea.10"), true), "dois dígitos");
        assert!(is_newer(&v("0.19.0"), &v("0.19.1"), true), "as estáveis continuam chegando");
        assert!(!is_newer(&v("0.20.0"), &v("0.20.0-ea.3"), true), "prévia da versão já instalada");
        assert!(!is_newer(&v("0.19.0"), &v("0.20.0-beta.1"), true), "outro sufixo não é do Early Access");
        assert!(!is_newer(&v("0.19.0"), &v("0.20.0-ea.x"), true), "sem número");
        // Desligado: nenhuma prévia, mas quem ficou numa delas recebe a oficial.
        assert!(!is_newer(&v("0.19.0"), &v("0.20.0-ea.1"), false));
        assert!(!is_newer(&v("0.20.0-ea.1"), &v("0.20.0-ea.2"), false));
        assert!(is_newer(&v("0.20.0-ea.2"), &v("0.20.0"), false));
    }

    #[test]
    fn early_access_starts_off_and_leaving_it_hides_the_preview_already_found() {
        let conn = db::open_in_memory().unwrap();
        assert!(!early_access(&conn).unwrap());
        library::set_setting(&conn, EARLY_ACCESS_KEY, &json!(true)).unwrap();
        assert!(early_access(&conn).unwrap());
        record_check(&conn, &v("0.19.0"), Some(release("0.20.0-ea.1"))).unwrap();
        assert_eq!(snapshot(&conn, &v("0.19.0"), false).unwrap().available.unwrap().version, "0.20.0-ea.1");
        library::set_setting(&conn, EARLY_ACCESS_KEY, &json!(false)).unwrap();
        assert_eq!(snapshot(&conn, &v("0.19.0"), false).unwrap().available, None);
        record_check(&conn, &v("0.19.0"), Some(release("0.19.1"))).unwrap();
        assert_eq!(snapshot(&conn, &v("0.19.0"), false).unwrap().available.unwrap().version, "0.19.1", "a estável continua oferecida");
    }

    #[test]
    fn first_run_does_not_count_as_an_update() {
        let conn = db::open_in_memory().unwrap();
        reconcile(&conn, &v("0.2.0")).unwrap();
        let snap = snapshot(&conn, &v("0.2.0"), false).unwrap();
        assert_eq!(snap.welcome, None);
        assert_eq!(snap.updated_at, None);
    }

    #[test]
    fn coming_from_a_version_without_updater_counts_as_an_update() {
        let conn = db::open_in_memory().unwrap();
        library::set_setting(&conn, "appearance.theme", &json!("light")).unwrap();
        reconcile(&conn, &v("0.2.0")).unwrap();
        assert_eq!(snapshot(&conn, &v("0.2.0"), false).unwrap().welcome.unwrap().version, "0.2.0");
    }

    #[test]
    fn welcome_appears_once_after_a_confirmed_update_and_survives_being_closed_unseen() {
        let conn = db::open_in_memory().unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        remember_release(&conn, &release("1.1.0")).unwrap();
        mark_ready_to_install(&conn, "1.1.0").unwrap();

        // O instalador rodou e a nova versão abriu.
        reconcile(&conn, &v("1.1.0")).unwrap();
        let snap = snapshot(&conn, &v("1.1.0"), false).unwrap();
        let welcome = snap.welcome.unwrap();
        assert_eq!(welcome.version, "1.1.0");
        assert_eq!(welcome.release.unwrap().notes, "## Novidades\n- Algo", "notas guardadas, sem internet");
        assert!(snap.updated_at.is_some());
        assert_eq!(snap.failed_version, None);

        // Fechou sem ver: aparece de novo.
        reconcile(&conn, &v("1.1.0")).unwrap();
        assert!(snapshot(&conn, &v("1.1.0"), false).unwrap().welcome.is_some());

        // Viu: não repete.
        notes_shown(&conn, "1.1.0").unwrap();
        reconcile(&conn, &v("1.1.0")).unwrap();
        assert_eq!(snapshot(&conn, &v("1.1.0"), false).unwrap().welcome, None);
        assert_eq!(load_state(&conn).unwrap().notes_shown_version.as_deref(), Some("1.1.0"));
    }

    #[test]
    fn installer_that_did_not_finish_is_reported_and_never_counted_as_updated() {
        let conn = db::open_in_memory().unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        mark_ready_to_install(&conn, "1.1.0").unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        let snap = snapshot(&conn, &v("1.0.0"), false).unwrap();
        assert_eq!(snap.failed_version.as_deref(), Some("1.1.0"));
        assert_eq!(snap.welcome, None);
        assert_eq!(snap.updated_at, None);
        assert_eq!(load_state(&conn).unwrap().pending_version, None);

        // "Depois" encerra o aviso sem apagar a decisão.
        decline(&conn, "1.1.0").unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        let snap = snapshot(&conn, &v("1.0.0"), false).unwrap();
        assert_eq!(snap.failed_version, None);
        assert_eq!(snap.declined_version.as_deref(), Some("1.1.0"));
    }

    #[test]
    fn being_closed_by_the_installer_is_not_a_crash() {
        let conn = db::open_in_memory().unwrap();
        let open = |version: &str| {
            forgive_exit(&conn, &v(version)).unwrap();
            let telemetry_crash = library::get_setting(&conn, "telemetry.running").unwrap().is_some();
            let crashed = diagnostics::on_launch(&conn).unwrap();
            library::set_setting(&conn, "telemetry.running", &json!(true)).unwrap();
            reconcile(&conn, &v(version)).unwrap();
            (crashed, telemetry_crash)
        };
        assert_eq!(open("1.0.0"), (false, false));
        // O instalador encerrou o app sem fechamento normal, e a versão nova abriu.
        assert_eq!(open("1.1.0"), (false, false));
        assert_eq!(open("1.2.0-ea.1"), (false, false), "também entre prévias");
        // Sem trocar de versão, a marca continua valendo: foi uma queda.
        assert_eq!(open("1.2.0-ea.1"), (true, true));
    }

    fn notices(conn: &Connection) -> Vec<(String, String)> {
        let page = notifications::list(conn, &Default::default()).unwrap();
        page.items.into_iter().map(|n| (n.kind, n.body)).collect()
    }

    #[test]
    fn the_center_records_installed_and_failed_updates_once() {
        let conn = db::open_in_memory().unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        assert!(notices(&conn).is_empty(), "a primeira execução não é atualização");
        mark_ready_to_install(&conn, "1.1.0").unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        assert_eq!(notices(&conn), vec![("update_failed".to_string(), "A instalação da v1.1.0 não terminou. A versão atual continua funcionando.".to_string())]);
        reconcile(&conn, &v("1.1.0")).unwrap();
        reconcile(&conn, &v("1.1.0")).unwrap();
        let kinds: Vec<String> = notices(&conn).into_iter().map(|(k, _)| k).collect();
        assert_eq!(kinds, vec!["update_installed", "update_failed"], "reabrir não repete");
    }

    #[test]
    fn installed_version_clears_what_it_settles() {
        let conn = db::open_in_memory().unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        record_check(&conn, &v("1.0.0"), Some(release("1.1.0"))).unwrap();
        decline(&conn, "1.1.0").unwrap();
        let snap = snapshot(&conn, &v("1.0.0"), false).unwrap();
        assert_eq!(snap.available.unwrap().version, "1.1.0");

        reconcile(&conn, &v("1.1.0")).unwrap();
        let snap = snapshot(&conn, &v("1.1.0"), false).unwrap();
        assert_eq!(snap.available, None);
        assert_eq!(snap.declined_version, None);
    }

    #[test]
    fn a_check_that_finds_nothing_clears_the_available_version() {
        let conn = db::open_in_memory().unwrap();
        record_check(&conn, &v("1.0.0"), Some(release("1.1.0"))).unwrap();
        record_check(&conn, &v("1.0.0"), None).unwrap();
        let state = load_state(&conn).unwrap();
        assert_eq!(state.available, None);
        assert_eq!(state.last_seen_version.as_deref(), Some("1.0.0"));
        assert!(state.last_check_at.is_some());
    }

    #[test]
    fn saved_state_survives_reopening_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        {
            let conn = db::open(&path).unwrap();
            reconcile(&conn, &v("1.0.0")).unwrap();
            record_check(&conn, &v("1.0.0"), Some(release("1.1.0"))).unwrap();
            decline(&conn, "1.1.0").unwrap();
        }
        let conn = db::open(&path).unwrap();
        reconcile(&conn, &v("1.0.0")).unwrap();
        let snap = snapshot(&conn, &v("1.0.0"), false).unwrap();
        assert_eq!(snap.available.unwrap().version, "1.1.0");
        assert_eq!(snap.declined_version.as_deref(), Some("1.1.0"));
    }

    #[test]
    fn notes_cache_keeps_the_newest_versions_that_fit() {
        let conn = db::open_in_memory().unwrap();
        let big: Vec<ReleaseInfo> = (0..40).rev().map(|i| ReleaseInfo { notes: "x".repeat(4000), ..release(&format!("1.0.{i}")) }).collect();
        store_history(&conn, &big).unwrap();
        let kept = load_releases(&conn).unwrap();
        assert!(!kept.is_empty() && kept.len() < 40);
        assert_eq!(kept[0].version, "1.0.39");
        assert!(history_is_fresh(&conn).unwrap());
    }

    const ENDPOINT: &str = "https://github.com/CAKeysama/prancha/releases/latest/download/latest.json";

    #[test]
    fn only_packages_of_the_announced_official_release_are_accepted() {
        let ok = "https://github.com/CAKeysama/prancha/releases/download/v1.3.0/Prancha_1.3.0_x64-setup.exe";
        assert!(is_official_package(ENDPOINT, "1.3.0", ok));
        assert!(is_official_package(ENDPOINT, "1.3.0", "https://github.com/CAKeysama/prancha/releases/download/v1.3.0/Prancha_1.3.0_x64_pt-BR.msi"));
        for bad in [
            "https://github.com/outra-pessoa/prancha/releases/download/v1.3.0/Prancha_1.3.0_x64-setup.exe",
            "https://exemplo.com/CAKeysama/prancha/releases/download/v1.3.0/Prancha_1.3.0_x64-setup.exe",
            "http://github.com/CAKeysama/prancha/releases/download/v1.3.0/Prancha_1.3.0_x64-setup.exe",
            "https://github.com/CAKeysama/prancha/releases/download/v1.2.0/Prancha_1.2.0_x64-setup.exe",
            "https://github.com/CAKeysama/prancha/releases/download/v1.3.0/sub/Prancha_1.3.0_x64-setup.exe",
            "https://github.com/CAKeysama/prancha/releases/download/v1.3.0/Prancha_1.3.0_x64.tar.gz",
        ] {
            assert!(!is_official_package(ENDPOINT, "1.3.0", bad), "{bad}");
        }
        assert!(!is_official_package("https://exemplo.com/latest.json", "1.3.0", ok));
    }

    // Chave descartável, gerada só para estes testes com `tauri signer generate`; o arquivo foi assinado com
    // `tauri signer sign --app-version 9.9.9`, como o workflow de release assina o APK.
    const TEST_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDA4N0YyRkM4MUFCRkMxRDUKUldUVndiOGF5QzkvQ0NEVVJFUzdrcUViN2kxK09NSmtyRDBOT256QWkvUzAxY0JTYnhFUFIvR2sK";
    const TEST_APK: &[u8] = b"APK de teste do Prancha\n";
    const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUVndiOGF5QzkvQ0tocGpQVVk3UldmYkM2cU5qQVhBWHVhbENFeEhNdmNuTlcyWktVN0Q0clpNRjJNQVIycnkvU0RnaGdqcXo0WFAwQ2srNnFoOHdNQm9hamp2WlllR3dJPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk0ODQyMzM3CWZpbGU6cGF5bG9hZC5hcGsJdmVyc2lvbjo5LjkuOQp0OUM4VDU4RlpVby94ejJRRHFlUjd5VlVtK1E1U3VBemx3bTZpenVGY2YveWNjRW9FczFabUZ2Rk1JV1J2R2NUc0hHUUtoYzlWa3VDeE44L3kwdU9Cdz09Cg==";
    const TEST_SHA256: &str = "0966529c4da04f8d39faa8d8b4050ff3e1fa075ccf088ee84cc1c76780a30e27";

    fn apk_manifest(version: &str, platform: Value) -> Value {
        json!({ "version": version, "notes": "## Novidades\n- No celular", "pub_date": "2026-11-16T12:00:00Z", "platforms": {
            "windows-x86_64": { "url": format!("https://github.com/CAKeysama/prancha/releases/download/v{version}/Prancha_{version}_x64-setup.exe"), "signature": "x" },
            "android-aarch64": platform,
        }})
    }

    fn apk_platform(version: &str) -> Value {
        json!({ "url": format!("https://github.com/CAKeysama/prancha/releases/download/v{version}/Prancha_{version}_android-arm64.apk"), "signature": TEST_SIGNATURE, "sha256": TEST_SHA256 })
    }

    #[test]
    fn the_android_app_takes_only_its_own_official_apk_from_a_newer_version() {
        let found = apk_from_manifest(&apk_manifest("9.9.9", apk_platform("9.9.9")), &v("9.9.8"), ENDPOINT, "aarch64", false).expect("versão nova com APK");
        assert_eq!(found.release.version, "9.9.9");
        assert_eq!(found.release.url, "https://github.com/CAKeysama/prancha/releases/tag/v9.9.9");
        assert_eq!(found.release.notes, "## Novidades\n- No celular");
        assert!(found.url.ends_with("/v9.9.9/Prancha_9.9.9_android-arm64.apk"));

        // Com o Early Access, o APK de uma prévia também serve; a mesma origem e a mesma versão continuam exigidas.
        let preview = apk_manifest("9.9.10-ea.1", apk_platform("9.9.10-ea.1"));
        assert_eq!(apk_from_manifest(&preview, &v("9.9.9"), ENDPOINT, "aarch64", true).unwrap().release.version, "9.9.10-ea.1");
        assert!(apk_from_manifest(&preview, &v("9.9.9"), ENDPOINT, "aarch64", false).is_none());

        let none = |manifest: Value, current: &str, arch: &str| apk_from_manifest(&manifest, &v(current), ENDPOINT, arch, false).is_none();
        assert!(none(apk_manifest("9.9.9", apk_platform("9.9.9")), "9.9.9", "aarch64"), "mesma versão");
        assert!(none(apk_manifest("10.0.0-beta.1", apk_platform("10.0.0-beta.1")), "9.9.8", "aarch64"), "prévia");
        assert!(none(apk_manifest("9.9.9", apk_platform("9.9.9")), "9.9.8", "x86_64"), "sem APK para a arquitetura");
        assert!(none(apk_manifest("9.9.9", apk_platform("9.9.8")), "9.9.7", "aarch64"), "APK de outra versão");
        let mut other = apk_platform("9.9.9");
        other["url"] = json!("https://github.com/outra-pessoa/prancha/releases/download/v9.9.9/Prancha_9.9.9_android-arm64.apk");
        assert!(none(apk_manifest("9.9.9", other), "9.9.8", "aarch64"), "fora das releases oficiais");
        let mut exe = apk_platform("9.9.9");
        exe["url"] = json!("https://github.com/CAKeysama/prancha/releases/download/v9.9.9/Prancha_9.9.9_x64-setup.exe");
        assert!(none(apk_manifest("9.9.9", exe), "9.9.8", "aarch64"), "instalador do Windows no lugar do APK");
        for field in ["signature", "sha256"] {
            let mut missing = apk_platform("9.9.9");
            missing[field] = json!("");
            assert!(none(apk_manifest("9.9.9", missing), "9.9.8", "aarch64"), "sem {field}");
        }
        // O APK não serve ao desktop, e o instalador do Windows não serve ao Android.
        assert!(!is_official_package(ENDPOINT, "9.9.9", &found.url));
        assert!(!is_official_apk(ENDPOINT, "9.9.9", "https://github.com/CAKeysama/prancha/releases/download/v9.9.9/Prancha_9.9.9_x64-setup.exe"));
    }

    #[test]
    fn the_apk_is_installed_only_with_a_valid_signature_for_the_announced_version_and_the_announced_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Prancha.apk");
        fs::write(&path, TEST_APK).unwrap();
        let update = apk_from_manifest(&apk_manifest("9.9.9", apk_platform("9.9.9")), &v("9.9.8"), ENDPOINT, "aarch64", false).unwrap();
        assert_eq!(verify_apk(&path, &update, TEST_PUBKEY), Ok(()));

        // Arquivo trocado: a assinatura já recusa, antes do SHA-256.
        fs::write(&path, b"outro arquivo").unwrap();
        assert_eq!(verify_apk(&path, &update, TEST_PUBKEY), Err(ApkRejected::Signature));
        fs::write(&path, TEST_APK).unwrap();

        // Assinatura verdadeira de uma versão, apresentada como outra.
        let mut relabeled = update.clone();
        relabeled.release.version = "9.9.10".into();
        assert_eq!(verify_apk(&path, &relabeled, TEST_PUBKEY), Err(ApkRejected::Signature));

        // Outra chave pública: a do Prancha de verdade não reconhece a chave de teste.
        let official = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUxRjkyMzNCRkZCNUI0QkEKUldTNnRMWC9PeVA1VVpJRkZvL1hQM1RGdmRNd2RWWUh2YlJvLzNzMy8wUThIU1pWQVA4Yy9lNHoK";
        assert_eq!(verify_apk(&path, &update, official), Err(ApkRejected::Signature));

        let mut wrong_hash = update.clone();
        wrong_hash.sha256 = "0".repeat(64);
        assert_eq!(verify_apk(&path, &wrong_hash, TEST_PUBKEY), Err(ApkRejected::Hash));

        let mut garbage = update.clone();
        garbage.signature = "não é base64".into();
        assert_eq!(verify_apk(&path, &garbage, TEST_PUBKEY), Err(ApkRejected::Signature));
        assert!(matches!(verify_apk(&dir.path().join("sumiu.apk"), &update, TEST_PUBKEY), Err(ApkRejected::Io(_))));
    }

    #[test]
    fn release_urls_come_from_the_configured_repository() {
        assert_eq!(release_page(ENDPOINT, "1.3.0").unwrap(), "https://github.com/CAKeysama/prancha/releases/tag/v1.3.0");
        assert_eq!(releases_api(ENDPOINT).unwrap(), "https://api.github.com/repos/CAKeysama/prancha/releases?per_page=100");
    }

    #[test]
    fn github_response_keeps_only_stable_versions_in_numeric_order() {
        let raw = json!([
            { "tag_name": "v1.2.9", "name": "Prancha v1.2.9", "body": "antiga", "published_at": "2026-01-01T00:00:00Z", "html_url": "u1", "draft": false, "prerelease": false },
            { "tag_name": "v1.3.0-beta.1", "name": "b", "body": "", "html_url": "u2", "draft": false, "prerelease": false },
            { "tag_name": "v1.4.0", "name": "p", "body": "", "html_url": "u3", "draft": false, "prerelease": true },
            { "tag_name": "v1.5.0", "name": "r", "body": "", "html_url": "u4", "draft": true, "prerelease": false },
            { "tag_name": "ferramentas", "name": "x", "body": "", "html_url": "u5" },
            { "tag_name": "v1.2.10", "name": null, "body": null, "published_at": null, "html_url": "u6", "draft": false, "prerelease": false },
        ])
        .to_string();
        let releases = parse_releases(&raw, &v("1.2.9"), false).unwrap();
        assert_eq!(releases.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["1.2.10", "1.2.9"]);
        assert_eq!(releases[0].name, "Prancha v1.2.10");
        assert_eq!(releases[0].notes, "");
        assert!(parse_releases("{\"message\":\"rate limit\"}", &v("1.2.9"), false).is_err());
    }

    /// Uma release como a API do GitHub responde, fora de ordem de propósito nos testes.
    fn github(tag: &str, prerelease: bool, assets: &[&str]) -> Value {
        let assets: Vec<Value> = assets.iter().map(|name| json!({ "name": name })).collect();
        json!({ "tag_name": tag, "name": tag, "body": "", "html_url": "u", "draft": false, "prerelease": prerelease, "assets": assets })
    }

    #[test]
    fn early_access_reads_the_manifest_of_the_newest_published_version() {
        const FILES: &[&str] = &["Prancha.exe", "latest.json"];
        let find = |list: Value| early_access_endpoint(ENDPOINT, &list.to_string()).unwrap();
        let manifest = |version: &str| Some(format!("https://github.com/CAKeysama/prancha/releases/download/v{version}/latest.json"));
        let list = json!([github("v0.19.0", false, FILES), github("v0.20.0-ea.10", true, FILES), github("v0.20.0-ea.9", true, FILES)]);
        assert_eq!(find(list), manifest("0.20.0-ea.10"));
        let list = json!([github("v0.20.0-ea.2", true, FILES), github("v0.20.0", false, FILES)]);
        assert_eq!(find(list), manifest("0.20.0"), "a oficial passa a prévia dela");
        let mut draft = github("v0.22.0", false, FILES);
        draft["draft"] = json!(true);
        let ignored = json!([draft, github("v0.21.0-ea.1", true, &["Prancha.exe"]), github("v0.21.0-beta.1", true, FILES), github("ferramentas", true, FILES), github("v0.19.0", false, FILES)]);
        assert_eq!(find(ignored), manifest("0.19.0"), "rascunho, sem latest.json e outros sufixos ficam de fora");
        assert_eq!(find(json!([])), None);
        assert!(early_access_endpoint(ENDPOINT, "{\"message\":\"rate limit\"}").is_err());
    }

    #[test]
    fn history_shows_only_the_previews_that_matter_to_who_is_looking() {
        let raw = json!([github("v0.19.0-ea.1", true, &[]), github("v0.20.0-ea.1", true, &[]), github("v0.19.0", false, &[]), github("v0.20.0-ea.2", true, &[])]).to_string();
        let versions = |current: &str, early: bool| parse_releases(&raw, &v(current), early).unwrap().into_iter().map(|r| r.version).collect::<Vec<_>>();
        assert_eq!(versions("0.19.0", false), ["0.19.0"]);
        assert_eq!(versions("0.19.0", true), ["0.20.0-ea.2", "0.20.0-ea.1", "0.19.0"], "sem as prévias que já viraram versão oficial");
        assert_eq!(versions("0.20.0-ea.1", false), ["0.20.0-ea.1", "0.19.0"], "a instalada sempre aparece");
    }

    #[test]
    fn sha256_is_checked_against_the_announced_package() {
        let url = "https://github.com/CAKeysama/prancha/releases/download/v1.3.0/a.exe";
        // SHA-256 de "abc", do padrão FIPS 180.
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let manifest = json!({ "platforms": { "windows-x86_64": { "url": url, "signature": "s", "sha256": abc } } });
        assert_eq!(expected_sha256(&manifest, url).as_deref(), Some(abc));
        assert_eq!(expected_sha256(&manifest, "outra"), None);
        assert_eq!(expected_sha256(&json!({}), url), None);
        assert!(sha256_matches(b"abc", abc));
        assert!(sha256_matches(b"abc", &abc.to_uppercase()));
        assert!(!sha256_matches(b"abd", abc));
    }

    #[test]
    fn errors_become_clear_messages_by_cause() {
        let code = |e: UpdaterError| describe(&e).code();
        assert_eq!(code(UpdaterError::Network("x".into())), "network");
        assert_eq!(code(UpdaterError::ReleaseNotFound), "network");
        assert_eq!(code(UpdaterError::MissingSignedVersion), "signature");
        assert_eq!(code(UpdaterError::TargetNotFound("x".into())), "no_package");
        assert_eq!(code(UpdaterError::Io(std::io::Error::from(ErrorKind::StorageFull))), "disk");
        assert_eq!(code(UpdaterError::Io(std::io::Error::from(ErrorKind::PermissionDenied))), "permission");
        assert_eq!(code(UpdaterError::Io(std::io::Error::from(ErrorKind::Other))), "install");
    }

    #[test]
    fn log_restarts_when_it_grows_too_much() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("updates.log");
        fs::write(&path, vec![b'x'; MAX_LOG_BYTES as usize + 1]).unwrap();
        log(dir.path(), "detalhe");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("detalhe\n") && text.len() < 64);
    }
}
