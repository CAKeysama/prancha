//! Trocar a fonte de uma obra (M16): a mesma obra em outra fonte fica com tudo o que a pessoa tinha na antiga.
//!
//! - As candidatas vêm da pesquisa de cada fonte pelo título, com a nota de semelhança que o vínculo do MyAnimeList
//!   já usa. Nada é escolhido sozinho: a pessoa confirma a obra.
//! - Antes de trocar, a obra nova é aberta na fonte, para a lista de capítulos estar em dia. Sem ela, nada muda.
//! - Os capítulos casam pelo número (do campo da fonte ou do título; "10.5" é diferente de "10") e, sem número,
//!   pelo título normalizado. Passam lidos, em andamento, posição, marcadores e capítulos baixados.
//! - Na obra passam favorito, acompanhamento, coleções, ordem dos capítulos, modo e direção do leitor e o vínculo com
//!   o MyAnimeList (com o que já foi enviado, para nada ser reenviado: só concluir no leitor envia).
//! - Tudo numa transação: uma falha no meio não deixa as duas obras pela metade. A antiga sai da biblioteca, como em
//!   "Tirar da biblioteca"; um capítulo baixado que não tem par na nova continua lá, como a HQ que é.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::net::Cancel;
use super::sources::{self, SeriesCard};
use crate::core::Core;
use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::mal::matching;

/// Abaixo desta nota a obra encontrada não aparece como candidata.
pub const MIN_SCORE: u8 = 50;
/// Quantas candidatas cada fonte mostra no máximo.
const MAX_PER_SOURCE: usize = 5;
/// O texto da pesquisa nas fontes.
const MAX_QUERY_CHARS: usize = 80;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    #[serde(flatten)]
    pub series: SeriesCard,
    /// Semelhança do título, de 0 a 100.
    pub score: u8,
}

/// O que a troca vai fazer, para a pessoa confirmar.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// Capítulos da obra nova (sem os de grupos escondidos).
    pub chapter_count: usize,
    /// Capítulos lidos ou começados na antiga.
    pub read: usize,
    /// Desses, os que existem na nova e passam.
    pub carried: usize,
    /// Capítulos baixados que passam para a nova.
    pub downloads: usize,
}

/// O texto que vai para a pesquisa das fontes: o título sem o que está entre parênteses ou colchetes.
pub fn query_for(title: &str) -> String {
    matching::strip_brackets(title).chars().take(MAX_QUERY_CHARS).collect::<String>().trim().to_string()
}

/// A nota de uma obra encontrada.
pub fn score(title: &str, found: &str) -> u8 {
    (matching::similarity(title, found) * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Pesquisa a obra numa fonte e devolve as candidatas, da mais parecida para a menos.
pub fn candidates(core: &Core, id: i64, extension_id: &str, source_id: &str, cancel: Option<&Cancel>) -> AppResult<Vec<Candidate>> {
    let current = sources::card(&core.db(), id)?;
    let query = query_for(&current.title);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let page = sources::search(core, extension_id, source_id, &query, 1, None, cancel)?;
    Ok(rank(&current, page.results))
}

/// As obras encontradas com nota suficiente, sem a própria obra.
pub fn rank(current: &SeriesCard, found: Vec<SeriesCard>) -> Vec<Candidate> {
    let mut ranked: Vec<Candidate> = found
        .into_iter()
        .filter(|series| series.id != current.id)
        .map(|series| Candidate { score: score(&current.title, &series.title), series })
        .filter(|candidate| candidate.score >= MIN_SCORE)
        .collect();
    ranked.sort_by(|a, b| b.score.cmp(&a.score).then(a.series.id.cmp(&b.series.id)));
    ranked.truncate(MAX_PER_SOURCE);
    ranked
}

/// Abre a obra nova na fonte e diz o que a troca faria. Nada da obra antiga muda.
pub fn preview(core: &Core, from: i64, to: i64, cancel: Option<&Cancel>) -> AppResult<Plan> {
    check_pair(&core.db(), from, to)?;
    fresh_target(core, to, cancel)?;
    plan(&core.db(), from, to)
}

/// Troca a fonte. A lista de capítulos da nova é atualizada antes; se a fonte não responder, nada muda.
pub fn migrate(core: &Core, from: i64, to: i64, cancel: Option<&Cancel>) -> AppResult<Plan> {
    check_pair(&core.db(), from, to)?;
    fresh_target(core, to, cancel)?;
    let mut conn = core.db();
    let tx = conn.transaction()?;
    let done = migrate_in(&tx, from, to)?;
    tx.commit()?;
    sources::remove_if_unused(core, &conn, from)?;
    Ok(done)
}

fn fresh_target(core: &Core, to: i64, cancel: Option<&Cancel>) -> AppResult<()> {
    let view = sources::open_series(core, to, cancel)?;
    if let Some(error) = view.source_error {
        let code = if view.source_protected { "source_protected" } else { "source_failed" };
        return Err(AppError::user(code, format!("A nova fonte não respondeu: {error}")));
    }
    Ok(())
}

fn check_pair(conn: &Connection, from: i64, to: i64) -> AppResult<()> {
    if from == to {
        return Err(AppError::user("invalid", "Escolha outra obra."));
    }
    sources::card(conn, from)?;
    sources::card(conn, to)?;
    let downloading: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM chapter_downloads d JOIN online_chapters c ON c.id = d.chapter_id WHERE c.series_id = ?1 AND d.status IN ('queued','running','paused'))",
        [from],
        |r| r.get(0),
    )?;
    if downloading {
        return Err(AppError::user("series_downloading", "Espere os downloads desta obra terminarem, ou cancele-os, antes de trocar a fonte."));
    }
    Ok(())
}

/// Um capítulo da obra antiga, com o que passa para a nova.
struct Old {
    id: i64,
    key: Option<String>,
    started: Option<i64>,
    last_read: Option<i64>,
    completed: Option<i64>,
    manual_unread: bool,
    comic_id: Option<i64>,
    file_path: Option<String>,
    progress: Option<(i64, i64, f64, i64)>,
}

impl Old {
    fn touched(&self) -> bool {
        self.started.is_some() || self.completed.is_some() || self.progress.is_some()
    }
}

/// A chave de comparação do capítulo: o número, em milésimos, ou o título normalizado quando não há número.
pub(super) fn chapter_key(number: Option<&str>, title: &str) -> Option<String> {
    if let Some(value) = matching::chapter_value(number, title) {
        return Some(format!("n{}", (value * 1000.0).round() as i64));
    }
    let title = matching::normalize(title);
    (!title.is_empty()).then(|| format!("t{title}"))
}

fn old_chapters(conn: &Connection, series_id: i64) -> AppResult<Vec<Old>> {
    let mut statement = conn.prepare(
        "SELECT c.id, c.number, c.title, c.reading_started_at, c.last_read_at, c.completed_at, c.manual_unread, c.comic_id, c.file_path,
                q.page_index, q.page_count, q.scroll_ratio, q.updated_at
           FROM online_chapters c LEFT JOIN chapter_progress q ON q.chapter_id = c.id
          WHERE c.series_id = ?1 ORDER BY c.sort_order, c.id",
    )?;
    let rows = statement.query_map([series_id], |r| {
        let number: Option<String> = r.get(1)?;
        let title: String = r.get(2)?;
        let progress = match r.get::<_, Option<i64>>(9)? {
            Some(page) => Some((page, r.get(10)?, r.get(11)?, r.get(12)?)),
            None => None,
        };
        Ok(Old {
            id: r.get(0)?,
            key: chapter_key(number.as_deref(), &title),
            started: r.get(3)?,
            last_read: r.get(4)?,
            completed: r.get(5)?,
            manual_unread: r.get::<_, i64>(6)? != 0,
            comic_id: r.get(7)?,
            file_path: r.get(8)?,
            progress,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Os capítulos da obra nova por chave, na ordem de leitura, e quantos estão à vista.
fn new_chapters(conn: &Connection, series_id: i64) -> AppResult<(HashMap<String, Vec<i64>>, usize)> {
    let chapters = sources::chapters_of(conn, series_id)?;
    let mut by_key: HashMap<String, Vec<i64>> = HashMap::new();
    for chapter in &chapters {
        if let Some(key) = chapter_key(chapter.number.as_deref(), &chapter.title) {
            by_key.entry(key).or_default().push(chapter.id);
        }
    }
    Ok((by_key, chapters.iter().filter(|c| !c.hidden).count()))
}

fn has_file(conn: &Connection, chapter_id: i64) -> AppResult<bool> {
    Ok(conn.query_row("SELECT comic_id IS NOT NULL OR file_path IS NOT NULL FROM online_chapters WHERE id = ?1", [chapter_id], |r| r.get(0))?)
}

/// O que a troca faria, sem mudar nada.
pub fn plan(conn: &Connection, from: i64, to: i64) -> AppResult<Plan> {
    let old = old_chapters(conn, from)?;
    let (by_key, chapter_count) = new_chapters(conn, to)?;
    let matched = |chapter: &Old| chapter.key.as_ref().and_then(|key| by_key.get(key)).filter(|ids| !ids.is_empty());
    let read = old.iter().filter(|c| c.touched()).count();
    let carried = old.iter().filter(|c| c.touched() && matched(c).is_some()).count();
    // Cada capítulo novo recebe no máximo um arquivo.
    let mut taken = std::collections::HashSet::new();
    let mut downloads = 0;
    for chapter in old.iter().filter(|c| c.comic_id.is_some() || c.file_path.is_some()) {
        if let Some(ids) = matched(chapter) {
            for id in ids {
                if !has_file(conn, *id)? && taken.insert(*id) {
                    downloads += 1;
                    break;
                }
            }
        }
    }
    Ok(Plan { chapter_count, read, carried, downloads })
}

/// A troca, dentro de uma transação aberta por quem chama. A obra antiga fica fora da biblioteca; quem chama a tira
/// do banco com [`sources::remove_if_unused`] depois.
pub fn migrate_in(conn: &Connection, from: i64, to: i64) -> AppResult<Plan> {
    let done = plan(conn, from, to)?;
    let old = old_chapters(conn, from)?;
    let (by_key, _) = new_chapters(conn, to)?;
    let now = now_ms();

    for chapter in &old {
        let Some(targets) = chapter.key.as_ref().and_then(|key| by_key.get(key)) else { continue };
        if chapter.touched() {
            for target in targets {
                // O que a nova já tinha prevalece; o que faltava vem da antiga.
                conn.execute(
                    "UPDATE online_chapters SET
                        manual_unread = CASE WHEN coalesce(completed_at, ?4) IS NOT NULL THEN 0 WHEN reading_started_at IS NULL THEN ?5 ELSE manual_unread END,
                        reading_started_at = coalesce(reading_started_at, ?2),
                        last_read_at = CASE WHEN ?3 IS NULL THEN last_read_at ELSE max(coalesce(last_read_at, 0), ?3) END,
                        completed_at = coalesce(completed_at, ?4),
                        acknowledged_at = coalesce(acknowledged_at, ?6)
                     WHERE id = ?1",
                    params![target, chapter.started, chapter.last_read, chapter.completed, chapter.manual_unread, now],
                )?;
                if let Some((page, count, ratio, updated_at)) = chapter.progress {
                    conn.execute(
                        "INSERT INTO chapter_progress (chapter_id, page_index, page_count, scroll_ratio, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT (chapter_id) DO UPDATE SET page_index = excluded.page_index, page_count = excluded.page_count, scroll_ratio = excluded.scroll_ratio, updated_at = excluded.updated_at
                         WHERE excluded.updated_at > chapter_progress.updated_at",
                        params![target, page, count, ratio, updated_at],
                    )?;
                }
            }
        }
        if let Some(first) = targets.first() {
            conn.execute("UPDATE OR IGNORE bookmarks SET chapter_id = ?2 WHERE chapter_id = ?1", params![chapter.id, first])?;
        }
        if chapter.comic_id.is_some() || chapter.file_path.is_some() {
            for target in targets {
                if !has_file(conn, *target)? {
                    conn.execute("UPDATE online_chapters SET comic_id = ?2, file_path = ?3 WHERE id = ?1", params![target, chapter.comic_id, chapter.file_path])?;
                    conn.execute("UPDATE online_chapters SET comic_id = NULL, file_path = NULL WHERE id = ?1", [chapter.id])?;
                    break;
                }
            }
        }
    }

    // A obra: o que estiver ligado em qualquer uma das duas continua ligado.
    conn.execute(
        "UPDATE online_series SET
            favorite = max(favorite, (SELECT favorite FROM online_series WHERE id = ?1)),
            following = max(following, (SELECT following FROM online_series WHERE id = ?1)),
            chapter_sort = (SELECT chapter_sort FROM online_series WHERE id = ?1),
            reader_mode = coalesce((SELECT reader_mode FROM online_series WHERE id = ?1), reader_mode),
            reader_direction = coalesce((SELECT reader_direction FROM online_series WHERE id = ?1), reader_direction)
         WHERE id = ?2",
        params![from, to],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO series_collections (series_id, collection_id, added_at) SELECT ?2, collection_id, added_at FROM series_collections WHERE series_id = ?1",
        params![from, to],
    )?;
    carry_mal_link(conn, from, to)?;

    crate::reading_log::carry(conn, from, to)?;

    sources::forget_series_in(conn, from)?;
    Ok(done)
}

/// O vínculo com o MyAnimeList vai junto, com o número já enviado. Um vínculo que a nova já tinha, escolhido pela
/// pessoa, fica.
fn carry_mal_link(conn: &Connection, from: i64, to: i64) -> AppResult<()> {
    let address = |id: i64| -> AppResult<(String, String, String)> { Ok(conn.query_row("SELECT extension_id, source_id, remote_id FROM online_series WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?) };
    let (old_extension, old_source, old_remote) = address(from)?;
    let (new_extension, new_source, new_remote) = address(to)?;
    let old_origin: Option<String> = conn
        .query_row("SELECT origin FROM mal_links WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3", [&old_extension, &old_source, &old_remote], |r| r.get(0))
        .optional()?;
    let Some(old_origin) = old_origin else { return Ok(()) };
    let new_origin: Option<String> = conn
        .query_row("SELECT origin FROM mal_links WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3", [&new_extension, &new_source, &new_remote], |r| r.get(0))
        .optional()?;
    if new_origin.as_deref().is_some_and(|origin| origin != "auto") && old_origin == "auto" {
        return Ok(());
    }
    conn.execute(
        "INSERT OR REPLACE INTO mal_links (extension_id, source_id, remote_id, mal_id, mal_title, media_type, num_chapters, origin, confidence, synced_chapters, linked_at)
         SELECT ?4, ?5, ?6, mal_id, mal_title, media_type, num_chapters, origin, confidence, synced_chapters, linked_at
           FROM mal_links WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3",
        params![old_extension, old_source, old_remote, new_extension, new_source, new_remote],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn database() -> Connection {
        let conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO online_series (id, extension_id, source_id, remote_id, title, favorite, following, chapter_sort, reader_mode, created_at, updated_at)
                VALUES (1, 'e', 'velha', 'obra', 'Farol de Papel', 1, 1, 'asc', 'webtoon', 1, 1);
             INSERT INTO online_series (id, extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (2, 'e', 'nova', 'x', 'Farol de Papel', 1, 1);
             INSERT INTO collections (id, name, created_at, updated_at) VALUES (5, 'Lendo', 1, 1);
             INSERT INTO series_collections (series_id, collection_id, added_at) VALUES (1, 5, 3);
             INSERT INTO online_chapters (id, series_id, remote_id, title, number, sort_order, reading_started_at, last_read_at, completed_at, acknowledged_at) VALUES
                (11, 1, 'a1', 'Capítulo 1', '1', 0, 10, 20, 20, 1),
                (12, 1, 'a2', 'Capítulo 2', '2', 1, 30, 40, 40, 1),
                (13, 1, 'a2.5', 'Capítulo 2.5', '2.5', 2, 50, 60, NULL, 1),
                (14, 1, 'a3', 'Extra', NULL, 3, 70, 70, 70, 1),
                (15, 1, 'a9', 'Capítulo 9', '9', 4, 80, 80, 80, 1),
                (16, 1, 'a10', 'Capítulo 10', '10', 5, NULL, NULL, NULL, 1);
             INSERT INTO chapter_progress (chapter_id, page_index, page_count, scroll_ratio, updated_at) VALUES (13, 4, 20, 0, 60);
             INSERT INTO online_chapters (id, series_id, remote_id, title, number, sort_order, acknowledged_at) VALUES
                (21, 2, 'b1', 'Cap. 1', NULL, 0, 1),
                (22, 2, 'b2', 'Cap. 2', '2.0', 1, 1),
                (23, 2, 'b25', 'Cap. 2.5', '2.5', 2, 1),
                (24, 2, 'b3', 'extra', NULL, 3, 1),
                (26, 2, 'b10', 'Cap. 10', '10', 5, 1),
                (27, 2, 'b11', 'Cap. 11', '11', 6, NULL);",
        )
        .unwrap();
        conn
    }

    fn state(conn: &Connection, id: i64) -> (Option<i64>, Option<i64>, Option<i64>) {
        conn.query_row("SELECT reading_started_at, last_read_at, completed_at FROM online_chapters WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    }

    fn migrate(conn: &mut Connection) -> Plan {
        let tx = conn.transaction().unwrap();
        let done = migrate_in(&tx, 1, 2).unwrap();
        tx.commit().unwrap();
        done
    }

    #[test]
    fn the_plan_counts_what_passes_and_what_has_no_pair() {
        let conn = database();
        assert_eq!(plan(&conn, 1, 2).unwrap(), Plan { chapter_count: 6, read: 5, carried: 4, downloads: 0 });
    }

    #[test]
    fn reading_passes_by_chapter_number_with_decimals_and_titles() {
        let mut conn = database();
        migrate(&mut conn);
        assert_eq!(state(&conn, 21), (Some(10), Some(20), Some(20)), "o número do título vale quando a fonte não informa");
        assert_eq!(state(&conn, 22), (Some(30), Some(40), Some(40)), "2 e 2.0 são o mesmo capítulo");
        assert_eq!(state(&conn, 23), (Some(50), Some(60), None), "2.5 continua em andamento");
        assert_eq!(state(&conn, 24), (Some(70), Some(70), Some(70)), "sem número, casa pelo título");
        assert_eq!(state(&conn, 26), (None, None, None));
        let progress: (i64, i64) = conn.query_row("SELECT page_index, page_count FROM chapter_progress WHERE chapter_id = 23", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(progress, (4, 20));
        let unacknowledged: i64 = conn.query_row("SELECT count(*) FROM online_chapters WHERE series_id = 2 AND acknowledged_at IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(unacknowledged, 1, "o capítulo novo de verdade continua novo");
    }

    #[test]
    fn the_series_keeps_library_place_and_the_old_one_leaves() {
        let mut conn = database();
        migrate(&mut conn);
        let new: (i64, i64, String, Option<String>) = conn.query_row("SELECT favorite, following, chapter_sort, reader_mode FROM online_series WHERE id = 2", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
        assert_eq!(new, (1, 1, "asc".into(), Some("webtoon".into())));
        let collections: Vec<i64> = conn.prepare("SELECT collection_id FROM series_collections WHERE series_id = 2").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(collections, vec![5]);
        let old: (i64, i64, i64) = conn.query_row("SELECT favorite, following, (SELECT count(*) FROM series_collections WHERE series_id = 1) FROM online_series WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(old, (0, 0, 0));
        let in_library: bool = conn.query_row(&format!("SELECT {} FROM online_series o WHERE o.id = 1", sources::IN_LIBRARY), [], |r| r.get(0)).unwrap();
        assert!(!in_library, "a obra antiga não aparece duas vezes na biblioteca");
    }

    #[test]
    fn what_the_new_series_already_had_wins() {
        let mut conn = database();
        conn.execute("UPDATE online_chapters SET reading_started_at = 5, last_read_at = 100, completed_at = 100 WHERE id = 23", []).unwrap();
        conn.execute("INSERT INTO chapter_progress (chapter_id, page_index, page_count, scroll_ratio, updated_at) VALUES (23, 19, 20, 0, 100)", []).unwrap();
        migrate(&mut conn);
        assert_eq!(state(&conn, 23), (Some(5), Some(100), Some(100)));
        let page: i64 = conn.query_row("SELECT page_index FROM chapter_progress WHERE chapter_id = 23", [], |r| r.get(0)).unwrap();
        assert_eq!(page, 19, "a posição mais recente fica");
    }

    #[test]
    fn downloads_and_bookmarks_move_and_unmatched_files_stay() {
        let mut conn = database();
        conn.execute_batch(
            "INSERT INTO comics (id, path, file_name, format, fingerprint, title, added_at, updated_at) VALUES (7, '/c/1.cbz', '1.cbz', 'cbz', 'f1', 'Cap 1', 1, 1), (8, '/c/9.cbz', '9.cbz', 'cbz', 'f9', 'Cap 9', 1, 1);
             UPDATE online_chapters SET comic_id = 7, file_path = '/c/1.cbz' WHERE id = 11;
             UPDATE online_chapters SET comic_id = 8, file_path = '/c/9.cbz' WHERE id = 15;
             INSERT INTO bookmarks (chapter_id, page_index, created_at) VALUES (12, 3, 1), (15, 1, 1);",
        )
        .unwrap();
        assert_eq!(plan(&conn, 1, 2).unwrap().downloads, 1);
        migrate(&mut conn);
        let moved: Option<i64> = conn.query_row("SELECT comic_id FROM online_chapters WHERE id = 21", [], |r| r.get(0)).unwrap();
        assert_eq!(moved, Some(7));
        let left: Option<i64> = conn.query_row("SELECT comic_id FROM online_chapters WHERE id = 11", [], |r| r.get(0)).unwrap();
        assert_eq!(left, None);
        let kept: Option<i64> = conn.query_row("SELECT comic_id FROM online_chapters WHERE id = 15", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, Some(8), "sem capítulo 9 na nova, o arquivo continua onde estava");
        let bookmark: i64 = conn.query_row("SELECT chapter_id FROM bookmarks WHERE page_index = 3", [], |r| r.get(0)).unwrap();
        assert_eq!(bookmark, 22);
    }

    #[test]
    fn the_mal_link_goes_along_without_a_new_send() {
        let mut conn = database();
        conn.execute(
            "INSERT INTO mal_links (extension_id, source_id, remote_id, mal_id, mal_title, origin, confidence, synced_chapters, linked_at) VALUES ('e', 'velha', 'obra', 42, 'Farol', 'manual', 100, 2, 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn);
        let link: (i64, i64, String) = conn.query_row("SELECT mal_id, synced_chapters, origin FROM mal_links WHERE source_id = 'nova' AND remote_id = 'x'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(link, (42, 2, "manual".into()));
        let queued: i64 = conn.query_row("SELECT count(*) FROM mal_sync_queue", [], |r| r.get(0)).unwrap();
        assert_eq!(queued, 0);
    }

    #[test]
    fn a_failure_in_the_middle_changes_nothing() {
        let mut conn = database();
        // Obra nova que não existe: a transação desfaz o que já tinha feito.
        let tx = conn.transaction().unwrap();
        tx.execute("UPDATE online_series SET favorite = 0 WHERE id = 2", []).unwrap();
        tx.execute("DROP TABLE mal_links", []).unwrap();
        assert!(migrate_in(&tx, 1, 2).is_err());
        drop(tx);
        assert_eq!(state(&conn, 21), (None, None, None));
        let favorite: i64 = conn.query_row("SELECT favorite FROM online_series WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(favorite, 1);
    }

    #[test]
    fn candidates_are_ranked_by_title_and_exclude_the_series_itself() {
        let card = |id: i64, title: &str| SeriesCard {
            id,
            extension_id: "e".into(),
            source_id: "s".into(),
            source_name: None,
            remote_id: id.to_string(),
            title: title.into(),
            has_cover: false,
            summary: None,
            author: None,
            genres: vec![],
            status: None,
            language: None,
            following: false,
            chapter_sort: "desc".into(),
            last_checked_at: None,
            last_update_at: None,
            favorite: false,
            new_count: 0,
        };
        let current = card(1, "Farol de Papel");
        let ranked = rank(&current, vec![card(1, "Farol de Papel"), card(3, "Jardim de Engrenagens"), card(4, "Farol de Papel (Colorido)"), card(5, "O Farol de Papel")]);
        let ids: Vec<i64> = ranked.iter().map(|c| c.series.id).collect();
        assert_eq!(ids, vec![4, 5]);
        assert_eq!(ranked[0].score, 100);
        assert_eq!(query_for("Farol de Papel [Oficial]"), "Farol de Papel");
    }
}
