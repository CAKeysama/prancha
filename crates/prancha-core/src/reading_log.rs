//! Histórico de leitura, para o Recap do ano (migração 0018).
//!
//! Uma linha por leitura de um capítulo ou de uma HQ. Quem mede é o leitor (`packages/shared/src/domain/reading-log.ts`):
//! tempo lendo sem as pausas, páginas que passaram pela tela e modo. Ele grava a mesma leitura várias vezes enquanto ela
//! acontece, pelo `uid`, e por isso uma queda perde no máximo meio minuto.
//!
//! O histórico não aponta para as obras nem para os arquivos: leva uma ficha própria, que continua depois de a obra sair
//! da biblioteca. Não muda estado de leitura nem progresso. Com a conta do Prancha, ele se junta ao dos outros
//! aparelhos (sync/history.rs).

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use crate::bookmarks::{self, Target};
use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::text::fold;

pub(crate) const MODES: [&str; 5] = ["single", "double", "vertical", "webtoon", "guided"];
/// O maior fuso que existe, em minutos.
const MAX_OFFSET: i64 = 14 * 60;

/// O que o leitor mediu até agora numa leitura.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub uid: String,
    pub target: Target,
    pub started_at: i64,
    pub ended_at: i64,
    pub active_ms: i64,
    pub pages: i64,
    pub page_count: i64,
    pub finished: bool,
    pub mode: Option<String>,
    pub utc_offset: i64,
}

/// Endereço da obra `o` no histórico, em SQL. O mesmo da migração 0018.
const SERIES_KEY: &str = "json_array('série', o.extension_id, o.source_id, o.remote_id)";

struct Item {
    work: i64,
    key: String,
    title: String,
    number: Option<String>,
}

/// Grava a leitura, ou atualiza a que já tem este `uid`. Uma HQ baixada de uma fonte conta como o capítulo.
pub fn record(conn: &mut Connection, entry: &Entry) -> AppResult<()> {
    if entry.uid.is_empty() || entry.uid.len() > 64 || entry.started_at <= 0 || entry.ended_at < entry.started_at {
        return Err(AppError::user("invalid", "Leitura inválida."));
    }
    let tx = conn.transaction()?;
    let item = match bookmarks::resolve(&tx, entry.target)? {
        Target::Chapter { id } => chapter(&tx, id)?,
        Target::Comic { id } => comic(&tx, id)?,
    };
    let page_count = entry.page_count.max(0);
    tx.execute(
        "INSERT INTO reading_log (uid, work_id, item_key, item_title, item_number, started_at, ended_at, active_ms, pages, page_count, finished, mode, platform, utc_offset)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(uid) DO UPDATE SET ended_at = max(ended_at, excluded.ended_at), active_ms = max(active_ms, excluded.active_ms),
            pages = max(pages, excluded.pages), page_count = excluded.page_count, finished = max(finished, excluded.finished), mode = excluded.mode",
        params![
            entry.uid,
            item.work,
            item.key,
            item.title,
            item.number,
            entry.started_at,
            entry.ended_at,
            entry.active_ms.clamp(0, entry.ended_at - entry.started_at),
            entry.pages.clamp(0, page_count),
            page_count,
            entry.finished,
            entry.mode.as_deref().filter(|mode| MODES.contains(mode)),
            std::env::consts::OS,
            entry.utc_offset.clamp(-MAX_OFFSET, MAX_OFFSET),
        ],
    )?;
    tx.commit()?;
    Ok(())
}

/// A ficha da obra de uma fonte. O que a fonte deixou de informar fica como estava.
fn series_work(conn: &Connection, series_id: i64) -> AppResult<i64> {
    Ok(conn.query_row(
        &format!(
            "INSERT INTO reading_works (kind, work_key, title, author, genres, language, source_name, cover_url, updated_at)
             SELECT 'series', {SERIES_KEY}, o.title, o.author, o.genres, o.language,
                    (SELECT s.name FROM extension_sources s WHERE s.extension_id = o.extension_id AND s.source_id = o.source_id), o.cover_url, ?2
               FROM online_series o WHERE o.id = ?1
             ON CONFLICT(work_key) DO UPDATE SET title = excluded.title, author = coalesce(excluded.author, author),
                genres = CASE WHEN excluded.genres = '[]' THEN genres ELSE excluded.genres END, language = coalesce(excluded.language, language),
                source_name = coalesce(excluded.source_name, source_name), cover_url = coalesce(excluded.cover_url, cover_url), updated_at = excluded.updated_at
             RETURNING id"
        ),
        params![series_id, now_ms()],
        |r| r.get(0),
    )?)
}

fn chapter(conn: &Connection, id: i64) -> AppResult<Item> {
    let (series, key, title, number): (i64, String, String, Option<String>) =
        conn.query_row("SELECT series_id, remote_id, title, number FROM online_chapters WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    Ok(Item { work: series_work(conn, series)?, key, title, number })
}

/// HQs da mesma série são uma obra só, como no Recap de quem lê por fonte.
fn comic(conn: &Connection, id: i64) -> AppResult<Item> {
    let (key, title, series, number, author): (String, String, Option<String>, Option<String>, Option<String>) = conn.query_row(
        "SELECT fingerprint, title, nullif(trim(series), ''), coalesce(issue_number, volume), coalesce(nullif(trim(writer), ''), nullif(trim(artist), '')) FROM comics WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let (kind, value) = match &series {
        Some(series) => ("coleção", fold(series)),
        None => ("arquivo", key.clone()),
    };
    let work = conn.query_row(
        "INSERT INTO reading_works (kind, work_key, title, author, updated_at) VALUES ('comic', json_array(?1, ?2), ?3, ?4, ?5)
         ON CONFLICT(work_key) DO UPDATE SET title = excluded.title, author = coalesce(excluded.author, author), updated_at = excluded.updated_at
         RETURNING id",
        params![kind, value, series.as_ref().unwrap_or(&title), author, now_ms()],
        |r| r.get(0),
    )?;
    Ok(Item { work, key, title, number })
}

fn work_of(conn: &Connection, series_id: i64) -> AppResult<Option<i64>> {
    Ok(conn.query_row(&format!("SELECT w.id FROM reading_works w JOIN online_series o ON w.work_key = {SERIES_KEY} WHERE o.id = ?1"), [series_id], |r| r.get(0)).optional()?)
}

/// A obra trocou de fonte: as leituras da antiga passam para a nova, e o Recap vê uma obra só.
pub fn carry(conn: &Connection, from: i64, to: i64) -> AppResult<()> {
    let Some(old) = work_of(conn, from)? else { return Ok(()) };
    let new = series_work(conn, to)?;
    conn.execute("UPDATE reading_log SET work_id = ?2 WHERE work_id = ?1", params![old, new])?;
    conn.execute("DELETE FROM reading_works WHERE id = ?1", [old])?;
    Ok(())
}

/// Uma obra bloqueada não fica nem no histórico.
pub fn forget(conn: &Connection, extension_id: &str, source_id: &str, remote_id: &str) -> AppResult<()> {
    let address: String = conn.query_row("SELECT json_array('série', ?1, ?2, ?3)", [extension_id, source_id, remote_id], |r| r.get(0))?;
    crate::sync::history_gone(conn, Some(&address))?;
    conn.execute("DELETE FROM reading_works WHERE work_key = ?1", [address])?;
    Ok(())
}

/// Apaga o histórico todo, aqui e na conta. Estado de leitura, progresso e a sessão aberta agora não mudam.
pub fn clear(conn: &mut Connection) -> AppResult<()> {
    let tx = conn.transaction()?;
    crate::sync::history_gone(&tx, None)?;
    tx.execute("DELETE FROM reading_works", [])?;
    tx.execute("DELETE FROM reading_sessions WHERE ended_at IS NOT NULL", [])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::extensions::{migrate, reading, sources};

    fn entry(uid: &str, target: Target) -> Entry {
        Entry { uid: uid.into(), target, started_at: 1_000, ended_at: 61_000, active_ms: 40_000, pages: 5, page_count: 20, finished: false, mode: Some("webtoon".into()), utc_offset: -180 }
    }

    /// Duas obras de fonte com um capítulo cada (o 11 foi baixado e é a HQ 1), e três HQs, duas da mesma série.
    fn library() -> Connection {
        let conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO online_series (id, extension_id, source_id, remote_id, title, author, genres, favorite, created_at, updated_at) VALUES
                (1, 'e', 's', 'obra', 'Obra', 'Autora', '[\"Drama\"]', 1, 1, 1), (2, 'e', 's2', 'obra-b', 'Obra (outra fonte)', NULL, '[]', 1, 1, 1);
             INSERT INTO comics (id, path, file_name, format, fingerprint, title, series, issue_number, writer, added_at, updated_at) VALUES
                (1, '/1.cbz', '1.cbz', 'cbz', 'f1', 'Capítulo 1', NULL, NULL, NULL, 1, 1),
                (2, '/2.cbz', '2.cbz', 'cbz', 'f2', 'Herói 1', 'Herói', '1', 'Roteirista', 1, 1),
                (3, '/3.cbz', '3.cbz', 'cbz', 'f3', 'Herói 2', 'HEROI', '2', NULL, 1, 1),
                (4, '/4.pdf', '4.pdf', 'pdf', 'f4', 'Avulsa', '', NULL, NULL, 1, 1);
             INSERT INTO online_chapters (id, series_id, remote_id, title, number, sort_order, comic_id) VALUES (11, 1, 'c1', 'Capítulo 1', '1', 1, 1), (21, 2, 'x1', 'Cap. 1', '1', 1, NULL);",
        )
        .unwrap();
        conn
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn recording_again_updates_the_same_reading_and_never_goes_back() {
        let mut conn = library();
        let first = entry("a", Target::Chapter { id: 11 });
        record(&mut conn, &first).unwrap();
        record(&mut conn, &Entry { ended_at: 200_000, active_ms: 90_000, pages: 20, finished: true, ..first.clone() }).unwrap();
        record(&mut conn, &first).unwrap();
        let row: (i64, i64, i64, bool, String, String, i64) =
            conn.query_row("SELECT ended_at, active_ms, pages, finished, mode, platform, utc_offset FROM reading_log", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).unwrap();
        assert_eq!(row, (200_000, 90_000, 20, true, "webtoon".into(), std::env::consts::OS.into(), -180));
    }

    /// O objeto que `reading-log.ts` manda.
    #[test]
    fn the_reader_sends_what_this_understands() {
        let mut conn = library();
        let sent = r#"{"uid":"5f0c","target":{"kind":"comic","id":2},"startedAt":1000,"endedAt":9000,"activeMs":8000,"pages":2,"pageCount":5,"finished":false,"mode":"guided","utcOffset":-180}"#;
        record(&mut conn, &serde_json::from_str(sent).unwrap()).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_log WHERE item_key = 'f2' AND item_number = '1' AND mode = 'guided' AND active_ms = 8000"), 1);
    }

    #[test]
    fn impossible_numbers_are_cut_or_refused() {
        let mut conn = library();
        let base = entry("a", Target::Comic { id: 4 });
        record(&mut conn, &Entry { active_ms: i64::MAX, pages: 99, mode: Some("outro".into()), ..base.clone() }).unwrap();
        let row: (i64, i64, Option<String>) = conn.query_row("SELECT active_ms, pages, mode FROM reading_log", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(row, (60_000, 20, None));
        assert!(record(&mut conn, &Entry { uid: "b".into(), ended_at: 1, ..base.clone() }).is_err());
        assert!(record(&mut conn, &Entry { uid: String::new(), ..base.clone() }).is_err());
        assert!(record(&mut conn, &entry("c", Target::Chapter { id: 999 })).is_err());
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_log"), 1);
    }

    #[test]
    fn downloaded_chapters_count_as_the_work_and_comics_group_by_series() {
        let mut conn = library();
        for (uid, target) in [("a", Target::Comic { id: 1 }), ("b", Target::Chapter { id: 11 }), ("c", Target::Comic { id: 2 }), ("d", Target::Comic { id: 3 }), ("e", Target::Comic { id: 4 })] {
            record(&mut conn, &entry(uid, target)).unwrap();
        }
        let works: Vec<(String, String, Option<String>, String, i64)> = conn
            .prepare("SELECT w.kind, w.title, w.author, w.genres, count(*) FROM reading_works w JOIN reading_log l ON l.work_id = w.id GROUP BY w.id ORDER BY w.id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            works,
            [
                ("series".into(), "Obra".into(), Some("Autora".into()), "[\"Drama\"]".into(), 2),
                ("comic".into(), "HEROI".into(), Some("Roteirista".into()), "[]".into(), 2),
                ("comic".into(), "Avulsa".into(), None, "[]".into(), 1),
            ]
        );
    }

    #[test]
    fn leaving_the_library_keeps_the_history() {
        let mut conn = library();
        record(&mut conn, &entry("a", Target::Chapter { id: 21 })).unwrap();
        record(&mut conn, &entry("b", Target::Comic { id: 4 })).unwrap();
        sources::forget_series_in(&conn, 2).unwrap();
        conn.execute("DELETE FROM online_series WHERE id = 2", []).unwrap();
        conn.execute("DELETE FROM comics WHERE id = 4", []).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_log l JOIN reading_works w ON w.id = l.work_id"), 2);
    }

    #[test]
    fn switching_source_joins_the_two_histories() {
        let mut conn = library();
        record(&mut conn, &entry("a", Target::Chapter { id: 11 })).unwrap();
        record(&mut conn, &entry("b", Target::Chapter { id: 21 })).unwrap();
        migrate::migrate_in(&conn, 1, 2).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_works"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_log l JOIN reading_works w ON w.id = l.work_id WHERE w.title = 'Obra (outra fonte)'"), 2);
    }

    #[test]
    fn a_new_address_takes_the_history_along() {
        let mut conn = library();
        record(&mut conn, &entry("a", Target::Chapter { id: 11 })).unwrap();
        conn.execute("UPDATE online_chapters SET remote_id = 's:/c1' WHERE id = 11", []).unwrap();
        conn.execute("UPDATE online_series SET remote_id = 's:/obra' WHERE id = 1", []).unwrap();
        record(&mut conn, &entry("b", Target::Chapter { id: 11 })).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_works"), 1);
        assert_eq!(count(&conn, "SELECT count(DISTINCT item_key) FROM reading_log"), 1);

        // A obra com o endereço novo já tinha leituras: as duas viram uma.
        record(&mut conn, &entry("c", Target::Chapter { id: 21 })).unwrap();
        conn.execute("DELETE FROM online_series WHERE id = 1", []).unwrap();
        conn.execute("UPDATE online_series SET source_id = 's', remote_id = 's:/obra' WHERE id = 2", []).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_works"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_log"), 3);
    }

    #[test]
    fn clearing_the_history_keeps_what_was_read_and_forgetting_takes_one_work() {
        let mut conn = library();
        reading::start(&mut conn, 11).unwrap();
        reading::complete(&mut conn, 11).unwrap();
        reading::start(&mut conn, 21).unwrap();
        record(&mut conn, &entry("a", Target::Chapter { id: 11 })).unwrap();
        record(&mut conn, &entry("b", Target::Chapter { id: 21 })).unwrap();
        forget(&conn, "e", "s", "obra").unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_log"), 1);
        clear(&mut conn).unwrap();
        assert_eq!(count(&conn, "SELECT (SELECT count(*) FROM reading_log) + (SELECT count(*) FROM reading_works)"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM reading_sessions"), 1, "a sessão aberta agora continua");
        assert_eq!(count(&conn, "SELECT count(*) FROM online_chapters WHERE completed_at IS NOT NULL"), 1);
    }
}
