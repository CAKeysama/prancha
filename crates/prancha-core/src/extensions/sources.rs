//! Chama as fontes, filtra o que chega e guarda o que a biblioteca online precisa lembrar.
//! Tudo que vem de uma extensão é tratado como dado de terceiros: tamanho limitado, sem endereços fora das regras
//! e nenhuma obra que indique sexualização de menores.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use reqwest::Url;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use super::net::{Access, Cancel, Limits, Request};
use super::page_cache::ChapterSlot;
use super::runtime::{ComicDetails, Filter, Installed, Page, PublicationStatus, SearchPage};
use super::suwayomi::{self, Browse};
use super::identity;
use super::reading::{self, ReadState};
use super::{address, downloads, failure, install, minors};
use crate::core::Core;
use crate::covers;
use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::notifications;
use crate::library::{self, ComicFileInfo, Progress};

const MAX_RESULTS: usize = 200;
const MAX_CHAPTERS: usize = 5000;
const MAX_TITLE_CHARS: usize = 300;
const MAX_TEXT_CHARS: usize = 4000;
const MAX_NAMES: usize = 32;
const MAX_REMOTE_ID_BYTES: usize = 4096;
/// Nome de grupo de tradução guardado (o resto é cortado).
const MAX_GROUP_CHARS: usize = 120;

/// O capítulo `c` é de um grupo escondido na obra (M13). Vale para qualquer consulta com `online_chapters c`.
pub const HIDDEN_SQL: &str = "EXISTS (SELECT 1 FROM series_hidden_groups h WHERE h.series_id = c.series_id AND h.name = coalesce(c.scanlator, ''))";

/// Um capítulo como a fonte o entregou, mais o grupo de tradução, que o contrato das extensões WebAssembly
/// ainda não tem (só a ponte do Mihon informa).
#[derive(Debug, Clone)]
pub struct SourceChapter {
    pub chapter: super::runtime::Chapter,
    pub group: Option<String>,
}

impl From<super::runtime::Chapter> for SourceChapter {
    fn from(chapter: super::runtime::Chapter) -> Self {
        SourceChapter { chapter, group: None }
    }
}
const MAX_COVER_BYTES: u64 = 16 * 1024 * 1024;
const COVER_TIMEOUT: Duration = Duration::from_secs(30);
const CONCURRENT_IMAGES: usize = 4;
/// Por fonte: uma lenta não segura as outras.
const CONCURRENT_CHECKS: usize = 4;
/// Falhas seguidas: a fonte está com problema, e as outras obras da página ficam para a próxima vez.
const MAX_CHECK_FAILURES: usize = 3;
const MAX_CACHED_CHAPTERS: usize = 8;
/// Obras só vistas em uma busca saem do banco depois deste tempo.
const STALE_AFTER_MS: i64 = 30 * 24 * 60 * 60 * 1000;

// ---------------------------------------------------------------------------
// Cancelamento das consultas da interface
// ---------------------------------------------------------------------------

/// Consultas em andamento, para a interface poder desistir de uma tela que já saiu.
#[derive(Default)]
pub struct Requests(Mutex<HashMap<String, Cancel>>);

impl Requests {
    pub fn begin(&self, id: &str) -> Cancel {
        let cancel = Cancel::default();
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), cancel.clone());
        cancel
    }

    pub fn end(&self, id: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }

    pub fn cancel(&self, id: &str) {
        if let Some(cancel) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id) {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// As fontes que a pessoa está esperando agora. Cada extensão limita os pedidos por segundo ao site dela, então a fila é
/// uma só: enquanto alguém espera uma obra ou um capítulo, o que roda em segundo plano na mesma fonte dá a vez.
#[derive(Default)]
pub struct Foreground {
    waiting: Mutex<HashMap<String, usize>>,
    left: Condvar,
}

/// O segundo plano não espera para sempre: uma fonte travada não segura o resto da lista.
const YIELD_FOR: Duration = Duration::from_secs(30);
const YIELD_STEP: Duration = Duration::from_millis(200);

struct InFront<'a> {
    foreground: &'a Foreground,
    source_id: String,
}

impl Drop for InFront<'_> {
    fn drop(&mut self) {
        let mut waiting = self.foreground.waiting.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = waiting.get_mut(&self.source_id) {
            *count -= 1;
            if *count == 0 {
                waiting.remove(&self.source_id);
            }
        }
        self.foreground.left.notify_all();
    }
}

impl Foreground {
    fn enter(&self, source_id: &str) -> InFront<'_> {
        *self.waiting.lock().unwrap_or_else(|e| e.into_inner()).entry(source_id.to_string()).or_default() += 1;
        InFront { foreground: self, source_id: source_id.to_string() }
    }

    /// Volta quando ninguém espera por esta fonte, ou quando a consulta é cancelada.
    fn yield_to_person(&self, source_id: &str, cancel: Option<&Cancel>) {
        let until = Instant::now() + YIELD_FOR;
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        while waiting.contains_key(source_id) && Instant::now() < until && !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            waiting = self.left.wait_timeout(waiting, YIELD_STEP).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

/// Limita quantas imagens são buscadas ao mesmo tempo: uma grade inteira não vira uma rajada contra o servidor.
pub struct Gate {
    used: Mutex<usize>,
    freed: Condvar,
}

impl Default for Gate {
    fn default() -> Self {
        Gate { used: Mutex::new(0), freed: Condvar::new() }
    }
}

struct Permit<'a>(&'a Gate);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        *self.0.used.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.freed.notify_one();
    }
}

impl Gate {
    fn enter(&self) -> Permit<'_> {
        let mut used = self.used.lock().unwrap_or_else(|e| e.into_inner());
        while *used >= CONCURRENT_IMAGES {
            used = self.freed.wait(used).unwrap_or_else(|e| e.into_inner());
        }
        *used += 1;
        Permit(self)
    }
}

/// Listas de páginas dos capítulos abertos há pouco, para cada imagem não consultar a fonte de novo.
#[derive(Default)]
pub struct ChapterPages(Mutex<HashMap<i64, Arc<Vec<Page>>>>);

impl ChapterPages {
    fn get(&self, chapter_id: i64) -> Option<Arc<Vec<Page>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(&chapter_id).cloned()
    }

    fn put(&self, chapter_id: i64, pages: Arc<Vec<Page>>) {
        let mut lists = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // shortcut: esvazia tudo em vez de tirar o mais antigo; quem estiver lendo só consulta a fonte mais uma vez.
        if lists.len() >= MAX_CACHED_CHAPTERS {
            lists.clear();
        }
        lists.insert(chapter_id, pages);
    }

    fn forget(&self, chapter_id: i64) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&chapter_id);
    }
}

// ---------------------------------------------------------------------------
// Fontes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSummary {
    pub extension_id: String,
    pub extension_name: String,
    pub repository_name: String,
    pub source_id: String,
    pub name: String,
    pub language: String,
    pub description: Option<String>,
    pub kinds: Vec<String>,
    pub rating: String,
    pub direction: String,
    pub supports_latest: bool,
    pub supports_search: bool,
}

/// Fontes que podem aparecer em Explorar: as de extensões habilitadas.
pub fn available_sources(conn: &Connection) -> AppResult<Vec<SourceSummary>> {
    let mut statement = conn.prepare(
        "SELECT s.extension_id, e.name, e.repository_name, s.source_id, s.name, s.language, s.description, s.kinds, s.rating, s.direction, s.supports_latest, s.supports_search
         FROM extension_sources s JOIN installed_extensions e ON e.id = s.extension_id
         WHERE e.enabled = 1
         ORDER BY s.name COLLATE NATSORT, e.name COLLATE NATSORT",
    )?;
    let rows = statement.query_map([], |r| {
        Ok(SourceSummary {
            extension_id: r.get(0)?,
            extension_name: r.get(1)?,
            repository_name: r.get(2)?,
            source_id: r.get(3)?,
            name: r.get(4)?,
            language: r.get(5)?,
            description: r.get(6)?,
            kinds: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
            rating: r.get(8)?,
            direction: r.get(9)?,
            supports_latest: r.get::<_, i64>(10)? != 0,
            supports_search: r.get::<_, i64>(11)? != 0,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub struct SourceRow {
    pub language: String,
    pub rating: String,
    pub supports_latest: bool,
    pub supports_search: bool,
    pub min_interval_ms: u64,
}

pub fn source_row(conn: &Connection, extension_id: &str, source_id: &str) -> AppResult<SourceRow> {
    let row = conn
        .query_row(
            "SELECT language, rating, supports_latest, supports_search, min_interval_ms FROM extension_sources WHERE extension_id = ?1 AND source_id = ?2",
            [extension_id, source_id],
            |r| Ok(SourceRow { language: r.get(0)?, rating: r.get(1)?, supports_latest: r.get::<_, i64>(2)? != 0, supports_search: r.get::<_, i64>(3)? != 0, min_interval_ms: r.get::<_, i64>(4)?.max(0) as u64 }),
        )
        .optional()?;
    row.ok_or_else(|| AppError::user("source_not_found", "Esta fonte não está disponível."))
}

/// A fonte existe e a extensão está habilitada.
fn usable(core: &Core, extension_id: &str, source_id: &str) -> AppResult<(Installed, SourceRow)> {
    let row = source_row(&core.db(), extension_id, source_id)?;
    Ok((install::runnable(core, extension_id)?, row))
}

// ---------------------------------------------------------------------------
// Limpeza do que vem da extensão
// ---------------------------------------------------------------------------

fn clean(text: Option<&str>, limit: usize) -> Option<String> {
    let text: String = text?.chars().filter(|c| !c.is_control() || *c == '\n').take(limit).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn clean_names(names: &[String]) -> Vec<String> {
    names.iter().filter_map(|n| clean(Some(n), 120)).take(MAX_NAMES).collect()
}

/// Uma capa só vale se puder ser baixada sob as mesmas regras de rede da extensão.
fn safe_cover(core: &Core, extension: &Installed, url: Option<&str>) -> Option<String> {
    let url = clean(url, MAX_TEXT_CHARS)?;
    if extension.bridged {
        // Um caminho da ponte (o servidor local no Windows, o próprio app no Android): é ela quem busca a imagem na fonte.
        return suwayomi::is_cover_path(&url).then_some(url);
    }
    let parsed = Url::parse(&url).ok()?;
    core.net.check(&parsed, Access::Hosts(&extension.grant.allowed_hosts)).ok()?;
    Some(url)
}

fn status_name(status: PublicationStatus) -> &'static str {
    match status {
        PublicationStatus::Ongoing => "ongoing",
        PublicationStatus::Completed => "completed",
        PublicationStatus::Hiatus => "hiatus",
        PublicationStatus::Cancelled => "cancelled",
    }
}

// ---------------------------------------------------------------------------
// Obras
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesCard {
    pub id: i64,
    pub extension_id: String,
    pub source_id: String,
    pub source_name: Option<String>,
    pub remote_id: String,
    pub title: String,
    pub has_cover: bool,
    pub summary: Option<String>,
    pub author: Option<String>,
    pub genres: Vec<String>,
    pub status: Option<String>,
    pub language: Option<String>,
    pub following: bool,
    pub chapter_sort: String,
    pub last_checked_at: Option<i64>,
    pub last_update_at: Option<i64>,
    pub favorite: bool,
    /// Capítulos que chegaram depois da primeira sincronização e ainda não foram abertos nem marcados como lidos.
    /// Os de grupos escondidos não contam.
    pub new_count: i64,
}

const CARD_SELECT: &str = "SELECT o.id, o.extension_id, o.source_id, s.name, o.remote_id, o.title, o.cover_url, o.summary, o.author, o.genres, o.status, o.language, o.following, o.chapter_sort, o.last_checked_at, o.last_update_at, o.favorite,
        (SELECT count(*) FROM online_chapters n WHERE n.series_id = o.id AND n.acknowledged_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM series_hidden_groups h WHERE h.series_id = n.series_id AND h.name = coalesce(n.scanlator, '')))
    FROM online_series o LEFT JOIN extension_sources s ON s.extension_id = o.extension_id AND s.source_id = o.source_id";

fn card_from_row(r: &Row) -> rusqlite::Result<SeriesCard> {
    Ok(SeriesCard {
        id: r.get(0)?,
        extension_id: r.get(1)?,
        source_id: r.get(2)?,
        source_name: r.get(3)?,
        remote_id: r.get(4)?,
        title: r.get(5)?,
        has_cover: r.get::<_, Option<String>>(6)?.is_some(),
        summary: r.get(7)?,
        author: r.get(8)?,
        genres: serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default(),
        status: r.get(10)?,
        language: r.get(11)?,
        following: r.get::<_, i64>(12)? != 0,
        chapter_sort: r.get(13)?,
        last_checked_at: r.get(14)?,
        last_update_at: r.get(15)?,
        favorite: r.get::<_, i64>(16)? != 0,
        new_count: r.get(17)?,
    })
}

pub fn card(conn: &Connection, id: i64) -> AppResult<SeriesCard> {
    conn.query_row(&format!("{CARD_SELECT} WHERE o.id = ?1"), [id], card_from_row)
        .optional()?
        .ok_or_else(|| AppError::user("series_not_found", "Esta obra não está mais registrada."))
}

/// Apaga a miniatura guardada de uma obra que saiu do banco.
pub(super) fn forget_cover(core: &Core, id: i64) {
    let _ = std::fs::remove_file(cover_cache_file(core, id));
}

fn cover_cache_file(core: &Core, id: i64) -> std::path::PathBuf {
    cover_file(&core.paths, id)
}

/// Onde fica a miniatura guardada de uma obra, já baixada ou não.
pub fn cover_file(paths: &crate::core::AppPaths, id: i64) -> std::path::PathBuf {
    paths.covers.join(format!("online-{id}.jpg"))
}

struct NewSeries<'a> {
    extension_id: &'a str,
    source_id: &'a str,
    remote_id: &'a str,
    title: &'a str,
    cover_url: Option<String>,
    summary: Option<String>,
    author: Option<String>,
    genres: Option<String>,
    status: Option<&'static str>,
    language: Option<&'a str>,
    /// `None` quando esta informação não diz se os detalhes da obra já foram conferidos.
    classification: Option<&'static str>,
}

/// O que a fonte deixou de informar não apaga o que já se sabia. Devolve a obra e se os detalhes dela já foram conferidos.
fn upsert_series(core: &Core, conn: &Connection, series: &NewSeries) -> AppResult<(i64, String)> {
    let previous: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT id, cover_url FROM online_series WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3",
            [series.extension_id, series.source_id, series.remote_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, Some(old_cover))) = &previous {
        if series.cover_url.as_ref().is_some_and(|new| new != old_cover) {
            let _ = std::fs::remove_file(cover_cache_file(core, *id));
        }
    }
    let now = now_ms();
    let stored = conn.query_row(
        "INSERT INTO online_series (extension_id, source_id, remote_id, title, cover_url, summary, author, genres, status, language, created_at, updated_at, classification)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, coalesce(?8, '[]'), ?9, ?10, ?11, ?11, coalesce(?12, 'pending'))
         ON CONFLICT (extension_id, source_id, remote_id) DO UPDATE SET
            title = excluded.title,
            cover_url = coalesce(?5, cover_url),
            summary = coalesce(?6, summary),
            author = coalesce(?7, author),
            genres = coalesce(?8, genres),
            status = coalesce(?9, status),
            language = coalesce(?10, language),
            updated_at = excluded.updated_at,
            classification = CASE WHEN classification = 'known' THEN 'known' ELSE coalesce(?12, classification) END
         RETURNING id, classification",
        params![
            series.extension_id,
            series.source_id,
            series.remote_id,
            series.title,
            series.cover_url,
            series.summary,
            series.author,
            series.genres,
            series.status,
            series.language,
            now,
            series.classification
        ],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    // A obra veio da sincronização sem capa e a fonte acabou de dizer qual é: os outros aparelhos também a recebem.
    if matches!(previous, Some((_, None))) && series.cover_url.as_deref().is_some_and(address::is_portable_cover) {
        conn.execute("INSERT INTO sync_dirty (kind, ref) SELECT 'series', ?1 WHERE EXISTS (SELECT 1 FROM sync_remote_series WHERE series_id = ?1) ON CONFLICT DO NOTHING", [stored.0])?;
    }
    Ok(stored)
}

/// A obra sai do banco e de todas as telas, e fica só o endereço, para não voltar.
/// Capítulo já na biblioteca é um arquivo da pessoa: continua lá, sem ligação com a obra.
fn block_series(core: &Core, conn: &Connection, extension_id: &str, source_id: &str, remote_id: &str) -> AppResult<()> {
    conn.execute("INSERT OR IGNORE INTO blocked_series (extension_id, source_id, remote_id) VALUES (?1, ?2, ?3)", [extension_id, source_id, remote_id])?;
    crate::reading_log::forget(conn, extension_id, source_id, remote_id)?;
    // Páginas lidas antes de a obra ser reconhecida também saem.
    core.page_cache.forget_series(extension_id, source_id, remote_id);
    let id: Option<i64> = conn.query_row("SELECT id FROM online_series WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3", [extension_id, source_id, remote_id], |r| r.get(0)).optional()?;
    if let Some(id) = id {
        downloads::remove_partial_pages(core, conn, id)?;
        conn.execute("DELETE FROM online_series WHERE id = ?1", [id])?;
        let _ = std::fs::remove_file(cover_cache_file(core, id));
    }
    Ok(())
}

/// Tira o que ficou guardado de antes de a obra ser reconhecida, ou de antes de a lista de palavras mudar.
pub fn forget_blocked(core: &Core, conn: &Connection) -> AppResult<usize> {
    let rows: Vec<(String, String, String, String, String)> = {
        let mut statement = conn.prepare("SELECT extension_id, source_id, remote_id, title, genres FROM online_series")?;
        let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut removed = 0;
    for (extension_id, source_id, remote_id, title, genres) in rows {
        if minors::sexualizes_minors(&title, &serde_json::from_str::<Vec<String>>(&genres).unwrap_or_default()) {
            block_series(core, conn, &extension_id, &source_id, &remote_id)?;
            removed += 1;
        }
    }
    Ok(removed)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowsePage {
    pub results: Vec<SeriesCard>,
    pub has_more: bool,
    /// Obras que a consulta não conseguiu conferir agora: ficam de fora e podem aparecer em outra tentativa.
    pub unverified: usize,
    /// As obras da página, na ordem da fonte. Com `pending`, a tela guarda o lugar das que ainda não pode mostrar.
    pub order: Vec<i64>,
    /// As que ainda não tiveram os detalhes conferidos (ver `check_one`). Só o número: o título também não aparece antes.
    pub pending: Vec<i64>,
}

/// O que pedir a uma fonte.
#[derive(Debug, Clone, Copy)]
pub enum Listing<'a> {
    Popular,
    Latest,
    Search(&'a str),
}

fn genres_json(genres: &[String]) -> Option<String> {
    if genres.is_empty() { None } else { serde_json::to_string(genres).ok() }
}

fn details_title(details: &ComicDetails, known: &str) -> String {
    clean(Some(&details.title), MAX_TITLE_CHARS).unwrap_or_else(|| known.to_string())
}

/// Onde uma obra está: a extensão, a fonte e o identificador nela.
struct SeriesPlace<'a> {
    extension: &'a Installed,
    source_id: &'a str,
    source: &'a SourceRow,
    remote_id: &'a str,
}

/// Grava o que os detalhes dizem da obra. A que indica sexualização de menores sai de vez.
fn store_details(core: &Core, conn: &Connection, place: &SeriesPlace, known_title: &str, details: &ComicDetails) -> AppResult<()> {
    let title = details_title(details, known_title);
    let genres = clean_names(&details.genres);
    if minors::sexualizes_minors(&title, &genres) {
        return block_series(core, conn, &place.extension.id, place.source_id, place.remote_id);
    }
    upsert_series(
        core,
        conn,
        &NewSeries {
            extension_id: &place.extension.id,
            source_id: place.source_id,
            remote_id: place.remote_id,
            title: &title,
            cover_url: safe_cover(core, place.extension, details.cover_url.as_deref()),
            summary: clean(details.synopsis.as_deref(), MAX_TEXT_CHARS),
            author: Some(clean_names(&details.authors).join(", ")).filter(|a| !a.is_empty()),
            genres: genres_json(&genres),
            status: details.status.map(status_name),
            language: clean(details.language.as_deref(), 20).as_deref().or(Some(place.source.language.as_str())),
            classification: Some(if !place.extension.bridged || !genres.is_empty() { "known" } else { "unknown" }),
        },
    )?;
    Ok(())
}

struct ToCheck {
    remote_id: String,
    title: String,
}

/// Consulta os detalhes das obras que a lista trouxe sem gêneros, antes de qualquer uma aparecer. O que foi respondido
/// fica gravado, mesmo se a pessoa sair da tela: a próxima visita só pergunta o que faltou. Devolve o primeiro erro.
fn check_series(core: &Core, extension: &Installed, source_id: &str, source: &SourceRow, to_check: &[ToCheck], cancel: Option<&Cancel>) -> Option<AppError> {
    let next = AtomicUsize::new(0);
    let failures = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let first_error = Mutex::new(None);
    let work = || {
        while !stop.load(Ordering::Relaxed) && !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            let Some(item) = to_check.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
            let place = SeriesPlace { extension, source_id, source, remote_id: &item.remote_id };
            match suwayomi::details(core, &item.remote_id, cancel).and_then(|details| store_details(core, &core.db(), &place, &item.title, &details)) {
                Ok(()) => failures.store(0, Ordering::Relaxed),
                Err(error) => {
                    // Com o site pedindo verificação, nenhuma das outras vai passar.
                    if failures.fetch_add(1, Ordering::Relaxed) + 1 >= MAX_CHECK_FAILURES || matches!(error.code(), "source_protected" | "extension_cancelled") {
                        stop.store(true, Ordering::Relaxed);
                    }
                    first_error.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(error);
                }
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..CONCURRENT_CHECKS.min(to_check.len()) {
            scope.spawn(work);
        }
    });
    first_error.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// A página já gravada: as obras na ordem da fonte e as que ainda precisam dos detalhes.
struct Registered {
    ids: Vec<i64>,
    to_check: Vec<ToCheck>,
    has_more: bool,
}

/// Grava a página. `genres` é o que a lista trouxe, por obra: as extensões nativas não trazem, e nelas a classificação da
/// fonte vale para a obra que não declarar a sua.
fn register_page(core: &Core, extension: &Installed, source_id: &str, source: &SourceRow, page: SearchPage, genres: &HashMap<String, Vec<String>>) -> AppResult<Registered> {
    let mut ids = Vec::new();
    let mut to_check = Vec::new();
    {
        let mut conn = core.db();
        let tx = conn.transaction()?;
        let mut seen = HashSet::new();
        for result in page.results.iter().filter(|r| !r.id.is_empty() && r.id.len() <= MAX_REMOTE_ID_BYTES).take(MAX_RESULTS) {
            let Some(title) = clean(Some(&result.title), MAX_TITLE_CHARS) else { continue };
            if !seen.insert(result.id.as_str()) {
                continue;
            }
            let listed_genres = clean_names(genres.get(&result.id).map_or(&[], Vec::as_slice));
            let blocked: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM blocked_series WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3)", [extension.id.as_str(), source_id, result.id.as_str()], |r| r.get(0))?;
            if blocked || minors::sexualizes_minors(&title, &listed_genres) {
                block_series(core, &tx, &extension.id, source_id, &result.id)?;
                continue;
            }
            let (id, classification) = upsert_series(
                core,
                &tx,
                &NewSeries {
                    extension_id: &extension.id,
                    source_id,
                    remote_id: &result.id,
                    title: &title,
                    cover_url: safe_cover(core, extension, result.cover_url.as_deref()),
                    summary: clean(result.summary.as_deref(), MAX_TEXT_CHARS),
                    author: clean(result.author.as_deref(), 300),
                    genres: genres_json(&listed_genres),
                    status: result.status.map(status_name),
                    language: Some(&source.language),
                    classification: (!extension.bridged || !listed_genres.is_empty()).then_some("known"),
                },
            )?;
            if classification == "pending" {
                to_check.push(ToCheck { remote_id: result.id.clone(), title });
            }
            ids.push(id);
        }
        tx.commit()?;
    }
    Ok(Registered { ids, to_check, has_more: page.has_more })
}

/// O que da página já pode aparecer. As que faltam conferir entram só em `pending`.
fn page_view(core: &Core, ids: Vec<i64>, has_more: bool) -> AppResult<BrowsePage> {
    let conn = core.db();
    let mut results = Vec::new();
    let mut order = Vec::new();
    let mut pending = Vec::new();
    // A lista nem sempre traz os gêneros: a obra bloqueada ao abrir os detalhes não volta para ela.
    let mut state = conn.prepare("SELECT o.classification FROM online_series o WHERE o.id = ?1")?;
    for id in ids {
        match state.query_row([id], |r| r.get::<_, String>(0)).optional()? {
            Some(classification) if classification == "pending" => pending.push(id),
            Some(_) => results.push(card(&conn, id)?),
            None => continue,
        }
        order.push(id);
    }
    Ok(BrowsePage { results, has_more, unverified: 0, order, pending })
}

/// A página inteira, só com o que pode aparecer e depois de conferir obra por obra.
fn checked_page(core: &Core, extension: &Installed, source_id: &str, source: &SourceRow, page: Registered, cancel: Option<&Cancel>) -> AppResult<BrowsePage> {
    let failure = check_series(core, extension, source_id, source, &page.to_check, cancel);
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(AppError::user("extension_cancelled", "Operação cancelada."));
    }
    let mut view = page_view(core, page.ids, page.has_more)?;
    view.unverified = view.pending.len();
    // Nada para mostrar, ou um site pedindo uma verificação que a pessoa precisa saber que existe.
    match failure {
        Some(error) if view.results.is_empty() || error.code() == "source_protected" => Err(error),
        _ => Ok(view),
    }
}

fn kind_filter(kind: Option<&str>) -> Vec<Filter> {
    kind.map(|value| Filter { name: "kind".into(), value: value.into() }).into_iter().collect()
}

/// Uma página de uma fonte do Mihon. Antes, as obras que ainda têm o número antigo ganham o endereço, para não aparecerem
/// em dobro.
fn browse_bridge(core: &Core, source_id: &str, kind: Browse, page: u32, cancel: Option<&Cancel>) -> AppResult<(SearchPage, HashMap<String, Vec<String>>)> {
    if let Err(e) = identity::settle(core) {
        log::warn!("identificação: conversão adiada: {e}");
    }
    suwayomi::browse(core, source_id, kind, page, cancel)
}

/// Pede a página à fonte e a grava, sem conferir obra por obra.
fn fetch_page(core: &Core, extension: &Installed, source: &SourceRow, source_id: &str, listing: Listing, page: u32, kind: Option<&str>, cancel: Option<&Cancel>) -> AppResult<Registered> {
    let (found, genres) = if extension.bridged {
        let browse = || match listing {
            Listing::Popular => Browse::Popular,
            Listing::Latest => Browse::Latest,
            Listing::Search(query) => Browse::Search(query.trim()),
        };
        failure::retrying(cancel, || browse_bridge(core, source_id, browse(), page, cancel))?
    } else {
        let (engine, kinds) = (core.engine()?, kind_filter(kind));
        let found = match listing {
            Listing::Popular => engine.popular(extension, cancel, source_id, page, &kinds)?,
            Listing::Latest => engine.latest(extension, cancel, source_id, page, &kinds)?,
            Listing::Search(query) => engine.search(extension, cancel, source_id, query.trim(), page, &kinds)?,
        };
        (found, HashMap::new())
    };
    register_page(core, extension, source_id, source, found, &genres)
}

fn listing_source(core: &Core, extension_id: &str, source_id: &str, listing: Listing) -> AppResult<(Installed, SourceRow)> {
    let (extension, source) = usable(core, extension_id, source_id)?;
    match listing {
        Listing::Latest if !source.supports_latest => Err(AppError::user("source_unsupported", "Esta fonte não informa atualizações recentes.")),
        Listing::Search(_) if !source.supports_search => Err(AppError::user("source_unsupported", "Esta fonte não oferece pesquisa.")),
        _ => Ok((extension, source)),
    }
}

/// Uma página da fonte assim que ela responde, para a tela mostrar aos poucos: o que falta conferir vem em `pending`, e a
/// tela pede cada obra com `check_one`.
pub fn browse(core: &Core, extension_id: &str, source_id: &str, listing: Listing, page: u32, kind: Option<&str>, cancel: Option<&Cancel>) -> AppResult<BrowsePage> {
    let (extension, source) = listing_source(core, extension_id, source_id, listing)?;
    let found = fetch_page(core, &extension, &source, source_id, listing, page, kind, cancel)?;
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(AppError::user("extension_cancelled", "Operação cancelada."));
    }
    page_view(core, found.ids, found.has_more)
}

/// A mesma página, só depois de conferir todas as obras dela.
fn browse_checked(core: &Core, extension_id: &str, source_id: &str, listing: Listing, page: u32, kind: Option<&str>, cancel: Option<&Cancel>) -> AppResult<BrowsePage> {
    let (extension, source) = listing_source(core, extension_id, source_id, listing)?;
    let found = fetch_page(core, &extension, &source, source_id, listing, page, kind, cancel)?;
    checked_page(core, &extension, source_id, &source, found, cancel)
}

pub fn popular(core: &Core, extension_id: &str, source_id: &str, page: u32, kind: Option<&str>, cancel: Option<&Cancel>) -> AppResult<BrowsePage> {
    browse_checked(core, extension_id, source_id, Listing::Popular, page, kind, cancel)
}

pub fn latest(core: &Core, extension_id: &str, source_id: &str, page: u32, kind: Option<&str>, cancel: Option<&Cancel>) -> AppResult<BrowsePage> {
    browse_checked(core, extension_id, source_id, Listing::Latest, page, kind, cancel)
}

pub fn search(core: &Core, extension_id: &str, source_id: &str, query: &str, page: u32, kind: Option<&str>, cancel: Option<&Cancel>) -> AppResult<BrowsePage> {
    browse_checked(core, extension_id, source_id, Listing::Search(query), page, kind, cancel)
}

/// Confere uma obra que a lista deixou em `pending`. `None`: ela não pode aparecer (ou não está mais registrada).
/// Dá a vez a quem está abrindo uma obra ou um capítulo da mesma fonte.
pub fn check_one(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<Option<SeriesCard>> {
    let shown = |conn: &Connection| -> AppResult<Option<(String, SeriesCard)>> {
        let state: Option<String> = conn.query_row("SELECT classification FROM online_series WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        state.map(|state| Ok((state, card(conn, id)?))).transpose()
    };
    let Some((state, series)) = shown(&core.db())? else { return Ok(None) };
    if state != "pending" {
        return Ok(Some(series));
    }
    let (extension, source) = usable(core, &series.extension_id, &series.source_id)?;
    core.foreground.yield_to_person(&series.source_id, cancel);
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(AppError::user("extension_cancelled", "Operação cancelada."));
    }
    let details = suwayomi::details(core, &series.remote_id, cancel)?;
    let conn = core.db();
    store_details(core, &conn, &SeriesPlace { extension: &extension, source_id: &series.source_id, source: &source, remote_id: &series.remote_id }, &series.title, &details)?;
    Ok(shown(&conn)?.filter(|(state, _)| state != "pending").map(|(_, series)| series))
}

/// As obras de uma lista guardada pela tela, para ela aparecer na hora na próxima abertura do app. As que sumiram ou
/// ainda não foram conferidas ficam de fora.
pub fn known_cards(conn: &Connection, ids: &[i64]) -> AppResult<Vec<SeriesCard>> {
    let mut known = conn.prepare("SELECT EXISTS (SELECT 1 FROM online_series WHERE id = ?1 AND classification <> 'pending')")?;
    let mut cards = Vec::new();
    for id in ids.iter().take(MAX_RESULTS) {
        if known.query_row([id], |r| r.get(0))? {
            cards.push(card(conn, *id)?);
        }
    }
    Ok(cards)
}

// ---------------------------------------------------------------------------
// Detalhes e capítulos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterProgress {
    pub page_index: i64,
    pub page_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDownload {
    pub id: i64,
    pub status: String,
    pub pages_done: i64,
    pub pages_total: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterView {
    pub id: i64,
    pub remote_id: String,
    pub title: String,
    pub number: Option<String>,
    pub published_at: Option<i64>,
    pub order: i64,
    /// `available`, `downloaded` (o arquivo existe) ou `offline` (na biblioteca).
    pub state: String,
    pub comic_id: Option<i64>,
    pub progress: Option<ChapterProgress>,
    pub download: Option<ChapterDownload>,
    /// `unread`, `reading` (sessão ativa no leitor), `in_progress` ou `read`.
    pub read_state: ReadState,
    /// Chegou depois da primeira sincronização e ainda não foi aberto nem marcado como lido. Independe do estado de leitura.
    pub is_new: bool,
    pub first_seen_at: Option<i64>,
    pub completed_at: Option<i64>,
    /// Grupo de tradução, quando a fonte informa.
    pub group: Option<String>,
    /// De um grupo escondido nesta obra: fica fora da lista, das contagens e do próximo capítulo.
    pub hidden: bool,
}

/// Um grupo de tradução da obra. `name` vazio é "sem grupo".
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupView {
    pub name: String,
    pub chapters: usize,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesView {
    #[serde(flatten)]
    pub series: SeriesCard,
    pub chapters: Vec<ChapterView>,
    /// Grupos de tradução, só quando a obra tem mais de um (ou algum escondido).
    pub groups: Vec<GroupView>,
    #[serde(flatten)]
    pub reading: SeriesReading,
    /// A fonte não respondeu: o que aparece é o último conhecido.
    pub source_error: Option<String>,
    /// O motivo foi uma verificação anti-robô, que a pessoa pode passar no site.
    pub source_protected: bool,
    /// O código e o status da falha, para a telemetria.
    #[serde(skip)]
    pub failure: Option<(&'static str, u16)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesResume {
    pub chapter_id: i64,
    pub title: String,
    pub progress: Option<ChapterProgress>,
    /// O estado do capítulo onde a leitura continua, para a biblioteca dizer "Capítulo 42 · Em andamento".
    pub state: ReadState,
}

/// Até onde a pessoa leu e onde a obra está guardada, igual na página da obra e na biblioteca.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesReading {
    /// `unread`, `reading` ou `completed`, como nas HQs. `status`, na obra, é a situação da publicação.
    pub read_status: &'static str,
    pub chapter_count: usize,
    pub chapters_read: usize,
    pub resume: Option<SeriesResume>,
    pub collections: Vec<i64>,
}

/// Onde a leitura continua: no capítulo mais adiantado já iniciado ou, se ele terminou, no seguinte ainda não lido.
/// Terminados todos, ler de novo começa do primeiro. `chapters` vem na ordem de leitura.
fn reading_of(conn: &Connection, id: i64, chapters: &[ChapterView]) -> AppResult<SeriesReading> {
    let chapters: Vec<ChapterView> = chapters.iter().filter(|chapter| !chapter.hidden).cloned().collect();
    let chapters = chapters.as_slice();
    let read = |chapter: &ChapterView| chapter.completed_at.is_some();
    let touched = |chapter: &ChapterView| read(chapter) || matches!(chapter.read_state, ReadState::Reading | ReadState::InProgress);
    let chapters_read = chapters.iter().filter(|chapter| read(chapter)).count();
    let reached = chapters.iter().rposition(touched);
    let resume = match reached {
        None => chapters.first(),
        Some(at) if !read(&chapters[at]) => chapters.get(at),
        Some(at) => chapters[at + 1..].iter().find(|chapter| !read(chapter)).or_else(|| chapters.iter().find(|chapter| !read(chapter))).or(chapters.first()),
    };
    let status = if chapters.is_empty() || reached.is_none() {
        "unread"
    } else if chapters_read == chapters.len() {
        "completed"
    } else {
        "reading"
    };
    let mut statement = conn.prepare("SELECT collection_id FROM series_collections WHERE series_id = ?1")?;
    let collections = statement.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(SeriesReading {
        read_status: status,
        chapter_count: chapters.len(),
        chapters_read,
        resume: resume.map(|chapter| SeriesResume {
            chapter_id: chapter.id,
            title: chapter.title.clone(),
            progress: chapter.progress.clone().filter(|_| matches!(chapter.read_state, ReadState::Reading | ReadState::InProgress)),
            state: chapter.read_state,
        }),
        collections,
    })
}

/// As colunas de um [`ChapterView`], na ordem que [`chapter_from_row`] lê. `?2` é o instante atual.
pub fn chapter_columns() -> String {
    format!(
        "c.id, c.remote_id, c.title, c.number, c.published_at, c.sort_order, c.file_path, c.comic_id, coalesce(p.page_index, q.page_index), coalesce(p.page_count, q.page_count),
         d.id, d.status, d.pages_done, d.pages_total, d.error,
         {active}, c.reading_started_at IS NOT NULL, c.completed_at, c.manual_unread, c.acknowledged_at IS NULL, c.first_seen_at,
         c.scanlator, {hidden}",
        active = reading::active_session_sql("?2"),
        hidden = HIDDEN_SQL
    )
}

/// As junções que [`chapter_columns`] usa, depois de `FROM online_chapters c`.
pub const CHAPTER_JOINS: &str = "LEFT JOIN reading_progress p ON p.comic_id = c.comic_id
         LEFT JOIN chapter_progress q ON q.chapter_id = c.id
         LEFT JOIN chapter_downloads d ON d.id = (SELECT max(x.id) FROM chapter_downloads x WHERE x.chapter_id = c.id)";

/// Quantas colunas [`chapter_columns`] ocupa: as seguintes ficam para quem chama.
pub const CHAPTER_COLUMN_COUNT: usize = 23;

pub fn chapter_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChapterView> {
    let completed_at: Option<i64> = r.get(17)?;
    let file_path: Option<String> = r.get(6)?;
    let comic_id: Option<i64> = r.get(7)?;
    let downloaded = file_path.as_deref().is_some_and(|path| std::path::Path::new(path).exists());
    let state = if comic_id.is_some() {
        "offline"
    } else if downloaded {
        "downloaded"
    } else {
        "available"
    };
    Ok(ChapterView {
        id: r.get(0)?,
        remote_id: r.get(1)?,
        title: r.get(2)?,
        number: r.get(3)?,
        published_at: r.get(4)?,
        order: r.get(5)?,
        state: state.into(),
        comic_id,
        progress: match (r.get::<_, Option<i64>>(8)?, r.get::<_, Option<i64>>(9)?) {
            (Some(page_index), Some(page_count)) => Some(ChapterProgress { page_index, page_count }),
            _ => None,
        },
        download: match r.get::<_, Option<i64>>(10)? {
            Some(id) => Some(ChapterDownload { id, status: r.get(11)?, pages_done: r.get(12)?, pages_total: r.get(13)?, error: r.get(14)? }),
            None => None,
        },
        read_state: reading::derive_state(r.get(15)?, r.get(16)?, completed_at.is_some(), r.get::<_, i64>(18)? != 0),
        is_new: r.get(19)?,
        first_seen_at: r.get(20)?,
        completed_at,
        group: r.get(21)?,
        hidden: r.get(22)?,
    })
}

pub fn chapters_of(conn: &Connection, series_id: i64) -> AppResult<Vec<ChapterView>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {columns} FROM online_chapters c {CHAPTER_JOINS} WHERE c.series_id = ?1 ORDER BY c.sort_order, c.id",
        columns = chapter_columns()
    ))?;
    let rows = statement.query_map(params![series_id, now_ms()], chapter_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Os grupos da obra, na ordem em que aparecem primeiro. Vazio quando há um grupo só e nada escondido.
pub fn groups_of(conn: &Connection, series_id: i64, chapters: &[ChapterView]) -> AppResult<Vec<GroupView>> {
    let mut groups: Vec<GroupView> = Vec::new();
    for chapter in chapters {
        let name = chapter.group.clone().unwrap_or_default();
        match groups.iter_mut().find(|g| g.name == name) {
            Some(group) => group.chapters += 1,
            None => groups.push(GroupView { name, chapters: 1, hidden: chapter.hidden }),
        }
    }
    let mut statement = conn.prepare("SELECT name FROM series_hidden_groups WHERE series_id = ?1 ORDER BY name")?;
    let hidden: Vec<String> = statement.query_map([series_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    // Um grupo escondido que sumiu da fonte continua na lista, para poder ser mostrado de novo.
    for name in hidden {
        if !groups.iter().any(|g| g.name == name) {
            groups.push(GroupView { name, chapters: 0, hidden: true });
        }
    }
    if groups.len() < 2 && !groups.iter().any(|g| g.hidden) {
        groups.clear();
    }
    Ok(groups)
}

/// Esconde os grupos escolhidos na obra e mostra os outros. Nada é apagado: progresso, estados e downloads ficam.
/// Pelo menos um grupo com capítulos precisa continuar à vista.
pub fn set_hidden_groups(conn: &mut Connection, series_id: i64, hidden: &[String]) -> AppResult<()> {
    let chapters = chapters_of(conn, series_id)?;
    let mut names: Vec<String> = hidden.iter().map(|name| name.trim().chars().take(MAX_GROUP_CHARS).collect::<String>()).collect();
    names.sort();
    names.dedup();
    let visible = chapters.iter().any(|chapter| !names.contains(&chapter.group.clone().unwrap_or_default()));
    if !chapters.is_empty() && !visible {
        return Err(AppError::user("invalid", "Deixe pelo menos um grupo à vista."));
    }
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM series_hidden_groups WHERE series_id = ?1", [series_id])?;
    for name in &names {
        tx.execute("INSERT INTO series_hidden_groups (series_id, name) VALUES (?1, ?2)", params![series_id, name])?;
    }
    tx.commit()?;
    Ok(())
}

/// O capítulo só some do registro se ninguém depende dele localmente: arquivo, biblioteca ou histórico de leitura.
///
/// Novidade: um capítulo é novo quando aparece pela primeira vez numa obra acompanhada que já tinha sido sincronizada.
/// A primeira sincronização é o ponto de referência e nunca marca o histórico como novo; obras não acompanhadas não
/// geram novidades. O capítulo que já existia mantém `first_seen_at`, `acknowledged_at` e o estado de leitura.
/// Devolve os ids dos capítulos que acabaram de ser marcados como novos (para quem quiser avisar a pessoa).
pub fn store_chapters(conn: &mut Connection, series_id: i64, chapters: &[SourceChapter]) -> AppResult<Vec<i64>> {
    let tx = conn.transaction()?;
    let now = now_ms();
    let flags_new: bool = tx.query_row(
        "SELECT following = 1 AND EXISTS (SELECT 1 FROM online_chapters c WHERE c.series_id = o.id) FROM online_series o WHERE o.id = ?1",
        [series_id],
        |r| r.get(0),
    )?;
    let acknowledged = if flags_new { None } else { Some(now) };
    let mut seen = HashSet::new();
    let mut fresh = Vec::new();
    let mut newest: Option<i64> = None;
    for SourceChapter { chapter, group } in chapters.iter().take(MAX_CHAPTERS) {
        if chapter.id.is_empty() || chapter.id.len() > MAX_REMOTE_ID_BYTES || !seen.insert(chapter.id.as_str()) {
            continue;
        }
        let Some(title) = clean(Some(&chapter.title), MAX_TITLE_CHARS) else { continue };
        newest = newest.max(chapter.published_at);
        let known: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM online_chapters WHERE series_id = ?1 AND remote_id = ?2)", params![series_id, chapter.id], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO online_chapters (series_id, remote_id, title, number, published_at, sort_order, first_seen_at, acknowledged_at, scanlator) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (series_id, remote_id) DO UPDATE SET title = excluded.title, number = excluded.number, published_at = excluded.published_at, sort_order = excluded.sort_order, scanlator = excluded.scanlator",
            params![series_id, chapter.id, title, clean(chapter.number.as_deref(), 40), chapter.published_at, chapter.order, now, acknowledged, clean(group.as_deref(), MAX_GROUP_CHARS)],
        )?;
        if flags_new && !known {
            fresh.push(tx.last_insert_rowid());
        }
    }
    let existing: Vec<(i64, String)> = {
        let mut statement = tx.prepare(
            "SELECT id, remote_id FROM online_chapters WHERE series_id = ?1 AND comic_id IS NULL AND file_path IS NULL AND reading_started_at IS NULL AND completed_at IS NULL",
        )?;
        let rows = statement.query_map([series_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (id, remote) in existing {
        if !seen.contains(remote.as_str()) {
            tx.execute("DELETE FROM online_chapters WHERE id = ?1", [id])?;
        }
    }
    tx.execute("UPDATE online_series SET last_checked_at = ?2, last_update_at = coalesce(?3, last_update_at), updated_at = ?2 WHERE id = ?1", params![series_id, now, newest])?;
    // O estado que outro aparelho deixou na nuvem para estes capítulos. Uma falha aqui não impede a lista de entrar.
    if let Err(e) = crate::sync::chapters_listed(&tx, series_id) {
        log::warn!("sincronização: estado dos capítulos não aplicado: {e}");
    }
    tx.commit()?;
    Ok(fresh)
}

/// O que há registrado, sem consultar a fonte. Funciona sem internet e depois de remover a extensão.
pub fn stored_series(conn: &Connection, id: i64) -> AppResult<SeriesView> {
    let chapters = chapters_of(conn, id)?;
    Ok(SeriesView { series: card(conn, id)?, reading: reading_of(conn, id, &chapters)?, groups: groups_of(conn, id, &chapters)?, chapters, source_error: None, source_protected: false, failure: None })
}

pub fn remove_if_unused(core: &Core, conn: &Connection, id: i64) -> AppResult<()> {
    let removed = conn.execute(
        "DELETE FROM online_series WHERE id = ?1 AND following = 0 AND favorite = 0 AND NOT EXISTS (SELECT 1 FROM series_collections x WHERE x.series_id = ?1) AND NOT EXISTS (SELECT 1 FROM online_chapters c WHERE c.series_id = ?1 AND (c.comic_id IS NOT NULL OR c.file_path IS NOT NULL OR c.reading_started_at IS NOT NULL OR c.completed_at IS NOT NULL OR EXISTS (SELECT 1 FROM chapter_progress q WHERE q.chapter_id = c.id)))",
        [id],
    )?;
    if removed > 0 {
        let _ = std::fs::remove_file(cover_cache_file(core, id));
    }
    Ok(())
}

/// A obra que a pessoa abriu: passa na frente do que roda em segundo plano na mesma fonte, e uma falha passageira ganha
/// outra tentativa.
pub fn open_series_now(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<SeriesView> {
    let source_id = card(&core.db(), id)?.source_id;
    let _front = core.foreground.enter(&source_id);
    refresh_series(core, id, cancel, true)
}

/// Atualiza detalhes e capítulos. Se a fonte falhar, mostra o último conhecido e diz o motivo.
pub fn open_series(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<SeriesView> {
    refresh_series(core, id, cancel, false)
}

fn refresh_series(core: &Core, id: i64, cancel: Option<&Cancel>, retry: bool) -> AppResult<SeriesView> {
    let mut series = card(&core.db(), id)?;
    let remote = (|| -> AppResult<_> {
        let (extension, source) = usable(core, &series.extension_id, &series.source_id)?;
        if extension.bridged {
            identity::ensure(core, id, cancel)?;
            series = card(&core.db(), id)?;
        }
        let (details, bridged_chapters) = if extension.bridged {
            let ask = || suwayomi::series(core, &series.remote_id, cancel);
            let (details, chapters) = if retry { failure::retrying(cancel, ask)? } else { ask()? };
            (details, Some(chapters))
        } else {
            (core.engine()?.details(&extension, cancel, &series.source_id, &series.remote_id)?, None)
        };
        let genres = clean_names(&details.genres);
        if minors::sexualizes_minors(&details_title(&details, &series.title), &genres) {
            return Err(AppError::user("series_blocked", "Esta obra não está disponível no Prancha."));
        }
        store_details(core, &core.db(), &SeriesPlace { extension: &extension, source_id: &series.source_id, source: &source, remote_id: &series.remote_id }, &series.title, &details)?;
        let chapters: Vec<SourceChapter> = match bridged_chapters {
            Some(chapters) => chapters,
            None => core.engine()?.chapters(&extension, cancel, &series.source_id, &series.remote_id)?.into_iter().map(SourceChapter::from).collect(),
        };
        Ok(chapters)
    })();
    match remote {
        Ok(chapters) => {
            let mut conn = core.db();
            let fresh = store_chapters(&mut conn, id, &chapters)?;
            // Só os capítulos marcados como novos nesta sincronização; a notificação deduplica pelo id remoto.
            match notifications::chapters_discovered(&conn, id, &fresh) {
                Ok(Some(notice)) => {
                    notifications::publish_with(core, &conn, &notice);
                }
                Ok(None) => {}
                Err(e) => log::warn!("aviso de capítulos novos não gravado: {e}"),
            }
            stored_series(&conn, id)
        }
        Err(error) if error.code() == "extension_cancelled" => Err(error),
        Err(error) if error.code() == "series_blocked" => {
            block_series(core, &core.db(), &series.extension_id, &series.source_id, &series.remote_id)?;
            Err(error)
        }
        Err(error) => {
            let mut view = stored_series(&core.db(), id)?;
            view.source_error = Some(error.to_string());
            view.source_protected = error.code() == "source_protected";
            view.failure = Some((error.code(), error.http_status()));
            Ok(view)
        }
    }
}

/// A página que a pessoa estava tentando abrir, para a verificação começar por ela.
pub fn site_to_verify(core: &Core, chapter_id: Option<i64>, series_id: Option<i64>, source_id: Option<String>) -> AppResult<String> {
    if let Some(id) = chapter_id {
        let chapter = addressed_chapter(core, id, None)?;
        return suwayomi::site_address(core, &chapter.source_id, Some(&chapter.series_remote), Some(&chapter.remote_id));
    }
    if let Some(id) = series_id {
        // Sem achar a obra na fonte, a verificação começa pela página inicial do site.
        if let Err(e) = identity::ensure(core, id, None) {
            log::warn!("identificação: obra {id} sem endereço: {e}");
        }
        let series = card(&core.db(), id)?;
        return suwayomi::site_address(core, &series.source_id, Some(&series.remote_id), None);
    }
    let source = source_id.ok_or_else(|| AppError::user("source_not_found", "Esta fonte não está disponível."))?;
    suwayomi::site_address(core, &source, None, None)
}

// ---------------------------------------------------------------------------
// Leitura online
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterSession {
    pub id: i64,
    pub series_id: i64,
    pub series_title: String,
    pub title: String,
    pub page_count: i64,
    pub start: Progress,
    pub previous_id: Option<i64>,
    pub next_id: Option<i64>,
    /// Números deste capítulo e do próximo, para avisar de capítulos faltando entre os dois (M13).
    pub number: Option<String>,
    pub next_number: Option<String>,
    /// Só com o arquivo no disco: é o que a Leitura Guiada precisa.
    pub comic_id: Option<i64>,
    pub genres: Vec<String>,
    pub reader_mode: Option<String>,
    pub reader_direction: Option<String>,
}

struct ChapterRow {
    series_id: i64,
    title: String,
    remote_id: String,
    series_remote: String,
    comic_id: Option<i64>,
    extension_id: String,
    source_id: String,
    series_title: String,
    genres: String,
    reader_mode: Option<String>,
    reader_direction: Option<String>,
}

fn chapter_row(conn: &Connection, id: i64) -> AppResult<ChapterRow> {
    conn.query_row(
        "SELECT c.series_id, c.title, c.remote_id, c.comic_id, o.extension_id, o.source_id, o.title, o.genres, o.reader_mode, o.reader_direction, o.remote_id
         FROM online_chapters c JOIN online_series o ON o.id = c.series_id WHERE c.id = ?1",
        [id],
        |r| Ok(ChapterRow { series_id: r.get(0)?, title: r.get(1)?, remote_id: r.get(2)?, comic_id: r.get(3)?, extension_id: r.get(4)?, source_id: r.get(5)?, series_title: r.get(6)?, genres: r.get(7)?, reader_mode: r.get(8)?, reader_direction: r.get(9)?, series_remote: r.get(10)? }),
    )
    .optional()?
    .ok_or_else(|| AppError::user("chapter_not_found", "Este capítulo não está mais registrado."))
}

/// O capítulo com o endereço dele na fonte, trocando antes o número antigo do Mihon se ele ainda estiver lá.
fn addressed_chapter(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<ChapterRow> {
    let chapter = chapter_row(&core.db(), id)?;
    if !identity::is_numbered(&core.db(), chapter.series_id)? {
        return Ok(chapter);
    }
    identity::ensure(core, chapter.series_id, cancel)?;
    chapter_row(&core.db(), id)
}

/// O arquivo do capítulo, se ele está na biblioteca e continua no disco.
fn local_file(conn: &Connection, comic_id: Option<i64>) -> Option<ComicFileInfo> {
    let info = library::file_info(conn, comic_id?).ok()?;
    Path::new(&info.path).exists().then_some(info)
}

fn fetch_pages(core: &Core, id: i64, chapter: &ChapterRow, extension: &Installed, cancel: Option<&Cancel>) -> AppResult<Arc<Vec<Page>>> {
    let pages = if extension.bridged { suwayomi::pages(core, &chapter.series_remote, &chapter.remote_id, cancel)? } else { core.engine()?.pages(extension, cancel, &chapter.source_id, &chapter.remote_id)? };
    let pages = Arc::new(downloads::ordered_pages(pages)?);
    core.chapter_pages.put(id, pages.clone());
    core.page_cache.put_page_count(&cache_slot(core, chapter), pages.len());
    Ok(pages)
}

/// Onde as páginas deste capítulo ficam no cache em disco.
fn cache_slot(core: &Core, chapter: &ChapterRow) -> ChapterSlot {
    core.page_cache.slot(&chapter.extension_id, &chapter.source_id, &chapter.series_remote, &chapter.remote_id)
}

/// Anterior e próximo na ordem de leitura, que não muda com a ordenação escolhida na tela.
/// Capítulos de grupos escondidos ficam de fora, a não ser o próprio capítulo aberto.
pub fn neighbors(conn: &Connection, series_id: i64, id: i64) -> AppResult<(Option<i64>, Option<i64>)> {
    let mut statement = conn.prepare(&format!("SELECT c.id FROM online_chapters c WHERE c.series_id = ?1 AND (c.id = ?2 OR NOT {HIDDEN_SQL}) ORDER BY c.sort_order, c.id"))?;
    let ids: Vec<i64> = statement.query_map(params![series_id, id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let Some(position) = ids.iter().position(|chapter| *chapter == id) else { return Ok((None, None)) };
    Ok((position.checked_sub(1).map(|p| ids[p]), ids.get(position + 1).copied()))
}

/// Prepara a leitura: consulta as páginas na fonte, a não ser que o capítulo esteja baixado.
pub fn open_chapter(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<ChapterSession> {
    let mut chapter = chapter_row(&core.db(), id)?;
    let local = local_file(&core.db(), chapter.comic_id);
    let (page_count, start, comic_id) = match local {
        Some(info) => {
            let count = core.pages.listing(&info)?.pages.len() as i64;
            let conn = core.db();
            // Quem leu online e baixou depois continua de onde estava.
            conn.execute(
                "INSERT OR IGNORE INTO reading_progress (comic_id, page_index, page_count, scroll_ratio, updated_at) SELECT ?2, page_index, page_count, scroll_ratio, updated_at FROM chapter_progress WHERE chapter_id = ?1",
                params![id, info.id],
            )?;
            (count, library::mark_opened(&conn, info.id, count.max(1))?, Some(info.id))
        }
        None => {
            let (extension, _) = usable(core, &chapter.extension_id, &chapter.source_id)?;
            chapter = addressed_chapter(core, id, cancel)?;
            let _front = core.foreground.enter(&chapter.source_id);
            // Lido há menos de 24 h: o número de páginas já é conhecido, e as páginas vêm do cache.
            let count = match core.page_cache.page_count(&cache_slot(core, &chapter)) {
                Some(count) => count as i64,
                None => failure::retrying(cancel, || fetch_pages(core, id, &chapter, &extension, cancel))?.len() as i64,
            };
            let stored: Option<(i64, f64, i64)> = core.db().query_row("SELECT page_index, scroll_ratio, updated_at FROM chapter_progress WHERE chapter_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            // Como na biblioteca, um capítulo concluído recomeça ao reler. Um não concluído volta exatamente onde parou.
            let completed: bool = core.db().query_row("SELECT completed_at IS NOT NULL FROM online_chapters WHERE id = ?1", [id], |r| r.get(0))?;
            let start = match stored {
                Some((page, ratio, updated_at)) if page < count && !(completed && page >= count - 1) => Progress { page_index: page, page_count: count, scroll_ratio: ratio, updated_at },
                _ => Progress { page_index: 0, page_count: count, scroll_ratio: 0.0, updated_at: now_ms() },
            };
            // A página onde a leitura começa passa na frente das vizinhas (M08).
            core.page_gate.set_focus(id, start.page_index.max(0) as usize);
            (count, start, None)
        }
    };
    let (previous_id, next_id) = neighbors(&core.db(), chapter.series_id, id)?;
    let number_of = |chapter: i64| -> AppResult<Option<String>> {
        Ok(core.db().query_row("SELECT number FROM online_chapters WHERE id = ?1", [chapter], |r| r.get(0)).optional()?.flatten())
    };
    let number = number_of(id)?;
    let next_number = match next_id {
        Some(next) => number_of(next)?,
        None => None,
    };
    Ok(ChapterSession {
        number,
        next_number,
        id,
        series_id: chapter.series_id,
        series_title: chapter.series_title,
        title: chapter.title,
        page_count,
        start,
        previous_id,
        next_id,
        comic_id,
        genres: serde_json::from_str(&chapter.genres).unwrap_or_default(),
        reader_mode: chapter.reader_mode,
        reader_direction: chapter.reader_direction,
    })
}

/// A página de um capítulo só se ela já está no aparelho: do arquivo baixado ou do cache, mesmo vencida. Nunca vai à fonte.
pub fn kept_page(conn: &Connection, pages: &crate::pages::PageService, cache: &crate::extensions::page_cache::PageCache, id: i64, index: usize) -> AppResult<Option<Vec<u8>>> {
    let chapter = chapter_row(conn, id)?;
    if let Some(info) = local_file(conn, chapter.comic_id) {
        return Ok(Some(pages.read_page(&info, index)?.0));
    }
    let slot = cache.slot(&chapter.extension_id, &chapter.source_id, &chapter.series_remote, &chapter.remote_id);
    Ok(cache.page(&slot, index, true).map(|(bytes, _)| bytes))
}

/// Uma página, do arquivo se o capítulo estiver baixado, do cache em disco se foi lida há menos de 24 h,
/// e da fonte se não. A que vem da fonte fica gravada no cache (ver page_cache.rs).
pub fn chapter_page(core: &Core, id: i64, index: usize) -> AppResult<(Vec<u8>, &'static str)> {
    let chapter = chapter_row(&core.db(), id)?;
    let local = local_file(&core.db(), chapter.comic_id);
    if let Some(info) = local {
        return Ok(core.pages.read_page(&info, index)?);
    }
    let (extension, source) = usable(core, &chapter.extension_id, &chapter.source_id)?;
    let chapter = addressed_chapter(core, id, None)?;
    let slot = cache_slot(core, &chapter);
    if let Some((bytes, kind)) = core.page_cache.page(&slot, index, false) {
        return Ok((bytes, mime_of(kind)));
    }
    let fetched = (|| {
        let pages = match core.chapter_pages.get(id) {
            Some(pages) => pages,
            None => fetch_pages(core, id, &chapter, &extension, None)?,
        };
        let page = pages.get(index).ok_or_else(|| AppError::user("page_not_found", "Esta página não existe."))?;
        let _permit = core.page_gate.enter(id, index)?;
        downloads::wait_turn(core, &format!("{}/{}", chapter.extension_id, chapter.source_id), source.min_interval_ms, &Cancel::default())?;
        downloads::fetch_page(core, &extension, page, index, None).inspect_err(|_| {
            // Endereços de página podem expirar: a próxima tentativa pede a lista de novo.
            core.chapter_pages.forget(id);
        })
    })();
    let (bytes, kind) = match fetched {
        Ok((bytes, kind)) => {
            core.page_cache.put_page(&slot, index, &bytes, kind);
            (bytes, kind)
        }
        // Sem a fonte, a cópia vencida ainda serve: a página de uma posição não costuma mudar.
        Err(e) => core.page_cache.page(&slot, index, true).ok_or(e)?,
    };
    Ok((bytes, mime_of(kind)))
}

fn mime_of(kind: &str) -> &'static str {
    match kind {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        _ => "image/jpeg",
    }
}

/// O leitor avisa a página que está na tela: ela e as seguintes passam na frente na fila da fonte.
pub fn focus_page(core: &Core, id: i64, index: usize) {
    core.page_gate.set_focus(id, index);
}

pub fn save_chapter_progress(conn: &Connection, id: i64, page_index: i64, page_count: i64, scroll_ratio: f64) -> AppResult<()> {
    if page_count <= 0 {
        return Err(AppError::user("invalid", "Número de páginas inválido."));
    }
    // Gravar a posição também mantém viva a sessão de leitura, se houver uma. Não inicia nem conclui nada.
    if let Some(comic) = chapter_row(conn, id)?.comic_id {
        library::save_progress(conn, comic, page_index, page_count, scroll_ratio)?;
        reading::touch(conn, id)?;
        return Ok(());
    }
    let scroll_ratio = if scroll_ratio.is_finite() { scroll_ratio.clamp(0.0, 1.0) } else { 0.0 };
    conn.execute(
        "INSERT INTO chapter_progress (chapter_id, page_index, page_count, scroll_ratio, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (chapter_id) DO UPDATE SET page_index = ?2, page_count = ?3, scroll_ratio = ?4, updated_at = ?5",
        params![id, page_index.clamp(0, page_count - 1), page_count, scroll_ratio, now_ms()],
    )?;
    reading::touch(conn, id)?;
    Ok(())
}

pub fn reset_chapter_progress(conn: &Connection, id: i64) -> AppResult<()> {
    match chapter_row(conn, id)?.comic_id {
        Some(comic) => library::reset_progress(conn, comic),
        None => {
            conn.execute("DELETE FROM chapter_progress WHERE chapter_id = ?1", [id])?;
            Ok(())
        }
    }
}

pub fn set_reader_mode(conn: &Connection, series_id: i64, mode: &str) -> AppResult<()> {
    if !library::READER_MODES.contains(&mode) {
        return Err(AppError::user("bad_request", "Modo de leitura inválido."));
    }
    conn.execute("UPDATE online_series SET reader_mode = ?2 WHERE id = ?1", params![series_id, mode])?;
    Ok(())
}

/// A direção desta obra, para todos os capítulos dela.
pub fn set_reader_direction(conn: &Connection, series_id: i64, direction: &str) -> AppResult<()> {
    if !library::READER_DIRECTIONS.contains(&direction) {
        return Err(AppError::user("bad_request", "Direção de leitura inválida."));
    }
    conn.execute("UPDATE online_series SET reader_direction = ?2 WHERE id = ?1", params![series_id, direction])?;
    Ok(())
}

/// O plugin foi removido: a fila para e o Java sai da memória. Nada é apagado, e instalar de novo traz tudo de volta.
pub fn stop_online(core: &Core) -> AppResult<()> {
    downloads::pause_all(core)?;
    suwayomi::stop(core);
    Ok(())
}

// ---------------------------------------------------------------------------
// Acompanhamento
// ---------------------------------------------------------------------------

pub fn set_following(conn: &Connection, id: i64, following: bool) -> AppResult<SeriesCard> {
    conn.execute("UPDATE online_series SET following = ?2 WHERE id = ?1", params![id, following])?;
    card(conn, id)
}

pub fn set_chapter_sort(conn: &Connection, id: i64, sort: &str) -> AppResult<SeriesCard> {
    if !matches!(sort, "asc" | "desc") {
        return Err(AppError::user("bad_request", "Ordenação inválida."));
    }
    conn.execute("UPDATE online_series SET chapter_sort = ?2 WHERE id = ?1", params![id, sort])?;
    card(conn, id)
}

pub fn list_following(conn: &Connection) -> AppResult<Vec<SeriesCard>> {
    let mut statement = conn.prepare(&format!("{CARD_SELECT} WHERE o.following = 1 ORDER BY o.title COLLATE NATSORT"))?;
    let rows = statement.query_map([], card_from_row)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Só as obras acompanhadas participam da busca por capítulos novos. Uma fonte que falha não impede as outras,
/// e o que já estava registrado (estados, novidades) não muda por causa dela.
pub fn refresh_following(core: &Core, cancel: Option<&Cancel>) -> AppResult<Vec<SeriesCard>> {
    let never = Cancel::default();
    let works = following_to_check(&core.db(), i64::MAX)?;
    let outcome = check_works(core, works, &FOLLOWING_PACE, cancel.unwrap_or(&never), |_| true);
    warn_unchecked(core, outcome.failed.into_iter().map(|failed| failed.work).collect());
    list_following(&core.db())
}

/// O que a verificação em segundo plano (Android) deixou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowCheck {
    Done,
    /// Parte ficou para depois: o sistema interrompeu, ou a fonte falhou de um jeito que costuma passar.
    TryAgain,
}

/// A mesma verificação com o app fechado, em rodadas que o sistema marca e pode interromper. Uma obra consultada há
/// pouco não é consultada de novo, então a rodada seguinte continua de onde esta parou. Uma falha passageira só vira
/// aviso na última tentativa: antes disso, a resposta ainda pode chegar. O que foi interrompido nunca vira aviso, porque
/// a fonte não chegou a falhar.
pub fn check_following(core: &Core, cancel: &Cancel, last_attempt: bool) -> AppResult<FollowCheck> {
    if !online_enabled(&core.db()) {
        return Ok(FollowCheck::Done);
    }
    let works = following_to_check(&core.db(), now_ms() - LIBRARY_CHECK_FRESH_MS)?;
    let outcome = check_works(core, works, &FOLLOWING_PACE, cancel, |_| true);
    let interrupted = cancel.load(Ordering::Relaxed);
    let (waiting, failed): (Vec<_>, Vec<_>) = outcome.failed.into_iter().partition(|failed| failed.passing && (interrupted || !last_attempt));
    warn_unchecked(core, failed.into_iter().map(|failed| failed.work).collect());
    Ok(if interrupted || !waiting.is_empty() { FollowCheck::TryAgain } else { FollowCheck::Done })
}

fn warn_unchecked(core: &Core, failed: Vec<notifications::Unchecked>) {
    if let Some(notice) = notifications::sync_failed(&failed, now_ms()) {
        notifications::publish(core, &notice);
    }
}

/// As obras acompanhadas que não foram consultadas depois de `checked_before`, por fonte. As consultadas há mais tempo
/// vêm primeiro: se a verificação for interrompida, são elas que não podem ficar para trás de novo.
fn following_to_check(conn: &Connection, checked_before: i64) -> AppResult<Vec<(SourceKey, Vec<i64>)>> {
    let mut statement = conn.prepare(
        "SELECT id, extension_id, source_id FROM online_series
         WHERE following = 1 AND coalesce(last_checked_at, 0) < ?1
         ORDER BY coalesce(last_checked_at, 0), id",
    )?;
    let rows: Vec<(i64, SourceKey)> = statement.query_map([checked_before], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<_, _>>()?;
    Ok(by_source(rows))
}

/// Na abertura do app, quanto esperar antes de consultar as fontes: a abertura e a primeira tela vêm antes.
pub const LIBRARY_CHECK_DELAY: Duration = Duration::from_secs(10);
/// Uma obra consultada há pouco (na página dela ou numa abertura anterior) não é consultada de novo.
const LIBRARY_CHECK_FRESH_MS: i64 = 15 * 60 * 1000;
/// O ritmo de uma verificação. Dentro de cada fonte, é sempre uma obra de cada vez.
pub(crate) struct Pace {
    /// Fontes consultadas ao mesmo tempo.
    sources: usize,
    /// Intervalo mínimo entre duas obras da mesma fonte, mesmo quando ela não pede nenhum.
    interval_ms: u64,
    /// Numa falha passageira, pergunta mais uma vez antes de contar como falha.
    retry: bool,
}

/// A biblioteca inteira, sem ninguém esperando: sem pesar nos sites nem na máquina.
pub(crate) const LIBRARY_PACE: Pace = Pace { sources: 2, interval_ms: 1500, retry: false };
/// Só as acompanhadas, como no Mihon: cinco fontes ao mesmo tempo, no intervalo que cada uma pede. Com o app fechado, o
/// Android dá poucos minutos à verificação, e uma fonte lenta não pode gastar o tempo das outras.
const FOLLOWING_PACE: Pace = Pace { sources: 5, interval_ms: 0, retry: true };
/// As capas que vão chegando aparecem na biblioteca no máximo a cada poucos segundos.
const NEW_COVERS_EVERY: Duration = Duration::from_secs(4);

pub(crate) fn online_enabled(conn: &Connection) -> bool {
    library::get_setting(conn, "plugins.online").ok().flatten().and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Depois de a janela abrir, para não disputar a máquina com ela.
pub const WARM_UP_DELAY: Duration = Duration::from_secs(4);

/// Deixa as extensões do Mihon prontas logo depois da abertura do app, para quem lê online: no PC é o Java que inicia, no
/// Android são as extensões que carregam. Sem isso, a primeira tela online espera por elas.
pub fn warm_up(core: &Core) -> AppResult<()> {
    if !online_enabled(&core.db()) {
        return Ok(());
    }
    let extensions: HashSet<String> = available_sources(&core.db())?.into_iter().map(|source| source.extension_id).collect();
    let wanted = extensions.iter().any(|id| install::runnable(core, id).is_ok_and(|extension| extension.bridged));
    if wanted { suwayomi::warm(core) } else { Ok(()) }
}

/// As obras online da biblioteca que não foram consultadas há pouco, agrupadas por fonte. As acompanhadas vêm
/// primeiro, porque são as que avisam na central; depois, as consultadas há mais tempo.
fn library_to_check(conn: &Connection, checked_before: i64) -> AppResult<Vec<(SourceKey, Vec<i64>)>> {
    let mut statement = conn.prepare(&format!(
        "SELECT o.id, o.extension_id, o.source_id FROM online_series o
         WHERE {IN_LIBRARY} AND coalesce(o.last_checked_at, 0) < ?1
         ORDER BY o.following DESC, coalesce(o.last_checked_at, 0), o.id",
    ))?;
    let rows: Vec<(i64, SourceKey)> = statement.query_map([checked_before], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<_, _>>()?;
    Ok(by_source(rows))
}

/// A extensão e a fonte de uma obra.
pub type SourceKey = (String, String);

/// Agrupa as obras por fonte, na ordem em que vieram.
pub(crate) fn by_source(works: impl IntoIterator<Item = (i64, SourceKey)>) -> Vec<(SourceKey, Vec<i64>)> {
    let mut groups: Vec<(SourceKey, Vec<i64>)> = Vec::new();
    for (id, source) in works {
        match groups.iter_mut().find(|(known, _)| *known == source) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((source, vec![id])),
        }
    }
    groups
}

/// Consulta, em segundo plano, cada obra online da biblioteca, como se a página dela tivesse sido aberta: os capítulos
/// novos aparecem nos contadores e, nas obras acompanhadas, também na central. Uma fonte que falha seguidas vezes fica
/// para a próxima abertura, sem aviso: quem quiser saber usa "Verificar" em Explorar. Devolve quantas obras foram
/// consultadas.
pub fn check_library(core: &Core) -> AppResult<usize> {
    if !online_enabled(&core.db()) {
        return Ok(0);
    }
    // Antes de abrir cada obra: a biblioteca inteira ganha os endereços de uma vez, e a sincronização já pode levá-la.
    if let Err(e) = identity::settle(core) {
        log::warn!("identificação: conversão adiada: {e}");
    }
    let groups = library_to_check(&core.db(), now_ms() - LIBRARY_CHECK_FRESH_MS)?;
    Ok(check_works(core, groups, &LIBRARY_PACE, &Cancel::default(), |_| true).checked)
}

pub(crate) struct Checked {
    pub checked: usize,
    /// Fontes deixadas de lado depois de falharem seguidas vezes.
    pub gave_up: Vec<SourceKey>,
    /// As obras que ficaram sem resposta, com as que nem foram consultadas porque a fonte foi deixada de lado.
    pub failed: Vec<Failed>,
}

pub(crate) struct Failed {
    pub work: notifications::Unchecked,
    /// Costuma passar sozinha (ver `failure::is_passing`).
    pub passing: bool,
}

/// Consulta as obras na fonte, no ritmo pedido e uma de cada vez em cada fonte. `needed` é perguntado na vez de cada obra.
pub(crate) fn check_works(core: &Core, groups: Vec<(SourceKey, Vec<i64>)>, pace: &Pace, cancel: &Cancel, needed: impl Fn(i64) -> bool + Sync) -> Checked {
    let queue = Mutex::new(groups.into_iter());
    let checked = AtomicUsize::new(0);
    let gave_up = Mutex::new(Vec::new());
    let failed = Mutex::new(Vec::new());
    let worker = || loop {
        let next = queue.lock().unwrap_or_else(|e| e.into_inner()).next();
        let Some(((extension_id, source_id), ids)) = next else { return };
        let interval = source_row(&core.db(), &extension_id, &source_id).map(|row| row.min_interval_ms).unwrap_or(0).max(pace.interval_ms);
        let source = format!("{extension_id}/{source_id}");
        let mut failures = 0;
        let mut done = 0;
        let mut shown_at: Option<Instant> = None;
        for (at, &id) in ids.iter().enumerate() {
            if !needed(id) {
                continue;
            }
            // A leitura online foi desligada no meio: o resto fica para a próxima abertura.
            if !online_enabled(&core.db()) || downloads::wait_turn(core, &source, interval, cancel).is_err() {
                break;
            }
            core.foreground.yield_to_person(&source_id, Some(cancel));
            let had_cover = has_cover(core, id);
            let mut reason = None;
            match refresh_series(core, id, Some(cancel), pace.retry) {
                Ok(view) if view.source_error.is_none() => failures = 0,
                Ok(view) => {
                    // O id e não o título: o registro pode ir parar num relato de problema público.
                    log::warn!("verificação da biblioteca: {source} falhou na obra {id}: {}", view.source_error.as_deref().unwrap_or_default());
                    let (code, status) = view.failure.unwrap_or_default();
                    if !failure::is_of_one_work(code, status) {
                        failures += 1;
                    }
                    let passing = failure::is_passing(code, status);
                    let work = notifications::Unchecked { series_id: id, title: view.series.title, reason: view.source_error.unwrap_or_default() };
                    reason = Some((work.reason.clone(), passing));
                    failed.lock().unwrap_or_else(|e| e.into_inner()).push(Failed { work, passing });
                }
                // Interrompida no meio: a fonte não chegou a falhar.
                Err(error) if error.code() == "extension_cancelled" => break,
                Err(error) => {
                    log::warn!("verificação da biblioteca: {source}: {error}");
                    failures += 1;
                }
            }
            done += 1;
            // Uma capa que faltava aparece logo, sem esperar o resto da fonte.
            if !had_cover && has_cover(core, id) && shown_at.is_none_or(|at| at.elapsed() >= NEW_COVERS_EVERY) {
                shown_at = Some(Instant::now());
                (core.emit)(crate::import::EVENT_LIBRARY, serde_json::json!({}));
            }
            if failures >= MAX_CHECK_FAILURES {
                if let Some((reason, passing)) = reason {
                    let unasked = ids[at + 1..].iter().filter_map(|&id| card(&core.db(), id).ok());
                    let unasked: Vec<Failed> = unasked.map(|series| Failed { work: notifications::Unchecked { series_id: series.id, title: series.title, reason: reason.clone() }, passing }).collect();
                    failed.lock().unwrap_or_else(|e| e.into_inner()).extend(unasked);
                }
                gave_up.lock().unwrap_or_else(|e| e.into_inner()).push((extension_id, source_id));
                break;
            }
        }
        if done > 0 {
            checked.fetch_add(done, Ordering::Relaxed);
            // No fim de cada fonte: a biblioteca atualiza os contadores sem recarregar a cada obra.
            (core.emit)(crate::import::EVENT_LIBRARY, serde_json::json!({}));
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..pace.sources {
            scope.spawn(worker);
        }
    });
    Checked { checked: checked.into_inner(), gave_up: gave_up.into_inner().unwrap_or_else(|e| e.into_inner()), failed: failed.into_inner().unwrap_or_else(|e| e.into_inner()) }
}

fn has_cover(core: &Core, id: i64) -> bool {
    core.db().query_row("SELECT cover_url IS NOT NULL FROM online_series WHERE id = ?1", [id], |r| r.get(0)).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Obras na biblioteca
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySeries {
    pub id: i64,
    pub title: String,
    pub has_cover: bool,
    pub source_name: Option<String>,
    pub favorite: bool,
    pub added_at: i64,
    pub last_opened_at: Option<i64>,
    pub following: bool,
    pub new_count: i64,
    #[serde(flatten)]
    pub reading: SeriesReading,
}

/// O que põe uma obra online na biblioteca: favorita, acompanhada, numa coleção ou com leitura começada.
pub const IN_LIBRARY: &str = "(o.favorite = 1 OR o.following = 1
                OR EXISTS (SELECT 1 FROM series_collections x WHERE x.series_id = o.id)
                OR EXISTS (SELECT 1 FROM online_chapters c JOIN chapter_progress q ON q.chapter_id = c.id WHERE c.series_id = o.id)
                OR EXISTS (SELECT 1 FROM online_chapters c WHERE c.series_id = o.id AND (c.reading_started_at IS NOT NULL OR c.completed_at IS NOT NULL)))";

/// As obras que a pessoa guardou. O resto do que a fonte mostrou fica só em Explorar.
pub fn library_series(conn: &Connection) -> AppResult<Vec<LibrarySeries>> {
    let mut statement = conn.prepare(&format!(
        "SELECT o.id, o.title, o.cover_url IS NOT NULL, s.name, o.favorite, o.created_at,
                (SELECT max(max(coalesce(p.updated_at, q.updated_at, 0), coalesce(c.last_read_at, 0))) FROM online_chapters c
                 LEFT JOIN reading_progress p ON p.comic_id = c.comic_id
                 LEFT JOIN chapter_progress q ON q.chapter_id = c.id WHERE c.series_id = o.id),
                o.following
         FROM online_series o LEFT JOIN extension_sources s ON s.extension_id = o.extension_id AND s.source_id = o.source_id
         WHERE {IN_LIBRARY}",
    ))?;
    type Listed = (i64, String, bool, Option<String>, bool, i64, Option<i64>, bool);
    let rows: Vec<Listed> = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get::<_, Option<i64>>(6)?.filter(|at| *at > 0), r.get(7)?)))?
        .collect::<Result<_, _>>()?;
    let new_counts = reading::new_counts(conn)?;
    rows.into_iter()
        .map(|(id, title, has_cover, source_name, favorite, added_at, last_opened_at, following)| {
            let reading = reading_of(conn, id, &chapters_of(conn, id)?)?;
            let new_count = new_counts.get(&id).copied().unwrap_or(0);
            Ok(LibrarySeries { id, title, has_cover, source_name, favorite, added_at, last_opened_at, following, new_count, reading })
        })
        .collect()
}

pub fn set_favorite(conn: &Connection, id: i64, favorite: bool) -> AppResult<()> {
    card(conn, id)?;
    conn.execute("UPDATE online_series SET favorite = ?2 WHERE id = ?1", params![id, favorite])?;
    Ok(())
}

/// Define exatamente as coleções de uma obra.
pub fn set_series_collections(conn: &mut Connection, id: i64, collection_ids: &[i64]) -> AppResult<()> {
    card(conn, id)?;
    let tx = conn.transaction()?;
    let keep = collection_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    tx.execute(&format!("DELETE FROM series_collections WHERE series_id = ?1 AND collection_id NOT IN ({keep})"), [id])?;
    for collection in collection_ids {
        tx.execute("INSERT OR IGNORE INTO series_collections (series_id, collection_id, added_at) VALUES (?1, ?2, ?3)", params![id, collection, now_ms()])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn add_series_to_collection(conn: &mut Connection, collection_id: i64, ids: &[i64]) -> AppResult<()> {
    let tx = conn.transaction()?;
    let now = now_ms();
    for id in ids {
        tx.execute("INSERT OR IGNORE INTO series_collections (series_id, collection_id, added_at) VALUES (?1, ?2, ?3)", params![id, collection_id, now])?;
    }
    tx.execute("UPDATE collections SET updated_at = ?1 WHERE id = ?2", params![now, collection_id])?;
    tx.commit()?;
    Ok(())
}

pub fn remove_series_from_collection(conn: &Connection, collection_id: i64, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM series_collections WHERE collection_id = ?1 AND series_id = ?2", params![collection_id, id])?;
    Ok(())
}

/// Marca a obra inteira como lida ou não lida, incluindo os capítulos baixados. A posição salva de cada capítulo fica.
pub fn set_series_read(conn: &mut Connection, id: i64, read: bool) -> AppResult<()> {
    let tx = conn.transaction()?;
    set_series_read_in(&tx, id, read)?;
    tx.commit()?;
    Ok(())
}

/// O mesmo que [`set_series_read`], dentro de uma transação aberta por quem chama (ações em lote).
pub fn set_series_read_in(conn: &Connection, id: i64, read: bool) -> AppResult<()> {
    card(conn, id)?;
    let ids: Vec<i64> = {
        let mut statement = conn.prepare("SELECT id FROM online_chapters WHERE series_id = ?1")?;
        let rows = statement.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        rows
    };
    reading::set_read_in(conn, &ids, read)
}

/// Tira a obra da biblioteca. Capítulos baixados continuam lá, como as HQs que são.
pub fn forget_series(core: &Core, id: i64) -> AppResult<()> {
    let conn = core.db();
    forget_series_on(core, &conn, id)
}

/// `forget_series` numa conexão dada. A sincronização usa para aplicar uma remoção feita em outro aparelho.
pub(crate) fn forget_series_on(core: &Core, conn: &Connection, id: i64) -> AppResult<()> {
    forget_series_in(conn, id)?;
    remove_if_unused(core, conn, id)
}

/// A parte de [`forget_series`] que só mexe no banco, para caber numa transação. Quem chama tira a obra que
/// sobrou sem uso com [`remove_if_unused`] depois.
pub fn forget_series_in(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("UPDATE online_series SET favorite = 0, following = 0 WHERE id = ?1", [id])?;
    conn.execute("DELETE FROM series_collections WHERE series_id = ?1", [id])?;
    conn.execute("DELETE FROM chapter_progress WHERE chapter_id IN (SELECT id FROM online_chapters WHERE series_id = ?1)", [id])?;
    conn.execute(
        "UPDATE online_chapters SET reading_started_at = NULL, last_read_at = NULL, completed_at = NULL, manual_unread = 0 WHERE series_id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM reading_sessions WHERE chapter_id IN (SELECT id FROM online_chapters WHERE series_id = ?1)", [id])?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComicOrigin {
    pub series_id: i64,
    pub series_title: String,
    pub chapter_title: String,
    pub source_name: Option<String>,
}

/// De onde veio uma HQ da biblioteca, se foi baixada de uma fonte.
pub fn comic_origin(conn: &Connection, comic_id: i64) -> AppResult<Option<ComicOrigin>> {
    Ok(conn
        .query_row(
            "SELECT o.id, o.title, c.title, s.name FROM online_chapters c JOIN online_series o ON o.id = c.series_id
             LEFT JOIN extension_sources s ON s.extension_id = o.extension_id AND s.source_id = o.source_id
             WHERE c.comic_id = ?1 LIMIT 1",
            [comic_id],
            |r| Ok(ComicOrigin { series_id: r.get(0)?, series_title: r.get(1)?, chapter_title: r.get(2)?, source_name: r.get(3)? }),
        )
        .optional()?)
}

/// Tira do banco as obras vistas só de passagem, há muito tempo.
pub fn prune_stale(core: &Core, conn: &Connection) -> AppResult<usize> {
    let ids: Vec<i64> = {
        let mut statement = conn.prepare(
            "SELECT o.id FROM online_series o WHERE o.following = 0 AND o.favorite = 0 AND o.updated_at < ?1
               AND NOT EXISTS (SELECT 1 FROM series_collections x WHERE x.series_id = o.id)
               AND NOT EXISTS (SELECT 1 FROM online_chapters c WHERE c.series_id = o.id
                    AND (c.comic_id IS NOT NULL OR c.file_path IS NOT NULL OR EXISTS (SELECT 1 FROM chapter_downloads d WHERE d.chapter_id = c.id) OR c.reading_started_at IS NOT NULL OR c.completed_at IS NOT NULL OR EXISTS (SELECT 1 FROM chapter_progress q WHERE q.chapter_id = c.id)))",
        )?;
        let rows = statement.query_map([now_ms() - STALE_AFTER_MS], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    for id in &ids {
        conn.execute("DELETE FROM online_series WHERE id = ?1", [id])?;
        let _ = std::fs::remove_file(cover_cache_file(core, *id));
    }
    Ok(ids.len())
}

// ---------------------------------------------------------------------------
// Capas
// ---------------------------------------------------------------------------

/// Miniatura da obra. A interface nunca fala com o servidor da fonte: a CSP continua sem endereços externos.
pub fn cover(core: &Core, id: i64) -> AppResult<Option<Vec<u8>>> {
    let row: Option<(Option<String>, String)> = core.db().query_row("SELECT o.cover_url, o.extension_id FROM online_series o WHERE o.id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let Some((url, extension_id)) = row else { return Ok(None) };
    let cached = cover_cache_file(core, id);
    if let Ok(bytes) = std::fs::read(&cached) {
        return Ok(Some(bytes));
    }
    let Some(url) = url else { return Ok(None) };
    // Extensão removida ou desabilitada: fica só o que já estava em cache.
    let Ok(extension) = install::runnable(core, &extension_id) else { return Ok(None) };
    // O caminho antigo da capa leva o número da obra no banco de um PC, que aqui pode ser o de outra.
    if !extension.grant.network || (extension.bridged && !suwayomi::is_cover_path(&url)) {
        return Ok(None);
    }
    let _permit = core.cover_gate.enter();
    let limits = Limits { max_bytes: MAX_COVER_BYTES, timeout: COVER_TIMEOUT };
    let fetched = if extension.bridged { suwayomi::image(core, &url, limits, None) } else { core.net.get(&url, Access::Hosts(&extension.grant.allowed_hosts), limits, Request { check_content_type: true, ..Default::default() }) };
    let Ok(response) = fetched else {
        return Ok(None);
    };
    if !response.is_success() {
        return Ok(None);
    }
    let Ok(thumbnail) = covers::make_thumbnail(&response.body) else { return Ok(None) };
    let temporary = cached.with_extension(format!("jpg.{:?}.tmp", std::thread::current().id()));
    if std::fs::write(&temporary, &thumbnail).is_ok() && std::fs::rename(&temporary, &cached).is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    Ok(Some(thumbnail))
}
