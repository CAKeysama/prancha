//! Novidades (M21): os capítulos que chegaram depois da primeira sincronização das obras da biblioteca, do mais
//! recente para o mais antigo, para ler em sequência a partir de Notificações › Capítulos novos.
//!
//! "Chegou depois" é `first_seen_at` maior que o da primeira sincronização da obra: o histórico que já existia
//! quando a obra foi guardada não entra. Capítulos de grupos escondidos também não. Abrir, marcar como lido e
//! baixar usam os comandos de sempre; marcar como lido aqui é marcação manual e não vai ao MyAnimeList.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::sources::{self, CHAPTER_COLUMN_COUNT, CHAPTER_JOINS, ChapterView, HIDDEN_SQL, IN_LIBRARY};
use crate::db::now_ms;
use crate::error::AppResult;

const DEFAULT_LIMIT: usize = 60;
const MAX_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FeedState {
    #[default]
    All,
    /// Só os que ainda não foram lidos (lidos à mão ou no leitor saem).
    Unread,
    Read,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedQuery {
    #[serde(default)]
    pub state: FeedState,
    /// Só os que chegaram antes deste instante (a próxima página).
    pub before: Option<i64>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedItem {
    pub series_id: i64,
    pub series_title: String,
    pub series_has_cover: bool,
    pub source_name: Option<String>,
    /// Quando o Prancha viu o capítulo pela primeira vez.
    pub seen_at: i64,
    pub chapter: ChapterView,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedPage {
    pub items: Vec<FeedItem>,
    /// Passe em `before` para continuar. `None` quando acabou.
    pub next_cursor: Option<i64>,
}

/// O filtro em SQL. Os números entram direto no texto: são inteiros, nunca texto vindo de fora.
fn conditions(query: &FeedQuery) -> String {
    let mut sql = format!(
        "{IN_LIBRARY} AND NOT {HIDDEN_SQL}
         AND c.first_seen_at > (SELECT min(f.first_seen_at) FROM online_chapters f WHERE f.series_id = c.series_id)"
    );
    match query.state {
        FeedState::All => {}
        FeedState::Unread => sql.push_str(" AND (c.completed_at IS NULL OR c.manual_unread = 1)"),
        FeedState::Read => sql.push_str(" AND c.completed_at IS NOT NULL AND c.manual_unread = 0"),
    }
    if let Some(before) = query.before {
        sql.push_str(&format!(" AND c.first_seen_at < {before}"));
    }
    sql
}

/// Uma página de novidades. Os capítulos que chegaram juntos (a mesma sincronização) nunca ficam divididos entre
/// duas páginas: a página pode passar um pouco do limite para fechar o último grupo.
pub fn feed(conn: &Connection, query: &FeedQuery) -> AppResult<FeedPage> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let filter = conditions(query);
    let from = "FROM online_chapters c JOIN online_series o ON o.id = c.series_id";

    // O instante do último capítulo que cabe na página.
    let threshold: Option<i64> = conn
        .query_row(&format!("SELECT c.first_seen_at {from} WHERE {filter} ORDER BY c.first_seen_at DESC LIMIT 1 OFFSET {}", limit - 1), [], |r| r.get(0))
        .optional()?;
    let at_least = threshold.map(|at| format!(" AND c.first_seen_at >= {at}")).unwrap_or_default();
    let mut statement = conn.prepare(&format!(
        "SELECT {columns}, o.id, o.title, o.cover_url IS NOT NULL, s.name {from}
         {CHAPTER_JOINS}
         LEFT JOIN extension_sources s ON s.extension_id = o.extension_id AND s.source_id = o.source_id
         WHERE {filter}{at_least}
         ORDER BY c.first_seen_at DESC, o.title COLLATE NOCASE, c.series_id, c.sort_order DESC, c.id DESC",
        columns = sources::chapter_columns()
    ))?;
    let n = CHAPTER_COLUMN_COUNT;
    // ?1 não é usado; ?2 é o instante atual, pedido pelas colunas do capítulo.
    let items: Vec<FeedItem> = statement
        .query_map(params![Option::<i64>::None, now_ms()], |r| {
            let chapter = sources::chapter_from_row(r)?;
            Ok(FeedItem {
                series_id: r.get(n)?,
                series_title: r.get(n + 1)?,
                series_has_cover: r.get(n + 2)?,
                source_name: r.get(n + 3)?,
                seen_at: chapter.first_seen_at.unwrap_or(0),
                chapter,
            })
        })?
        .collect::<Result<_, _>>()?;

    let next_cursor = match threshold {
        None => None,
        Some(at) => {
            let more: bool = conn.query_row(&format!("SELECT EXISTS (SELECT 1 {from} WHERE {filter} AND c.first_seen_at < {at})"), [], |r| r.get(0))?;
            more.then_some(at)
        }
    };
    Ok(FeedPage { items, next_cursor })
}
