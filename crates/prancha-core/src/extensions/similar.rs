//! Obra parecida na biblioteca (M24): ao abrir uma obra online, avisa se a mesma obra já está guardada por outra
//! fonte ou como arquivos locais, para o progresso não ficar dividido. O aviso nunca bloqueia nada.
//!
//! Casa por título normalizado (sem acentos, maiúsculas e pontuação) ou pelo mesmo id do MyAnimeList, quando as
//! duas obras estão vinculadas. Um título que fica vazio depois de normalizado não casa com nada.

use rusqlite::{Connection, params};
use serde::Serialize;

use super::sources::{self, IN_LIBRARY};
use crate::error::AppResult;
use crate::text::fold;

/// Quantas obras parecidas aparecem no aviso.
const MAX_SIMILAR: usize = 5;

/// Chave de comparação: minúsculas, sem acentos, só letras e números separados por um espaço.
pub fn title_key(title: &str) -> String {
    fold(title).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Similar {
    /// Outra obra online guardada.
    Series { id: i64, title: String, source_name: Option<String>, chapters_read: usize, chapter_count: usize, by_mal: bool },
    /// HQs locais com a mesma série.
    Comics { series: String, count: i64, first_id: i64 },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SimilarReport {
    /// A obra aberta já está na biblioteca (favorita, acompanhada, numa coleção ou com leitura).
    pub in_library: bool,
    pub items: Vec<Similar>,
}

pub fn similar_in_library(conn: &Connection, id: i64) -> AppResult<SimilarReport> {
    let card = sources::card(conn, id)?;
    let in_library: bool = conn.query_row(&format!("SELECT {IN_LIBRARY} FROM online_series o WHERE o.id = ?1"), [id], |r| r.get(0))?;
    let key = title_key(&card.title);
    let mal_id: Option<i64> = conn
        .query_row(
            "SELECT l.mal_id FROM mal_links l WHERE l.extension_id = ?1 AND l.source_id = ?2 AND l.remote_id = ?3 AND l.mal_id IS NOT NULL",
            params![card.extension_id, card.source_id, card.remote_id],
            |r| r.get(0),
        )
        .unwrap_or(None);
    let mut items = Vec::new();

    let mut statement = conn.prepare(&format!(
        "SELECT o.id, o.title, s.name, l.mal_id FROM online_series o
         LEFT JOIN extension_sources s ON s.extension_id = o.extension_id AND s.source_id = o.source_id
         LEFT JOIN mal_links l ON l.extension_id = o.extension_id AND l.source_id = o.source_id AND l.remote_id = o.remote_id
         WHERE o.id <> ?1 AND {IN_LIBRARY}
         ORDER BY o.id"
    ))?;
    let rows: Vec<(i64, String, Option<String>, Option<i64>)> = statement.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    for (other, title, source_name, other_mal) in rows {
        let by_mal = mal_id.is_some() && other_mal == mal_id;
        if !by_mal && (key.is_empty() || title_key(&title) != key) {
            continue;
        }
        let view = sources::stored_series(conn, other)?;
        items.push(Similar::Series { id: other, title, source_name, chapters_read: view.reading.chapters_read, chapter_count: view.reading.chapter_count, by_mal });
        if items.len() == MAX_SIMILAR {
            break;
        }
    }

    if !key.is_empty() && items.len() < MAX_SIMILAR {
        let mut statement = conn.prepare("SELECT series, count(*), min(id) FROM comics WHERE series IS NOT NULL AND trim(series) <> '' GROUP BY series")?;
        let rows: Vec<(String, i64, i64)> = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        for (series, count, first_id) in rows {
            if title_key(&series) == key {
                items.push(Similar::Comics { series, count, first_id });
                if items.len() == MAX_SIMILAR {
                    break;
                }
            }
        }
    }
    Ok(SimilarReport { in_library, items })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_keys_ignore_case_accents_and_punctuation() {
        assert_eq!(title_key("Shingeki no Kyojin"), title_key("SHINGEKI  NO KYOJIN"));
        assert_eq!(title_key("Pokémon: Adventures!"), "pokemon adventures");
        assert_eq!(title_key("Re:Zero"), title_key("Re Zero"));
        assert_ne!(title_key("One Piece"), title_key("One Punch"));
        assert_eq!(title_key("?!…"), "");
        assert_eq!(title_key("   "), "");
    }
}
