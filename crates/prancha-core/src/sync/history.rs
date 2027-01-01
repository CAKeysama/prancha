//! O histórico de leitura na conta: uma conta, um Recap, igual em todos os aparelhos.
//!
//! Separado do resto da sincronização, com as próprias funções na nuvem (supabase/migrations/20270101235000_history.sql):
//! uma leitura é só acrescentada, não tem conflito de estado e nunca mexe na biblioteca. Cada uma tem um `uid` do aparelho
//! onde aconteceu, então recebê-la de novo atualiza a mesma linha de `reading_log`, e nada conta duas vezes.
//!
//! Sobem também as HQs da pessoa, pelo título: sem elas o Recap não seria o mesmo. Nenhum arquivo, página ou imagem sobe.
//! Quem não quer desliga `sync.history`, e o Recap daquele aparelho fica só com o que foi lido nele.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::{PULL_LIMIT, Remote, apply::quietly, hex16, push::batches};
use crate::account::{Account, CallError, api::ApiError};
use crate::db::now_ms;
use crate::error::AppResult;
use crate::extensions::address;

/// A chave do histórico todo, ao apagar.
const EVERYTHING: &str = "00000000000000000000000000000000";
/// Uma leitura aberta muda a cada meio minuto: ela sobe quando termina, ou depois deste tempo parada.
const SETTLE_MS: i64 = 2 * 60 * 1000;
/// Por ciclo. O que sobrar vai no próximo.
const MAX_READINGS: usize = 5000;

/// A chave da obra na nuvem, pelo endereço dela no histórico (`reading_works.work_key`).
fn work_key(address: &str) -> String {
    hex16(blake3::hash(address.as_bytes()))
}

fn enabled(conn: &Connection) -> AppResult<bool> {
    Ok(Account::is_signed_in(conn)? && crate::library::get_setting(conn, "sync.history")? != Some(Value::Bool(false)))
}

/// Recebe e envia.
pub(super) fn cycle(remote: &dyn Remote, conn: &mut Connection) -> Result<(), CallError> {
    if !enabled(conn)? {
        // Ligar de novo recomeça do zero, e o que foi apagado enquanto isso era só deste aparelho.
        forget_remote(conn)?;
        return Ok(());
    }
    match pull(remote, conn).and_then(|()| send(remote, conn)) {
        // A nuvem ainda não tem o histórico: o Recap continua só deste aparelho, e as leituras esperam.
        Err(CallError::Api(ApiError::Missing)) => Ok(()),
        other => other,
    }
}

/// O que veio da conta deixa de valer: a próxima entrada recebe tudo e confere tudo o que há aqui.
pub(crate) fn forget_remote(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "DELETE FROM sync_history_works; DELETE FROM sync_history_waiting; DELETE FROM sync_history_gone;
         UPDATE reading_log SET unsent = 1 WHERE unsent = 0;
         UPDATE sync_state SET history_cursor = 0 WHERE history_cursor <> 0;",
    )?;
    Ok(())
}

/// A pessoa apagou o histórico (`None`) ou uma obra saiu dele: os outros aparelhos da conta também apagam.
pub(crate) fn gone(conn: &Connection, address: Option<&str>) -> AppResult<()> {
    if enabled(conn)? {
        remember_gone(conn, &address.map_or_else(|| EVERYTHING.to_string(), work_key), now_ms(), false)?;
    }
    Ok(())
}

fn remember_gone(conn: &Connection, key: &str, at: i64, sent: bool) -> AppResult<()> {
    conn.execute(
        "INSERT INTO sync_history_gone (key, gone_at, sent) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET sent = CASE WHEN excluded.gone_at >= gone_at THEN excluded.sent ELSE sent END, gone_at = max(gone_at, excluded.gone_at)",
        params![key, at, sent],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Recebimento
// ---------------------------------------------------------------------------

fn pull(remote: &dyn Remote, conn: &mut Connection) -> Result<(), CallError> {
    let mut since: i64 = conn.query_row("SELECT history_cursor FROM sync_state WHERE id = 1", [], |r| r.get(0))?;
    loop {
        let page = remote.history_pull(since, PULL_LIMIT)?;
        let next = page["next"].as_i64().unwrap_or(since);
        let tx = conn.transaction()?;
        quietly(&tx, || {
            for item in page["changes"].as_array().into_iter().flatten() {
                receive(&tx, item)?;
            }
            Ok(())
        })?;
        tx.execute("UPDATE sync_state SET history_cursor = ?1 WHERE id = 1", [next])?;
        tx.commit()?;
        let more = page["more"].as_bool() == Some(true) && next > since;
        since = next;
        if !more {
            return Ok(());
        }
    }
}

fn receive(conn: &Connection, item: &Value) -> AppResult<()> {
    match item["t"].as_str() {
        Some("work") => {
            let (Some(key), Some(address)) = (item["key"].as_str(), item["address"].as_str()) else { return Ok(()) };
            if work_key(address) != key {
                return Ok(());
            }
            conn.execute("INSERT INTO sync_history_works (key, data) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET data = excluded.data", params![key, item.to_string()])?;
            let known: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM reading_works WHERE work_key = ?1)", [address], |r| r.get(0))?;
            if known {
                store_work(conn, item)?;
            }
            let waiting: Vec<String> = {
                let mut statement = conn.prepare("SELECT data FROM sync_history_waiting WHERE work = ?1")?;
                statement.query_map([key], |r| r.get(0))?.collect::<Result<_, _>>()?
            };
            for data in &waiting {
                store_reading(conn, &serde_json::from_str(data).unwrap_or(Value::Null))?;
            }
            conn.execute("DELETE FROM sync_history_waiting WHERE work = ?1", [key])?;
            Ok(())
        }
        Some("reading") => store_reading(conn, item),
        Some("gone") => {
            let (Some(key), Some(at)) = (item["work"].as_str(), item["at"].as_i64()) else { return Ok(()) };
            remember_gone(conn, key, at, true)?;
            erase(conn, key, at)
        }
        _ => Ok(()),
    }
}

/// Apaga daqui o que foi apagado em outro aparelho.
fn erase(conn: &Connection, key: &str, at: i64) -> AppResult<()> {
    let works: Vec<(i64, String)> = {
        let mut statement = conn.prepare("SELECT id, work_key FROM reading_works")?;
        statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?
    };
    for (id, address) in works {
        if key == EVERYTHING || work_key(&address) == key {
            conn.execute("DELETE FROM reading_log WHERE work_id = ?1 AND started_at <= ?2", params![id, at])?;
            conn.execute("DELETE FROM reading_works WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM reading_log WHERE work_id = ?1)", [id])?;
        }
    }
    Ok(())
}

/// A ficha da obra: a mais nova vence, e o que ela não sabe não apaga o que já se sabia aqui.
fn store_work(conn: &Connection, work: &Value) -> AppResult<i64> {
    let genres = if work["genres"].is_array() { work["genres"].to_string() } else { "[]".into() };
    Ok(conn.query_row(
        "INSERT INTO reading_works (kind, work_key, title, author, genres, cover_url, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(work_key) DO UPDATE SET
            title = CASE WHEN excluded.updated_at > updated_at THEN excluded.title ELSE title END,
            author = CASE WHEN excluded.updated_at > updated_at THEN coalesce(excluded.author, author) ELSE coalesce(author, excluded.author) END,
            genres = CASE WHEN excluded.genres <> '[]' AND (excluded.updated_at > updated_at OR genres = '[]') THEN excluded.genres ELSE genres END,
            cover_url = coalesce(cover_url, excluded.cover_url), updated_at = max(updated_at, excluded.updated_at)
         RETURNING id",
        params![
            if work["kind"] == "comic" { "comic" } else { "series" },
            work["address"].as_str(),
            work["title"].as_str().unwrap_or_default(),
            work["author"].as_str(),
            genres,
            work["cover_url"].as_str(),
            work["at"].as_i64().unwrap_or(0),
        ],
        |r| r.get(0),
    )?)
}

fn store_reading(conn: &Connection, reading: &Value) -> AppResult<()> {
    let (Some(uid), Some(key), Some(item), Some(started), Some(ended)) =
        (reading["uid"].as_str(), reading["work"].as_str(), reading["item"].as_str(), reading["started_at"].as_i64(), reading["ended_at"].as_i64())
    else {
        return Ok(());
    };
    let gone: i64 = conn.query_row("SELECT coalesce(max(gone_at), 0) FROM sync_history_gone WHERE key IN (?1, ?2)", [key, EVERYTHING], |r| r.get(0))?;
    if started <= gone {
        return Ok(());
    }
    let Some(work) = conn.query_row("SELECT data FROM sync_history_works WHERE key = ?1", [key], |r| r.get::<_, String>(0)).optional()? else {
        conn.execute("INSERT INTO sync_history_waiting (uid, work, data) VALUES (?1, ?2, ?3) ON CONFLICT(uid) DO UPDATE SET work = excluded.work, data = excluded.data", params![uid, key, reading.to_string()])?;
        return Ok(());
    };
    let work: Value = serde_json::from_str(&work).unwrap_or(Value::Null);
    let blocked: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM blocked_series WHERE json_array('série', extension_id, source_id, remote_id) = ?1)",
        [work["address"].as_str()],
        |r| r.get(0),
    )?;
    if blocked {
        return Ok(());
    }
    let known: Option<i64> = conn.query_row("SELECT id FROM reading_works WHERE work_key = ?1", [work["address"].as_str()], |r| r.get(0)).optional()?;
    let work = known.map_or_else(|| store_work(conn, &work), Ok)?;
    let before: Option<i64> = conn.query_row("SELECT work_id FROM reading_log WHERE uid = ?1", [uid], |r| r.get(0)).optional()?;
    // A mesma regra de `reading_log::record` e da nuvem: a leitura só cresce, e a troca de obra mais nova vence.
    conn.execute(
        "INSERT INTO reading_log (uid, work_id, item_key, item_title, item_number, started_at, ended_at, active_ms, pages, page_count, finished, mode, platform, utc_offset, moved_at, unsent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0)
         ON CONFLICT(uid) DO UPDATE SET ended_at = max(ended_at, excluded.ended_at),
            active_ms = max(coalesce(active_ms, excluded.active_ms), coalesce(excluded.active_ms, active_ms)),
            pages = max(coalesce(pages, excluded.pages), coalesce(excluded.pages, pages)),
            page_count = coalesce(page_count, excluded.page_count), finished = max(finished, excluded.finished), mode = coalesce(mode, excluded.mode),
            work_id = CASE WHEN excluded.moved_at > moved_at THEN excluded.work_id ELSE work_id END,
            item_key = CASE WHEN excluded.moved_at > moved_at THEN excluded.item_key ELSE item_key END,
            item_title = CASE WHEN excluded.moved_at > moved_at THEN excluded.item_title ELSE item_title END,
            item_number = CASE WHEN excluded.moved_at > moved_at THEN excluded.item_number ELSE item_number END,
            moved_at = max(moved_at, excluded.moved_at)",
        params![
            uid,
            work,
            item,
            reading["title"].as_str().unwrap_or_default(),
            reading["number"].as_str(),
            started,
            ended.max(started),
            reading["active_ms"].as_i64(),
            reading["pages"].as_i64(),
            reading["page_count"].as_i64(),
            reading["finished"].as_bool().unwrap_or(false),
            reading["mode"].as_str().filter(|mode| crate::reading_log::MODES.contains(mode)),
            reading["platform"].as_str(),
            reading["utc_offset"].as_i64(),
            reading["moved_at"].as_i64().unwrap_or(0),
        ],
    )?;
    // A obra que perdeu a última leitura na troca de fonte sai.
    if let Some(before) = before.filter(|before| *before != work) {
        conn.execute("DELETE FROM reading_works WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM reading_log WHERE work_id = ?1)", [before])?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Envio
// ---------------------------------------------------------------------------

fn send(remote: &dyn Remote, conn: &mut Connection) -> Result<(), CallError> {
    let gone: Vec<(String, i64)> = {
        let mut statement = conn.prepare("SELECT key, gone_at FROM sync_history_gone WHERE sent = 0")?;
        statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?
    };
    let (changes, sent) = outgoing(conn)?;
    // Primeiro, e em envio separado, o que foi apagado: ao apagar, a nuvem tira também as fichas ainda sem leitura.
    let gone_changes = gone.iter().map(|(key, at)| json!({ "t": "gone", "work": key, "at": at })).collect();
    for batch in batches(gone_changes).into_iter().chain(batches(changes)) {
        remote.history_push(&batch)?;
    }
    let tx = conn.transaction()?;
    for (key, at) in gone {
        tx.execute("UPDATE sync_history_gone SET sent = 1 WHERE key = ?1 AND gone_at = ?2", params![key, at])?;
    }
    for (id, unsent) in sent {
        // Mudou durante o envio: continua na fila.
        tx.execute("UPDATE reading_log SET unsent = 0 WHERE id = ?1 AND unsent = ?2", [id, unsent])?;
    }
    tx.commit()?;
    Ok(())
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// As fichas e as leituras que faltam subir, e quais são elas. Cada ficha vai logo antes das leituras da obra.
fn outgoing(conn: &Connection) -> AppResult<(Vec<Value>, Vec<(i64, i64)>)> {
    let native = super::push::native_extensions(conn)?;
    let mut changes: Vec<Value> = Vec::new();
    let mut sent = Vec::new();
    // A obra de agora e a chave dela. `None`: ela não pode subir.
    let mut current: (i64, Option<String>) = (-1, None);
    let mut statement = conn.prepare(
        "SELECT w.id, w.kind, w.work_key, w.title, w.author, w.genres, w.cover_url, w.updated_at,
                l.id, l.unsent, l.uid, l.item_key, l.item_title, l.item_number, l.started_at, l.ended_at, l.active_ms, l.pages, l.page_count, l.finished, l.mode, l.platform, l.utc_offset, l.moved_at
           FROM reading_log l JOIN reading_works w ON w.id = l.work_id
          WHERE l.unsent > 0 AND (l.finished = 1 OR l.ended_at < ?1) ORDER BY w.id, l.started_at",
    )?;
    let mut rows = statement.query([now_ms() - SETTLE_MS])?;
    while let Some(r) = rows.next()? {
        if sent.len() >= MAX_READINGS {
            break;
        }
        let work: i64 = r.get(0)?;
        if current.0 != work {
            let (kind, address, title): (String, String, String) = (r.get(1)?, r.get(2)?, r.get(3)?);
            let key = work_key(&address);
            let allowed = portable(&kind, &address, &native) && !title.trim().is_empty();
            current = (work, allowed.then(|| key.clone()));
            if allowed {
                let genres: Value = serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(json!([]));
                let genres: Vec<String> = genres.as_array().into_iter().flatten().filter_map(Value::as_str).take(30).map(|genre| clip(genre, 60)).collect();
                changes.push(json!({
                    "t": "work", "key": key, "kind": kind, "address": address, "title": clip(&title, 512),
                    "author": r.get::<_, Option<String>>(4)?.filter(|author| !author.is_empty()).map(|author| clip(&author, 512)),
                    "genres": genres,
                    "cover_url": r.get::<_, Option<String>>(6)?.filter(|cover| cover.len() <= 2048 && address::is_portable_cover(cover)),
                    "at": r.get::<_, i64>(7)?.max(1_000_000_000_000),
                }));
            }
        }
        let item: String = r.get(11)?;
        let Some(key) = current.1.as_ref().filter(|_| !item.is_empty() && item.chars().count() <= 1024) else { continue };
        changes.push(json!({
            "t": "reading", "uid": r.get::<_, String>(10)?, "work": key, "item": item,
            "title": Some(clip(&r.get::<_, String>(12)?, 300)).filter(|title| !title.is_empty()),
            "number": r.get::<_, Option<String>>(13)?.filter(|number| !number.is_empty() && number.chars().count() <= 32),
            "started_at": r.get::<_, i64>(14)?, "ended_at": r.get::<_, i64>(15)?, "active_ms": r.get::<_, Option<i64>>(16)?,
            "pages": r.get::<_, Option<i64>>(17)?, "page_count": r.get::<_, Option<i64>>(18)?, "finished": r.get::<_, bool>(19)?,
            "mode": r.get::<_, Option<String>>(20)?, "platform": r.get::<_, Option<String>>(21)?, "utc_offset": r.get::<_, Option<i64>>(22)?,
            "moved_at": r.get::<_, i64>(23)?,
        }));
        sent.push((r.get(8)?, r.get(9)?));
    }
    Ok((changes, sent))
}

/// O endereço vale em outro aparelho. O número antigo das obras do Mihon no PC espera a troca (extensions/identity.rs).
fn portable(kind: &str, address: &str, native: &std::collections::HashSet<String>) -> bool {
    if address.chars().count() > 2400 {
        return false;
    }
    let parts: Vec<String> = serde_json::from_str(address).unwrap_or_default();
    match parts.as_slice() {
        [_, extension, source, remote] => native.contains(extension) || address::is_portable(source, remote),
        _ => kind == "comic",
    }
}
