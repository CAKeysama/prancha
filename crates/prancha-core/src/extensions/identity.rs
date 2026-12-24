//! Troca o número antigo das obras do Mihon pelo endereço delas (`address.rs`).
//!
//! Até a 0.15, o PC guardava em `remote_id` o número da obra e do capítulo no banco do Suwayomi daquele PC. Em outro PC
//! o mesmo número é de outra obra, então um backup restaurado trocava uma pela outra, e nada disso podia sincronizar.
//!
//! - **No mesmo PC** ([`settle`]): o banco do Suwayomi ainda sabe de quem é cada número. A obra só é convertida se a
//!   fonte e o título conferem (ou os capítulos): um número que não confere veio de outro PC.
//! - **Backup de outro PC** ([`locate`]): ao abrir ou verificar a obra, ela é procurada na própria fonte pelo título, e
//!   os capítulos casam pelo número. Até lá aparece como estava, e nada é pedido à fonte com o número errado.
//! - A obra e os capítulos mantêm os ids do Prancha: progresso, coleções, marcadores, downloads e avisos continuam
//!   ligados a eles. Se a obra já existia também com o endereço novo, as duas viram uma.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::{Connection, params};

use super::net::Cancel;
use super::sources::{self, SourceChapter};
use super::suwayomi::{self, Browse};
use super::{address, migrate};
use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::mal::matching;

/// Obras perguntadas ao componente de uma vez.
const BATCH: usize = 200;
/// Obras com o mesmo título na fonte que têm os capítulos comparados.
const MAX_SAME_TITLE: usize = 3;

/// Uma obra no banco do Suwayomi deste PC.
#[derive(Debug, Clone)]
pub struct NumberedWork {
    pub number: i64,
    pub remote_id: String,
    pub source_id: String,
    pub title: String,
}

/// A conversão do que o banco do Suwayomi deste PC conhece acontece uma vez por abertura do app.
#[derive(Default)]
pub struct Identity {
    running: Mutex<()>,
    settled: AtomicBool,
}

/// Obras de fontes do Mihon que ainda têm o número antigo. Uma extensão do Prancha pode usar números como
/// identificador, então ela fica de fora.
const NUMBERED: &str = "o.remote_id <> '' AND o.remote_id NOT GLOB '*[^0-9]*' AND o.source_id <> '' AND o.source_id NOT GLOB '*[^0-9]*'
     AND coalesce((SELECT json_extract(e.entry, '$.runtime') FROM installed_extensions e WHERE e.id = o.extension_id), 'suwayomi') = 'suwayomi'";

struct Numbered {
    id: i64,
    source_id: String,
    remote_id: String,
    title: String,
}

fn numbered(conn: &Connection) -> AppResult<Vec<Numbered>> {
    let mut statement = conn.prepare(&format!("SELECT o.id, o.source_id, o.remote_id, o.title FROM online_series o WHERE {NUMBERED} ORDER BY o.id"))?;
    let rows = statement.query_map([], |r| Ok(Numbered { id: r.get(0)?, source_id: r.get(1)?, remote_id: r.get(2)?, title: r.get(3)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn is_numbered(conn: &Connection, id: i64) -> AppResult<bool> {
    Ok(conn.query_row(&format!("SELECT EXISTS (SELECT 1 FROM online_series o WHERE o.id = ?1 AND {NUMBERED})"), [id], |r| r.get(0))?)
}

/// Uma obra com o número antigo e este título nesta fonte. A sincronização espera a conversão dela em vez de criar outra.
pub fn numbered_with_title(conn: &Connection, extension_id: &str, source_id: &str, title: &str) -> AppResult<bool> {
    let mut statement = conn.prepare(&format!("SELECT o.title FROM online_series o WHERE o.extension_id = ?1 AND o.source_id = ?2 AND {NUMBERED}"))?;
    let titles: Vec<String> = statement.query_map([extension_id, source_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(titles.iter().any(|known| same_title(known, title)))
}

fn same_title(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || {
        let (a, b) = (matching::normalize(a), matching::normalize(b));
        !a.is_empty() && a == b
    }
}

// ---------------------------------------------------------------------------
// No mesmo PC
// ---------------------------------------------------------------------------

/// Converte o que o banco do Suwayomi deste PC conhece. Sem nada para converter, não custa nada nem inicia o Java.
pub fn settle(core: &Core) -> AppResult<()> {
    if core.identity.settled.load(Ordering::Acquire) {
        return Ok(());
    }
    let _only_one = core.identity.running.lock().unwrap_or_else(|e| e.into_inner());
    if core.identity.settled.load(Ordering::Acquire) {
        return Ok(());
    }
    let waiting = numbered(&core.db())?;
    let mut converted = 0;
    for batch in waiting.chunks(BATCH) {
        let numbers: Vec<i64> = batch.iter().filter_map(|series| series.remote_id.parse().ok()).collect();
        // Sem o componente neste aparelho, só dá para procurar cada obra na fonte.
        let Some(known) = suwayomi::works_by_number(core, &numbers)? else { return Ok(()) };
        let known: HashMap<String, NumberedWork> = known.into_iter().map(|work| (work.number.to_string(), work)).collect();
        for series in batch {
            let work = known.get(&series.remote_id).filter(|work| work.source_id == series.source_id && address::is_portable(&work.source_id, &work.remote_id));
            if let Some(work) = work {
                let old = chapters_of(&core.db(), series.id)?;
                let listed: Vec<Listed> = if old.is_empty() { Vec::new() } else { suwayomi::chapters_by_number(core, work)?.into_iter().map(|(number, chapter)| Listed::new(Some(number), chapter)).collect() };
                if same_title(&series.title, &work.title) || same_chapters(&old, &listed) {
                    rebind(core, series.id, &work.remote_id, &listed)?;
                    converted += 1;
                    continue;
                }
            }
            // Só passou numa lista de Explorar: sem saber de que obra é, não há o que guardar.
            let conn = core.db();
            let waiting: bool = conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM online_chapters c WHERE c.series_id = ?1
                   AND (EXISTS (SELECT 1 FROM chapter_downloads d WHERE d.chapter_id = c.id) OR EXISTS (SELECT 1 FROM bookmarks b WHERE b.chapter_id = c.id)))",
                [series.id],
                |r| r.get(0),
            )?;
            if !waiting {
                sources::remove_if_unused(core, &conn, series.id)?;
            }
        }
    }
    // Um bloqueio pelo número antigo não reconhece mais nada: a obra é conferida de novo quando aparecer.
    core.db().execute("DELETE FROM blocked_series AS o WHERE o.remote_id NOT GLOB '*[^0-9]*' AND o.source_id NOT GLOB '*[^0-9]*' AND coalesce((SELECT json_extract(e.entry, '$.runtime') FROM installed_extensions e WHERE e.id = o.extension_id), 'suwayomi') = 'suwayomi'", [])?;
    core.identity.settled.store(true, Ordering::Release);
    if converted > 0 {
        log::info!("identificação: {converted} de {} obras do Mihon convertidas", waiting.len());
        finished(core);
    }
    Ok(())
}

/// Os números batem com os mesmos capítulos: é a mesma obra, mesmo com outro título.
fn same_chapters(old: &[Known], listed: &[Listed]) -> bool {
    let titles: HashMap<String, &str> = listed.iter().filter_map(|chapter| Some((chapter.number?.to_string(), chapter.title.as_str()))).collect();
    let equal = old.iter().filter(|chapter| titles.get(&chapter.remote_id).is_some_and(|title| same_title(title, &chapter.title))).count();
    equal >= 3 && equal * 2 > old.len()
}

/// A biblioteca mudou, e o que a nuvem já sabia destas obras vale para elas agora.
fn finished(core: &Core) {
    let applied = crate::sync::series_identified(core, &mut core.db());
    if let Err(e) = applied {
        log::warn!("identificação: estado da nuvem não aplicado: {e}");
    }
    (core.emit)(crate::import::EVENT_LIBRARY, serde_json::json!({}));
    core.sync.request();
}

// ---------------------------------------------------------------------------
// Backup de outro PC
// ---------------------------------------------------------------------------

/// Deixa a obra com o endereço dela, para poder consultar a fonte: pelo banco do Suwayomi ou procurando na fonte.
pub fn ensure(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<()> {
    if !is_numbered(&core.db(), id)? {
        return Ok(());
    }
    settle(core)?;
    if !is_numbered(&core.db(), id)? {
        return Ok(());
    }
    locate(core, id, cancel)
}

/// Procura a obra na fonte dela, pelo título. Só vale um título igual; havendo mais de um, decide quem tem os capítulos.
fn locate(core: &Core, id: i64, cancel: Option<&Cancel>) -> AppResult<()> {
    let not_found = || AppError::user("series_not_located", "Esta obra veio do backup de outro PC e não foi encontrada na fonte. Use Trocar de fonte para escolher a obra.");
    let series = sources::card(&core.db(), id)?;
    let query = migrate::query_for(&series.title);
    if query.is_empty() {
        return Err(not_found());
    }
    let (page, _) = suwayomi::browse(core, &series.source_id, Browse::Search(&query), 1, cancel)?;
    let mut seen = HashSet::new();
    let same: Vec<String> = page.results.into_iter().filter(|found| same_title(&found.title, &series.title) && seen.insert(found.id.clone())).map(|found| found.id).take(MAX_SAME_TITLE).collect();
    let old = chapters_of(&core.db(), id)?;
    let mut best: Option<(usize, String, Vec<Listed>)> = None;
    let mut tied = false;
    for remote_id in same {
        let listed: Vec<Listed> = suwayomi::chapters(core, &remote_id, cancel)?.into_iter().map(|chapter| Listed::new(None, chapter)).collect();
        let matched = pair(&old, &listed).len();
        match &best {
            Some((most, ..)) if matched < *most => continue,
            Some((most, ..)) => tied = matched == *most,
            None => {}
        }
        best = Some((matched, remote_id, listed));
    }
    let Some((matched, remote_id, listed)) = best.filter(|_| !tied) else { return Err(not_found()) };
    // Título igual e nenhum capítulo em comum: é outra obra.
    if matched == 0 && !old.is_empty() {
        return Err(not_found());
    }
    rebind(core, id, &remote_id, &listed)?;
    finished(core);
    Ok(())
}

// ---------------------------------------------------------------------------
// A troca
// ---------------------------------------------------------------------------

/// Um capítulo registrado no Prancha.
struct Known {
    id: i64,
    remote_id: String,
    title: String,
    group: Option<String>,
    key: Option<String>,
    /// Lido, em andamento, baixado ou marcado: passa na frente na hora de casar.
    used: bool,
}

/// Um capítulo que a fonte (ou o banco do Suwayomi) lista, com o endereço.
struct Listed {
    number: Option<i64>,
    remote_id: String,
    title: String,
    group: Option<String>,
    key: Option<String>,
}

impl Listed {
    fn new(number: Option<i64>, SourceChapter { chapter, group }: SourceChapter) -> Self {
        Listed { number, key: migrate::chapter_key(chapter.number.as_deref(), &chapter.title), remote_id: chapter.id, title: chapter.title, group }
    }
}

fn chapters_of(conn: &Connection, series_id: i64) -> AppResult<Vec<Known>> {
    let mut statement = conn.prepare(
        "SELECT c.id, c.remote_id, c.title, c.number, c.scanlator,
                c.comic_id IS NOT NULL OR c.file_path IS NOT NULL OR c.reading_started_at IS NOT NULL OR c.completed_at IS NOT NULL
                  OR EXISTS (SELECT 1 FROM chapter_progress q WHERE q.chapter_id = c.id) OR EXISTS (SELECT 1 FROM bookmarks b WHERE b.chapter_id = c.id)
           FROM online_chapters c WHERE c.series_id = ?1 ORDER BY c.sort_order, c.id",
    )?;
    let rows = statement.query_map([series_id], |r| {
        let title: String = r.get(2)?;
        let number: Option<String> = r.get(3)?;
        Ok(Known { id: r.get(0)?, remote_id: r.get(1)?, key: migrate::chapter_key(number.as_deref(), &title), title, group: r.get(4)?, used: r.get(5)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Qual capítulo da lista é cada capítulo registrado: o do mesmo número no componente, com o mesmo título; depois o de
/// mesmo número de capítulo e grupo; por fim o de mesmo número de capítulo. Cada um da lista serve a um só.
fn pair(old: &[Known], listed: &[Listed]) -> HashMap<i64, usize> {
    let mut pairs = HashMap::new();
    let mut taken = HashSet::new();
    let by_number: HashMap<String, usize> = listed.iter().enumerate().filter_map(|(at, chapter)| Some((chapter.number?.to_string(), at))).collect();
    for chapter in old {
        if let Some(at) = by_number.get(&chapter.remote_id).copied().filter(|at| same_title(&listed[*at].title, &chapter.title) && !taken.contains(at)) {
            pairs.insert(chapter.id, at);
            taken.insert(at);
        }
    }
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, chapter) in listed.iter().enumerate() {
        if let Some(key) = &chapter.key {
            by_key.entry(key).or_default().push(at);
        }
    }
    for same_group in [true, false] {
        for used in [true, false] {
            for chapter in old.iter().filter(|chapter| chapter.used == used) {
                if pairs.contains_key(&chapter.id) {
                    continue;
                }
                let options = chapter.key.as_deref().and_then(|key| by_key.get(key)).map_or(&[][..], Vec::as_slice);
                let free = options.iter().copied().find(|at| !taken.contains(at) && (!same_group || listed[*at].group == chapter.group));
                if let Some(at) = free {
                    pairs.insert(chapter.id, at);
                    taken.insert(at);
                }
            }
        }
    }
    pairs
}

/// Dá à obra o endereço novo, e a cada capítulo o dele, numa transação. Um capítulo sem par fica como está: se a pessoa
/// não o usou, sai na próxima lista da fonte.
fn rebind(core: &Core, id: i64, remote_id: &str, listed: &[Listed]) -> AppResult<()> {
    let mut conn = core.db();
    let tx = conn.transaction()?;
    // Outra tela chegou antes: a obra já tem o endereço.
    if !is_numbered(&tx, id)? {
        return Ok(());
    }
    let (extension_id, source_id, old_remote): (String, String, String) = tx.query_row("SELECT extension_id, source_id, remote_id FROM online_series WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let twin = crate::sync::quietly(&tx, || {
        let old = chapters_of(&tx, id)?;
        let pairs = pair(&old, listed);
        for chapter in &old {
            let Some(at) = pairs.get(&chapter.id) else { continue };
            let address = &listed[*at].remote_id;
            tx.execute("UPDATE online_chapters SET remote_id = ?2 WHERE id = ?1", params![chapter.id, address])?;
            // O aviso de capítulo novo não se repete: a chave dele usa o identificador.
            tx.execute(
                "UPDATE OR IGNORE notification_events SET dedup_key = ?2 WHERE dedup_key = ?1",
                [format!("chapter:new:{id}:{}", chapter.remote_id), format!("chapter:new:{id}:{address}")],
            )?;
        }
        // A mesma obra já registrada com o endereço: apareceu em Explorar ou veio da sincronização antes desta troca.
        let twin = {
            use rusqlite::OptionalExtension;
            tx.query_row("SELECT id FROM online_series WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3", [&extension_id, &source_id, remote_id], |r| r.get::<_, i64>(0)).optional()?
        };
        if let Some(twin) = twin {
            absorb(&tx, twin, id)?;
        }
        tx.execute("UPDATE online_series SET remote_id = ?2, cover_url = CASE WHEN cover_url IS NULL THEN NULL ELSE ?3 END WHERE id = ?1", params![id, remote_id, suwayomi::cover_of(remote_id)])?;
        for table in ["mal_links", "mal_lookups", "mal_sync_queue", "sync_mal_meta"] {
            tx.execute(
                &format!("UPDATE OR REPLACE {table} SET remote_id = ?4 WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3"),
                [&extension_id, &source_id, &old_remote, remote_id],
            )?;
        }
        tx.execute("INSERT INTO sync_dirty (kind, ref) VALUES ('series', ?1) ON CONFLICT DO NOTHING", [id])?;
        Ok(twin)
    })?;
    tx.commit()?;
    core.page_cache.forget_series(&extension_id, &source_id, &old_remote);
    if let Some(twin) = twin {
        sources::forget_cover(core, twin);
    }
    Ok(())
}

/// Junta `twin` em `id`, que fica. Vale o mais recente de cada coisa, com as regras da sincronização.
fn absorb(conn: &Connection, twin: i64, id: i64) -> AppResult<()> {
    let same = "SELECT t.id, k.id FROM online_chapters t JOIN online_chapters k ON k.series_id = ?2 AND k.remote_id = t.remote_id WHERE t.series_id = ?1";
    let pairs: Vec<(i64, i64)> = {
        let mut statement = conn.prepare(same)?;
        let rows = statement.query_map([twin, id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    crate::sync::merge_series(conn, twin, id)?;
    for (from, to) in pairs {
        conn.execute("UPDATE OR IGNORE bookmarks SET chapter_id = ?2 WHERE chapter_id = ?1", [from, to])?;
        conn.execute("UPDATE OR IGNORE chapter_downloads SET chapter_id = ?2 WHERE chapter_id = ?1", [from, to])?;
        let moved = conn.execute(
            "UPDATE online_chapters SET (comic_id, file_path) = (SELECT comic_id, file_path FROM online_chapters WHERE id = ?1)
              WHERE id = ?2 AND comic_id IS NULL AND file_path IS NULL",
            [from, to],
        )?;
        if moved > 0 {
            conn.execute("UPDATE online_chapters SET comic_id = NULL, file_path = NULL WHERE id = ?1", [from])?;
        }
        conn.execute("DELETE FROM online_chapters WHERE id = ?1", [from])?;
    }
    // Os que só a outra tinha vêm inteiros, com tudo o que está ligado a eles.
    conn.execute("UPDATE online_chapters SET series_id = ?2 WHERE series_id = ?1", [twin, id])?;
    conn.execute("INSERT OR IGNORE INTO series_hidden_groups (series_id, name) SELECT ?2, name FROM series_hidden_groups WHERE series_id = ?1", [twin, id])?;
    conn.execute("UPDATE notifications SET series_id = ?2 WHERE series_id = ?1", [twin, id])?;
    conn.execute("UPDATE sync_remote_series SET series_id = ?2 WHERE series_id = ?1", [twin, id])?;
    conn.execute("DELETE FROM online_series WHERE id = ?1", [twin])?;
    Ok(())
}
