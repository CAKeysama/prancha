//! Ações em lote na biblioteca (M26): a mesma ação para várias HQs e obras de uma vez.
//!
//! Cada ação é tudo ou nada: corre numa transação só e, se um item falhar (sumiu, coleção apagada), nada muda.
//! Marcar como lido aqui é uma marcação manual, como no menu de cada item: nada vai para o MyAnimeList.
//! Remover tira só do catálogo; os arquivos ficam no disco (para mandar à Lixeira, o menu de cada HQ).

use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::extensions::{downloads, sources};
use crate::library;
use crate::db::now_ms;

/// O que está selecionado: HQs da biblioteca e obras das fontes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    #[serde(default)]
    pub comics: Vec<i64>,
    #[serde(default)]
    pub series: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum BatchAction {
    Favorite { value: bool },
    Read { value: bool },
    AddToCollection { collection_id: i64 },
    Remove,
    /// Só obras: põe na fila os capítulos que ainda não estão na biblioteca (os de grupos escondidos ficam de fora).
    Download,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BatchOutcome {
    pub comics: usize,
    pub series: usize,
    /// Capítulos postos na fila, em `Download`.
    pub downloads: usize,
}

fn check_items(conn: &Connection, selection: &Selection) -> AppResult<()> {
    for id in &selection.comics {
        let found: Option<i64> = conn.query_row("SELECT id FROM comics WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if found.is_none() {
            return Err(AppError::user("not_found", "Um dos itens selecionados não está mais na biblioteca. Nada foi alterado."));
        }
    }
    for id in &selection.series {
        let found: Option<i64> = conn.query_row("SELECT id FROM online_series WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if found.is_none() {
            return Err(AppError::user("not_found", "Um dos itens selecionados não está mais na biblioteca. Nada foi alterado."));
        }
    }
    Ok(())
}

/// Aplica a ação a toda a seleção. Itens repetidos contam uma vez.
pub fn apply(core: &Arc<Core>, selection: &Selection, action: &BatchAction) -> AppResult<BatchOutcome> {
    let mut selection = selection.clone();
    for ids in [&mut selection.comics, &mut selection.series] {
        ids.sort_unstable();
        ids.dedup();
    }
    if selection.comics.is_empty() && selection.series.is_empty() {
        return Ok(BatchOutcome::default());
    }
    if *action == BatchAction::Download {
        return download(core, &selection);
    }

    let mut covers = Vec::new();
    {
        let mut conn = core.db();
        let tx = conn.transaction()?;
        check_items(&tx, &selection)?;
        let now = now_ms();
        match action {
            BatchAction::Favorite { value } => {
                for id in &selection.comics {
                    tx.execute("UPDATE comics SET favorite = ?1, updated_at = ?2 WHERE id = ?3", params![*value as i64, now, id])?;
                }
                for id in &selection.series {
                    tx.execute("UPDATE online_series SET favorite = ?2 WHERE id = ?1", params![id, value])?;
                }
            }
            BatchAction::Read { value } => {
                let status = if *value { "completed" } else { "unread" };
                for id in &selection.comics {
                    library::set_read_status(&tx, *id, status)?;
                }
                for id in &selection.series {
                    sources::set_series_read_in(&tx, *id, *value)?;
                }
            }
            BatchAction::AddToCollection { collection_id } => {
                let found: Option<i64> = tx.query_row("SELECT id FROM collections WHERE id = ?1", [collection_id], |r| r.get(0)).optional()?;
                if found.is_none() {
                    return Err(AppError::user("not_found", "Esta coleção não existe mais. Nada foi alterado."));
                }
                for id in &selection.comics {
                    tx.execute("INSERT OR IGNORE INTO comic_collections (comic_id, collection_id, added_at) VALUES (?1, ?2, ?3)", params![id, collection_id, now])?;
                }
                for id in &selection.series {
                    tx.execute("INSERT OR IGNORE INTO series_collections (series_id, collection_id, added_at) VALUES (?1, ?2, ?3)", params![id, collection_id, now])?;
                }
                tx.execute("UPDATE collections SET updated_at = ?1 WHERE id = ?2", params![now, collection_id])?;
            }
            BatchAction::Remove => {
                for id in &selection.comics {
                    covers.extend(library::file_info(&tx, *id)?.cover_file);
                    library::delete_comic(&tx, *id)?;
                }
                for id in &selection.series {
                    sources::forget_series_in(&tx, *id)?;
                }
            }
            BatchAction::Download => unreachable!("tratado acima"),
        }
        tx.commit()?;
    }

    // Depois de gravado: o que não é banco (capas, páginas em memória, obras que ficaram sem uso).
    if *action == BatchAction::Remove {
        for file in covers {
            let _ = std::fs::remove_file(core.paths.covers.join(file));
        }
        for id in &selection.comics {
            core.pages.forget_comic(*id);
        }
        let conn = core.db();
        for id in &selection.series {
            sources::remove_if_unused(core, &conn, *id)?;
        }
    }
    Ok(BatchOutcome { comics: selection.comics.len(), series: selection.series.len(), downloads: 0 })
}

fn download(core: &Arc<Core>, selection: &Selection) -> AppResult<BatchOutcome> {
    let chapters: Vec<i64> = {
        let conn = core.db();
        check_items(&conn, selection)?;
        let mut statement = conn.prepare(&format!(
            "SELECT c.id FROM online_chapters c WHERE c.series_id = ?1 AND NOT {} ORDER BY c.sort_order, c.id",
            sources::HIDDEN_SQL
        ))?;
        let mut all = Vec::new();
        for id in &selection.series {
            let rows: Vec<i64> = statement.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            all.extend(rows);
        }
        all
    };
    let created = downloads::enqueue(core, &chapters)?;
    Ok(BatchOutcome { comics: 0, series: selection.series.len(), downloads: created.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_arrive_as_the_interface_sends_them() {
        let action: BatchAction = serde_json::from_str(r#"{"kind":"addToCollection","collectionId":3}"#).unwrap();
        assert_eq!(action, BatchAction::AddToCollection { collection_id: 3 });
        let action: BatchAction = serde_json::from_str(r#"{"kind":"read","value":true}"#).unwrap();
        assert_eq!(action, BatchAction::Read { value: true });
        let selection: Selection = serde_json::from_str(r#"{"comics":[1,2]}"#).unwrap();
        assert_eq!((selection.comics, selection.series), (vec![1, 2], vec![]));
    }
}
