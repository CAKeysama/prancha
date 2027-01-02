//! O que o Recap do ano lê do histórico (`reading_log.rs`): as obras, os capítulos e as leituras, sem contas. As contas
//! ficam em `packages/shared/src/domain/recap.ts`. Nada daqui sai do aparelho.

use std::collections::HashMap;

use rusqlite::Connection;
use serde::Serialize;

use crate::error::AppResult;
use crate::extensions::suggestions::ranking::canonical;

/// Uma HQ que ainda está na biblioteca, para a capa e as páginas.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Local {
    pub id: i64,
    /// `None` quando a HQ não tem miniatura.
    pub cover_rev: Option<i64>,
    /// Páginas que dá para mostrar como imagem. 0 nos PDFs e quando o arquivo sumiu.
    pub pages: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Genre {
    /// O nome único, sem acentos e em português ("acao").
    pub key: String,
    /// Como a fonte escreveu.
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub kind: String,
    pub title: String,
    pub author: Option<String>,
    pub genres: Vec<Genre>,
    /// A obra da fonte, se o Prancha ainda a conhece.
    pub series_id: Option<i64>,
    /// A fonte diz que a obra terminou.
    pub ended: bool,
    /// Capítulos que faltam ler. `None` quando não dá para saber.
    pub unread: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub title: String,
    pub number: Option<String>,
    pub local: Option<Local>,
}

/// Obra, item, início, fim, tempo lendo, páginas, chegou ao fim, fuso. Uma tupla porque são milhares por ano.
pub type Reading = (usize, usize, i64, i64, Option<i64>, Option<i64>, bool, Option<i64>);

#[derive(Debug, Serialize)]
pub struct History {
    pub works: Vec<Work>,
    pub items: Vec<Item>,
    /// Da mais antiga para a mais nova.
    pub readings: Vec<Reading>,
}

fn genres(json: &str) -> Vec<Genre> {
    let mut found: Vec<Genre> = Vec::new();
    for name in serde_json::from_str::<Vec<String>>(json).unwrap_or_default() {
        if let Some(key) = canonical(&name).filter(|key| found.iter().all(|genre| genre.key != *key)) {
            found.push(Genre { key, name });
        }
    }
    found
}

/// Capítulos sem leitura, contando uma vez só o mesmo número publicado por grupos diferentes.
const UNREAD: &str = "(SELECT count(DISTINCT coalesce(c.number, c.remote_id)) FROM online_chapters c WHERE c.series_id = o.id AND c.completed_at IS NULL
    AND NOT EXISTS (SELECT 1 FROM online_chapters d WHERE d.series_id = o.id AND d.number = c.number AND d.completed_at IS NOT NULL))";

pub fn history(conn: &Connection) -> AppResult<History> {
    let mut works = Vec::new();
    let mut work_at = HashMap::new();
    let mut series_of = HashMap::new();
    let mut statement = conn.prepare(&format!(
        "SELECT w.id, w.kind, w.title, w.author, w.genres, o.id, o.status, CASE WHEN o.id IS NULL THEN NULL ELSE {UNREAD} END
           FROM reading_works w
           LEFT JOIN online_series o ON w.kind = 'series' AND o.extension_id = json_extract(w.work_key, '$[1]')
                AND o.source_id = json_extract(w.work_key, '$[2]') AND o.remote_id = json_extract(w.work_key, '$[3]')
          ORDER BY w.id"
    ))?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let series_id: Option<i64> = r.get(5)?;
        work_at.insert(id, works.len());
        series_of.extend(series_id.map(|series| (id, series)));
        works.push(Work {
            kind: r.get(1)?,
            title: r.get(2)?,
            author: r.get(3)?,
            genres: genres(&r.get::<_, String>(4)?),
            series_id,
            ended: matches!(r.get::<_, Option<String>>(6)?.as_deref(), Some("completed" | "cancelled")),
            unread: r.get(7)?,
        });
    }

    let mut items: Vec<Item> = Vec::new();
    let mut item_at: HashMap<(i64, String), usize> = HashMap::new();
    let mut readings = Vec::new();
    let mut statement = conn.prepare(
        "SELECT work_id, item_key, item_title, item_number, started_at, ended_at, active_ms, pages, finished, utc_offset FROM reading_log ORDER BY started_at, id",
    )?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let work: i64 = r.get(0)?;
        let key: String = r.get(1)?;
        let item = match item_at.get(&(work, key.clone())) {
            Some(at) => *at,
            None => {
                items.push(Item { title: r.get(2)?, number: r.get(3)?, local: None });
                item_at.insert((work, key), items.len() - 1);
                items.len() - 1
            }
        };
        readings.push((work_at[&work], item, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?));
    }
    locate(conn, &item_at, &series_of, &mut items)?;
    Ok(History { works, items, readings })
}

/// Liga cada item à HQ que ainda está no aparelho: o capítulo baixado, ou o próprio arquivo.
fn locate(conn: &Connection, item_at: &HashMap<(i64, String), usize>, series_of: &HashMap<i64, i64>, items: &mut [Item]) -> AppResult<()> {
    const LOCAL: &str = "k.id, CASE WHEN k.cover_kind IN ('pending', 'placeholder') THEN NULL ELSE k.cover_rev END,
        CASE WHEN k.missing = 1 OR k.format = 'pdf' THEN 0 ELSE coalesce(k.page_count, 0) END";
    let local = |r: &rusqlite::Row, at: usize| -> rusqlite::Result<Local> { Ok(Local { id: r.get(at)?, cover_rev: r.get(at + 1)?, pages: r.get(at + 2)? }) };

    let mut files: HashMap<String, Local> = HashMap::new();
    let mut statement = conn.prepare(&format!("SELECT k.fingerprint, {LOCAL} FROM comics k WHERE k.fingerprint IN (SELECT item_key FROM reading_log)"))?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        files.insert(r.get(0)?, local(r, 1)?);
    }

    let mut chapters: HashMap<(i64, String), Local> = HashMap::new();
    let mut statement =
        conn.prepare(&format!("SELECT c.series_id, c.remote_id, {LOCAL} FROM online_chapters c JOIN comics k ON k.id = c.comic_id WHERE c.remote_id IN (SELECT item_key FROM reading_log)"))?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        chapters.insert((r.get(0)?, r.get(1)?), local(r, 2)?);
    }

    for ((work, key), at) in item_at {
        items[*at].local = match series_of.get(work) {
            Some(series) => chapters.get(&(*series, key.clone())).cloned(),
            None => files.get(key).cloned(),
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookmarks::Target;
    use crate::db;
    use crate::reading_log::{Entry, record};

    fn read(conn: &mut Connection, uid: &str, target: Target, at: i64) {
        let entry = Entry { uid: uid.into(), target, started_at: at, ended_at: at + 60_000, active_ms: 50_000, pages: 9, page_count: 9, finished: true, mode: None, utc_offset: -180 };
        record(conn, &entry).unwrap();
    }

    #[test]
    fn history_brings_works_chapters_and_what_is_still_on_the_device() {
        let mut conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            r#"INSERT INTO online_series (id, extension_id, source_id, remote_id, title, author, genres, status, favorite, created_at, updated_at) VALUES
                (1, 'e', 's', 'obra', 'Obra', 'Autora', '["Action", "Ação", "Manhwa", "Web Comic"]', 'completed', 1, 1, 1);
             INSERT INTO comics (id, path, file_name, format, fingerprint, title, page_count, cover_kind, cover_rev, added_at, updated_at) VALUES
                (1, '/1.cbz', '1.cbz', 'cbz', 'f1', 'Capítulo 1', 9, 'first_page', 3, 1, 1),
                (2, '/2.pdf', '2.pdf', 'pdf', 'f2', 'Avulsa', 30, 'placeholder', 1, 1, 1);
             INSERT INTO online_chapters (id, series_id, remote_id, title, number, sort_order, comic_id, completed_at) VALUES
                (11, 1, 'c1', 'Capítulo 1', '1', 1, 1, 5), (12, 1, 'c1-b', 'Capítulo 1', '1', 2, NULL, NULL),
                (13, 1, 'c2', 'Capítulo 2', '2', 3, NULL, NULL), (14, 1, 'c2-b', 'Capítulo 2', '2', 4, NULL, NULL);"#,
        )
        .unwrap();
        read(&mut conn, "b", Target::Chapter { id: 13 }, 200_000);
        read(&mut conn, "a", Target::Comic { id: 1 }, 100_000);
        read(&mut conn, "c", Target::Comic { id: 2 }, 300_000);
        read(&mut conn, "d", Target::Comic { id: 2 }, 400_000);

        let found = history(&conn).unwrap();
        assert_eq!(found.works.len(), 2);
        let work = &found.works[0];
        assert_eq!((work.series_id, work.ended, work.unread), (Some(1), true, Some(1)), "o mesmo número de outro grupo conta uma vez");
        assert_eq!(work.genres, [Genre { key: "acao".into(), name: "Action".into() }, Genre { key: "long strip".into(), name: "Manhwa".into() }]);
        assert_eq!((found.works[1].series_id, found.works[1].unread), (None, None));

        assert_eq!(found.readings.len(), 4);
        assert_eq!(found.readings[0], (0, 0, 100_000, 160_000, Some(50_000), Some(9), true, Some(-180)));
        assert_eq!(found.readings[2].1, found.readings[3].1, "reler é o mesmo item");
        assert_eq!(found.items[0].local, Some(Local { id: 1, cover_rev: Some(3), pages: 9 }));
        assert_eq!(found.items[1].local, None);
        assert_eq!(found.items[2].local, Some(Local { id: 2, cover_rev: None, pages: 0 }));
    }

    #[test]
    fn a_work_out_of_the_library_keeps_its_readings() {
        let mut conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO online_series (id, extension_id, source_id, remote_id, title, genres, favorite, created_at, updated_at) VALUES (1, 'e', 's', 'obra', 'Obra', '[]', 1, 1, 1);
             INSERT INTO online_chapters (id, series_id, remote_id, title, number, sort_order) VALUES (11, 1, 'c1', 'Capítulo 1', '1', 1);",
        )
        .unwrap();
        read(&mut conn, "a", Target::Chapter { id: 11 }, 100_000);
        conn.execute("DELETE FROM online_series", []).unwrap();
        let found = history(&conn).unwrap();
        assert_eq!((found.works[0].title.as_str(), found.works[0].series_id, found.readings.len()), ("Obra", None, 1));
    }
}
