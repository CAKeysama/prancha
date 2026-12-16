//! Marcadores de página (M15). A tecla B no leitor marca ou desmarca a página; a lista aparece no índice de páginas,
//! nos detalhes da HQ e na página da obra.
//!
//! Um marcador aponta para uma HQ da biblioteca ou para um capítulo online. A HQ que veio do download de um capítulo
//! marca o capítulo (ver `resolve`): o marcador continua lá depois do download, da exclusão do arquivo baixado e da
//! religação do arquivo. Se a obra sair da biblioteca e o arquivo baixado ficar, um gatilho passa os marcadores para
//! a HQ (migração 0015).

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::extensions::sources::HIDDEN_SQL;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Target {
    /// Uma HQ da biblioteca.
    Comic { id: i64 },
    /// Um capítulo de uma obra online, baixado ou não.
    Chapter { id: i64 },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub id: i64,
    pub page_index: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeriesBookmark {
    pub id: i64,
    pub chapter_id: i64,
    pub chapter_title: String,
    pub chapter_number: Option<String>,
    pub page_index: i64,
    pub created_at: i64,
}

/// Onde o marcador fica guardado. A HQ baixada de um capítulo vira o capítulo; o que não existe é `NotFound`.
pub fn resolve(conn: &Connection, target: Target) -> AppResult<Target> {
    match target {
        Target::Comic { id } => {
            let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM comics WHERE id = ?1)", [id], |r| r.get(0))?;
            if !exists {
                return Err(AppError::NotFound);
            }
            let chapter: Option<i64> = conn.query_row("SELECT id FROM online_chapters WHERE comic_id = ?1 ORDER BY id LIMIT 1", [id], |r| r.get(0)).optional()?;
            Ok(chapter.map_or(target, |id| Target::Chapter { id }))
        }
        Target::Chapter { id } => {
            let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM online_chapters WHERE id = ?1)", [id], |r| r.get(0))?;
            if exists { Ok(target) } else { Err(AppError::NotFound) }
        }
    }
}

/// Coluna e id do alvo já resolvido.
fn column(target: Target) -> (&'static str, i64) {
    match target {
        Target::Comic { id } => ("comic_id", id),
        Target::Chapter { id } => ("chapter_id", id),
    }
}

/// Marcadores de uma HQ ou de um capítulo, em ordem de página.
pub fn list(conn: &Connection, target: Target) -> AppResult<Vec<Bookmark>> {
    let (column, id) = column(resolve(conn, target)?);
    let mut statement = conn.prepare(&format!("SELECT id, page_index, created_at FROM bookmarks WHERE {column} = ?1 ORDER BY page_index"))?;
    let rows = statement.query_map([id], |r| Ok(Bookmark { id: r.get(0)?, page_index: r.get(1)?, created_at: r.get(2)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Marca a página, ou desmarca se já estava marcada. Devolve se a página ficou marcada.
pub fn toggle(conn: &Connection, target: Target, page_index: i64) -> AppResult<bool> {
    if page_index < 0 {
        return Err(AppError::user("invalid_page", "Esta página não existe."));
    }
    let (column, id) = column(resolve(conn, target)?);
    let removed = conn.execute(&format!("DELETE FROM bookmarks WHERE {column} = ?1 AND page_index = ?2"), params![id, page_index])?;
    if removed > 0 {
        return Ok(false);
    }
    conn.execute(&format!("INSERT INTO bookmarks ({column}, page_index, created_at) VALUES (?1, ?2, ?3)"), params![id, page_index, now_ms()])?;
    Ok(true)
}

/// Apaga um marcador pela lista. Um que já não existe não é erro.
pub fn remove(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM bookmarks WHERE id = ?1", [id])?;
    Ok(())
}

/// Marcadores de todos os capítulos de uma obra, na ordem dos capítulos. Grupos escondidos ficam de fora, como na lista.
pub fn of_series(conn: &Connection, series_id: i64) -> AppResult<Vec<SeriesBookmark>> {
    let mut statement = conn.prepare(&format!(
        "SELECT b.id, c.id, c.title, c.number, b.page_index, b.created_at
           FROM bookmarks b JOIN online_chapters c ON c.id = b.chapter_id
          WHERE c.series_id = ?1 AND NOT {HIDDEN_SQL}
          ORDER BY c.sort_order, c.id, b.page_index"
    ))?;
    let rows = statement.query_map([series_id], |r| {
        Ok(SeriesBookmark { id: r.get(0)?, chapter_id: r.get(1)?, chapter_title: r.get(2)?, chapter_number: r.get(3)?, page_index: r.get(4)?, created_at: r.get(5)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_comes_tagged_from_the_interface() {
        let comic: Target = serde_json::from_str(r#"{"kind":"comic","id":3}"#).unwrap();
        let chapter: Target = serde_json::from_str(r#"{"kind":"chapter","id":9}"#).unwrap();
        assert_eq!(comic, Target::Comic { id: 3 });
        assert_eq!(chapter, Target::Chapter { id: 9 });
    }
}
