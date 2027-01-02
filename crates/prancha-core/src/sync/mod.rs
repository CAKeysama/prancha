//! Sincronização da leitura online entre aparelhos, pela conta do Prancha. Ver docs/SINCRONIZACAO.md.
//!
//! - Gatilhos no banco (migração 0016) anotam o que a pessoa mudou e quando. Nada é calculado a cada leitura.
//! - Um ciclo puxa o que mudou na nuvem para o espelho (`sync_remote_*`), aplica no aparelho pelas datas e sobe o que
//!   mudou aqui. A nuvem aplica as mesmas regras de conflito, então a ordem entre aparelhos não importa.
//! - Fora do ciclo, o aparelho adiciona os repositórios e instala as extensões que faltam, e busca nas fontes a capa e a
//!   lista de capítulos das obras que chegaram sem elas.
//! - Sobem as obras das extensões do Prancha e as do Mihon, estas pelo endereço na fonte (extensions/address.rs). Uma que
//!   ainda tem o número antigo do PC espera a troca (extensions/identity.rs).
//! - Sem conta, nada sai do aparelho. HQs locais (PDF, CBZ, pastas) nunca sobem: só o título delas, no histórico de leitura
//!   (history.rs).

mod apply;
mod history;
mod push;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};

use crate::account::{Account, CallError};
use crate::core::Core;
use crate::db::{self, now_ms};
use crate::error::AppResult;
use crate::extensions::sources;
use crate::import::EVENT_LIBRARY;

pub use apply::chapters_listed;
pub(crate) use apply::quietly;
pub(crate) use history::{forget_remote as forget_history, gone as history_gone};

pub const EVENT_CHANGED: &str = "sync:changed";
/// De quanto em quanto tempo o serviço confere se há algo para subir.
const TICK: Duration = Duration::from_secs(20);
/// Sem mudança local, a nuvem é consultada a cada dois minutos.
const PULL_EVERY: Duration = Duration::from_secs(120);
/// Depois de uma falha, a espera dobra até este limite.
const MAX_BACKOFF: Duration = Duration::from_secs(10 * 60);
const PULL_LIMIT: u32 = 1000;
/// Abaixo dos limites da nuvem (500 mudanças, 256 KB por envio).
const MAX_BATCH: usize = 500;
const MAX_BATCH_BYTES: usize = 200 * 1024;
/// O que não deu certo (um repositório, uma extensão, uma obra, uma fonte que falhou seguidas vezes) espera isto antes da próxima tentativa. A
/// espera dobra a cada vez.
const SOURCE_REST: Duration = Duration::from_secs(10 * 60);
const MAX_SOURCE_REST: Duration = Duration::from_secs(6 * 60 * 60);

/// A chave portátil da obra: 16 bytes do BLAKE3 de extensão, fonte e chave da obra, em hexadecimal.
pub fn series_key(extension_id: &str, source_id: &str, item_key: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(extension_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(source_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(item_key.as_bytes());
    hex16(hasher.finalize())
}

/// A chave portátil do capítulo, dentro da obra.
pub fn chapter_key(series_key: &str, chapter_item: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(series_key.as_bytes());
    hasher.update(b"\0");
    hasher.update(chapter_item.as_bytes());
    hex16(hasher.finalize())
}

fn hex16(hash: blake3::Hash) -> String {
    hash.as_bytes()[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// As chamadas da nuvem que a sincronização usa. Nos testes, uma nuvem falsa.
pub trait Remote {
    fn push(&self, device: &Value, changes: &[Value]) -> Result<Value, CallError>;
    fn pull(&self, since: i64, limit: u32) -> Result<Value, CallError>;
    fn history_push(&self, changes: &[Value]) -> Result<Value, CallError>;
    fn history_pull(&self, since: i64, limit: u32) -> Result<Value, CallError>;
}

impl Remote for Account {
    fn push(&self, device: &Value, changes: &[Value]) -> Result<Value, CallError> {
        self.call("sync_push", json!({ "p_device": device, "p_changes": changes }))
    }
    fn pull(&self, since: i64, limit: u32) -> Result<Value, CallError> {
        self.call("sync_pull", json!({ "p_since": since, "p_limit": limit }))
    }
    fn history_push(&self, changes: &[Value]) -> Result<Value, CallError> {
        self.call("sync_history_push", json!({ "p_changes": changes }))
    }
    fn history_pull(&self, since: i64, limit: u32) -> Result<Value, CallError> {
        self.call("sync_history_pull", json!({ "p_since": since, "p_limit": limit }))
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub running: bool,
    pub last_sync_at: Option<i64>,
    pub last_error: Option<String>,
    /// Obras, pastas e catálogo esperando para subir.
    pub pending: i64,
}

pub fn status(core: &Core, conn: &Connection) -> AppResult<SyncStatus> {
    let (last_sync_at, last_error, pending) = conn.query_row(
        "SELECT last_sync_at, last_error, (SELECT count(*) FROM sync_dirty) + (SELECT count(*) FROM sync_series_gone) FROM sync_state WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(SyncStatus { running: core.sync.running.load(Ordering::SeqCst), last_sync_at, last_error, pending })
}

/// O que um ciclo fez.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    pub pulled: usize,
    pub pushed: usize,
    pub applied: bool,
}

/// Traz as leituras dos outros aparelhos antes de o Recap abrir, e espera no máximo `wait`. Sem conta, não faz nada; sem
/// internet, o Recap abre com o que já está aqui.
pub fn refresh_history(core: &Arc<Core>, wait: Duration) {
    if !Account::is_signed_in(&core.db()).unwrap_or(false) {
        return;
    }
    let (done, finished) = std::sync::mpsc::channel();
    let shared = core.clone();
    let spawned = std::thread::Builder::new().name("prancha-recap".into()).spawn(move || {
        let _one = shared.sync.history.lock().unwrap_or_else(|e| e.into_inner());
        let result = db::open(&shared.paths.db).map_err(CallError::from).and_then(|mut conn| history::cycle(&*shared.account, &mut conn));
        if let Err(e) = result {
            log::warn!("recap: o histórico da conta não chegou: {}", e.message());
        }
        let _ = done.send(());
    });
    if spawned.is_ok() {
        let _ = finished.recv_timeout(wait);
    }
}

/// O serviço em segundo plano. Fica parado sem conta.
#[derive(Default)]
pub struct Sync {
    wake: Mutex<bool>,
    signal: Condvar,
    running: AtomicBool,
    completing: AtomicBool,
    /// O histórico tem um envio de cada vez: o ciclo e o Recap que acabou de abrir.
    history: Mutex<()>,
    /// Repositórios, extensões, obras e fontes que esperam antes da próxima tentativa: desde quando e por quanto tempo.
    resting: Mutex<HashMap<String, (Instant, Duration)>>,
}

impl Sync {
    /// Pede um ciclo agora (a pessoa mandou sincronizar, entrou na conta, voltou ao app). O que falhou é tentado de novo.
    pub fn request(&self) {
        self.resting.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.signal.notify_all();
    }

    fn rest(&self, key: String) {
        let mut resting = self.resting.lock().unwrap_or_else(|e| e.into_inner());
        let wait = resting.get(&key).map_or(SOURCE_REST, |(_, wait)| (*wait * 2).min(MAX_SOURCE_REST));
        resting.insert(key, (Instant::now(), wait));
    }

    fn is_resting(&self, key: &str) -> bool {
        self.resting.lock().unwrap_or_else(|e| e.into_inner()).get(key).is_some_and(|(since, wait)| since.elapsed() < *wait)
    }

    fn wait(&self, timeout: Duration) -> bool {
        let guard = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        let (mut guard, _) = self.signal.wait_timeout_while(guard, timeout, |requested| !*requested).unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    }

    pub fn spawn(core: Arc<Core>) {
        let spawned = std::thread::Builder::new().name("prancha-sync".into()).spawn(move || service(&core));
        if let Err(e) = spawned {
            log::warn!("sincronização não iniciou: {e}");
        }
    }
}

fn service(core: &Arc<Core>) {
    let mut last_pull: Option<Instant> = None;
    let mut backoff: Option<(Instant, Duration)> = None;
    let mut requested = true;
    loop {
        let result = (|| -> AppResult<()> {
            let mut conn = db::open(&core.paths.db)?;
            if !Account::is_signed_in(&conn)? {
                // Sem conta, nada fica esperando para subir: a próxima entrada confere tudo.
                conn.execute_batch("DELETE FROM sync_dirty; DELETE FROM sync_series_gone;")?;
                last_pull = None;
                return Ok(());
            }
            if let Some((at, wait)) = backoff {
                if !requested && at.elapsed() < wait {
                    return Ok(());
                }
            }
            let pending: bool = conn.query_row(
                "SELECT full_push = 1 OR EXISTS (SELECT 1 FROM sync_dirty) OR EXISTS (SELECT 1 FROM sync_series_gone) FROM sync_state WHERE id = 1",
                [],
                |r| r.get(0),
            )?;
            if !(requested || pending || last_pull.is_none_or(|at| at.elapsed() >= PULL_EVERY)) {
                return Ok(());
            }
            match run(core, &*core.account, &mut conn) {
                Ok(_) => {
                    last_pull = Some(Instant::now());
                    backoff = None;
                }
                Err(CallError::SignedOut | CallError::Expired) => {}
                Err(_) => {
                    let wait = backoff.map_or(Duration::from_secs(60), |(_, wait)| (wait * 2).min(MAX_BACKOFF));
                    backoff = Some((Instant::now(), wait));
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            log::warn!("sincronização: {e}");
        }
        // Só depois de um ciclo que deu certo: sem rede ou sem conta, não adianta procurar as fontes.
        if last_pull.is_some() && backoff.is_none() {
            complete_in_background(core);
        }
        requested = core.sync.wait(TICK);
    }
}

/// Um ciclo completo: puxa, aplica, completa o catálogo, sobe. Grava o resultado em `sync_state`.
pub fn run(core: &Core, remote: &dyn Remote, conn: &mut Connection) -> Result<Report, CallError> {
    if core.sync.running.swap(true, Ordering::SeqCst) {
        return Ok(Report::default());
    }
    notify(core, conn);
    let result = cycle(core, remote, conn);
    let error = match &result {
        Ok(_) => None,
        Err(CallError::SignedOut) => None,
        Err(e) => Some(e.message()),
    };
    let saved = match &result {
        Ok(_) => conn.execute("UPDATE sync_state SET last_sync_at = ?1, last_error = NULL WHERE id = 1", [now_ms()]),
        Err(_) => conn.execute("UPDATE sync_state SET last_error = ?1 WHERE id = 1", [error]),
    };
    if let Err(e) = saved {
        log::warn!("sincronização: estado não gravado: {e}");
    }
    core.sync.running.store(false, Ordering::SeqCst);
    notify(core, conn);
    result
}

fn notify(core: &Core, conn: &Connection) {
    if let Ok(status) = status(core, conn) {
        (core.emit)(EVENT_CHANGED, serde_json::to_value(status).unwrap_or(Value::Null));
    }
}

/// O que mudou no espelho neste ciclo. `all`: o espelho foi refeito, tudo é aplicado de novo.
#[derive(Debug, Default)]
pub(crate) struct Changed {
    pub all: bool,
    pub series: BTreeSet<String>,
    /// Obras com capítulos que mudaram.
    pub chapters: BTreeSet<String>,
    pub items: BTreeSet<(String, String)>,
}

impl Changed {
    fn is_empty(&self) -> bool {
        !self.all && self.series.is_empty() && self.chapters.is_empty() && self.items.is_empty()
    }
}

fn cycle(core: &Core, remote: &dyn Remote, conn: &mut Connection) -> Result<Report, CallError> {
    let (changed, pulled) = pull(remote, conn)?;
    let applied = if changed.is_empty() { false } else { apply::materialize(core, conn, &changed)? };
    if applied {
        (core.emit)(EVENT_LIBRARY, json!({}));
    }
    let pushed = push::send(remote, conn, &device(conn)?)?;
    {
        let _one = core.sync.history.lock().unwrap_or_else(|e| e.into_inner());
        history::cycle(remote, conn)?;
    }
    Ok(Report { pulled, pushed, applied })
}

/// Puxa tudo desde o cursor guardado, página por página, para o espelho.
fn pull(remote: &dyn Remote, conn: &mut Connection) -> Result<(Changed, usize), CallError> {
    let mut since: i64 = conn.query_row("SELECT cursor FROM sync_state WHERE id = 1", [], |r| r.get(0))?;
    let mut changed = Changed { all: since == 0, ..Default::default() };
    let mut count = 0;
    loop {
        let page = remote.pull(since, PULL_LIMIT)?;
        let tx = conn.transaction()?;
        if page["reset"].as_bool() == Some(true) {
            // O cursor era mais antigo que a última limpeza na nuvem: o espelho recomeça do zero.
            apply::clear_mirror(&tx)?;
            changed = Changed { all: true, ..Default::default() };
        }
        let items = page["changes"].as_array().cloned().unwrap_or_default();
        for item in &items {
            apply::remember(&tx, item, &mut changed)?;
        }
        count += items.len();
        let next = page["next"].as_i64().unwrap_or(since);
        tx.execute("UPDATE sync_state SET cursor = ?1 WHERE id = 1", [next])?;
        tx.commit()?;
        let more = page["more"].as_bool() == Some(true) && next > since;
        since = next;
        if !more {
            break;
        }
    }
    Ok((changed, count))
}

/// Obras que tinham o número antigo ganharam o endereço: o que a nuvem sabia delas passa a valer aqui.
pub(crate) fn series_identified(core: &Core, conn: &mut Connection) -> AppResult<()> {
    let known: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM sync_remote_series)", [], |r| r.get(0))?;
    if known {
        apply::materialize(core, conn, &Changed { all: true, ..Default::default() })?;
    }
    Ok(())
}

/// Passa para `to` o que a pessoa fez em `from`, a mesma obra registrada duas vezes, como se `from` fosse outro aparelho.
/// Roda dentro de [`quietly`].
pub(crate) fn merge_series(conn: &Connection, from: i64, to: i64) -> AppResult<()> {
    let Some((key, changes)) = push::snapshot(conn, from)? else { return Ok(()) };
    apply::merge(conn, to, &key, &changes)
}

fn device(conn: &Connection) -> AppResult<Value> {
    let id: String = conn.query_row("SELECT device_id FROM sync_state WHERE id = 1", [], |r| r.get(0))?;
    let platform = if cfg!(target_os = "android") {
        "android"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        // O shell do Linux não exporta o HOSTNAME para os programas abertos pelo menu.
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok().filter(|_| cfg!(target_os = "linux")))
        .map(|n| n.trim().chars().take(80).collect::<String>())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| if platform == "android" { "Android".into() } else { "Computador".into() });
    Ok(json!({ "id": id, "name": name, "platform": platform, "version": env!("CARGO_PKG_VERSION") }))
}

/// O que a sincronização completa depois do ciclo, pela internet e sem segurar o envio e o recebimento.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Completed {
    pub repositories: usize,
    pub extensions: usize,
    /// Obras consultadas na fonte.
    pub works: usize,
}

fn complete_in_background(core: &Arc<Core>) {
    if core.sync.completing.swap(true, Ordering::SeqCst) {
        return;
    }
    let shared = core.clone();
    let spawned = std::thread::Builder::new().name("prancha-sync-fontes".into()).spawn(move || {
        if let Err(e) = complete(&shared) {
            log::warn!("sincronização: fontes não completadas: {e}");
        }
        shared.sync.completing.store(false, Ordering::SeqCst);
    });
    if let Err(e) = spawned {
        core.sync.completing.store(false, Ordering::SeqCst);
        log::warn!("sincronização: fontes não completadas: {e}");
    }
}

/// Adiciona os repositórios da conta, instala as extensões deles e busca nas fontes o que falta às obras, nesta ordem:
/// cada passo depende do anterior.
pub fn complete(core: &Core) -> AppResult<Completed> {
    let (repositories, extensions) = complete_catalog(core)?;
    Ok(Completed { repositories, extensions, works: complete_works(core)? })
}

/// Repositórios e extensões, do Prancha e do Mihon, que a conta tem e este aparelho não. Só acrescenta: uma remoção em
/// outro aparelho não remove nada aqui, e o que a pessoa removeu aqui não volta sozinho. Um repositório só entra com a
/// chave em que a pessoa confiou no outro aparelho, e a extensão passa pelas mesmas conferências da instalação manual.
fn complete_catalog(core: &Core) -> AppResult<(usize, usize)> {
    let mut repositories = 0;
    let missing = apply::missing_repositories(&core.db())?;
    for repository in missing {
        let key = format!("repositorio:{}", repository.url);
        if core.sync.is_resting(&key) || !installs_sources(&core.db())? {
            continue;
        }
        core.sync.rest(key);
        match crate::extensions::repository::add(core, &repository.url, &repository.fingerprint) {
            Ok(added) => {
                if !repository.enabled {
                    crate::extensions::repository::set_enabled(&core.db(), &added.id, false)?;
                }
                repositories += 1;
                sources_arrived(core)?;
            }
            // O mesmo repositório, que aqui já está com o endereço novo.
            Err(e) if e.code() == "repo_exists" => {}
            Err(e) => log::warn!("sincronização: repositório {} não adicionado: {e}", repository.url),
        }
    }
    let mut extensions = 0;
    let missing = apply::missing_extensions(&core.db())?;
    for extension in missing {
        let key = format!("extensao:{}", extension.id);
        // No Android, as do Mihon esperam o lado Kotlin abrir, sem gastar uma tentativa.
        if (extension.bridged && !crate::extensions::suwayomi::can_install(core)) || core.sync.is_resting(&key) || !installs_sources(&core.db())? {
            continue;
        }
        core.sync.rest(key);
        match crate::extensions::install::install(core, &extension.repository_id, &extension.id) {
            Ok(_) => {
                if !extension.enabled {
                    crate::extensions::install::set_enabled(&core.db(), &extension.id, false)?;
                }
                extensions += 1;
                sources_arrived(core)?;
            }
            Err(e) => log::warn!("sincronização: extensão {} não instalada: {e}", extension.id),
        }
    }
    Ok((repositories, extensions))
}

/// Com conta, e sem a pessoa ter desligado a leitura online ou só a instalação automática neste aparelho.
fn installs_sources(conn: &Connection) -> AppResult<bool> {
    let off = |choice| Ok::<_, crate::error::AppError>(crate::library::get_setting(conn, choice)? == Some(Value::Bool(false)));
    Ok(Account::is_signed_in(conn)? && !off("plugins.online")? && !off("sync.installSources")?)
}

/// As fontes da conta chegaram: a leitura online aparece neste aparelho, e as telas abertas mostram o que entrou.
fn sources_arrived(core: &Core) -> AppResult<()> {
    {
        let conn = core.db();
        crate::library::set_setting(&conn, "plugins.online", &Value::Bool(true))?;
        notify(core, &conn);
    }
    (core.emit)(EVENT_LIBRARY, json!({}));
    Ok(())
}

/// O que a nuvem não traz e a fonte sabe: a capa das obras que chegaram sem ela (o PC não tem o endereço da imagem das
/// obras do Mihon) e a lista de capítulos das que têm leitura feita em outro aparelho, que é aplicada ao guardar os
/// capítulos (`chapters_listed`). Devolve quantas obras foram consultadas.
fn complete_works(core: &Core) -> AppResult<usize> {
    let waiting = apply::incomplete_series(&core.db())?;
    if waiting.is_empty() {
        return Ok(0);
    }
    // As do Mihon precisam do componente já baixado: ele inicia aqui só porque há uma obra de outro aparelho para trazer.
    let bridge = crate::extensions::suwayomi::available(core);
    let ready = waiting
        .into_iter()
        .filter(|w| (bridge || !w.bridged) && !core.sync.is_resting(&work_key(w.id)) && !core.sync.is_resting(&source_key(&w.source)))
        .map(|w| (w.id, w.source));
    let outcome = sources::check_works(core, sources::by_source(ready), &sources::LIBRARY_PACE, &Default::default(), |id| {
        // Aberta pela pessoa ou pela verificação da biblioteca enquanto esperava a vez.
        let waits = apply::is_incomplete(&core.db(), id).unwrap_or(false);
        if waits {
            core.sync.rest(work_key(id));
        }
        waits
    });
    for source in &outcome.gave_up {
        core.sync.rest(source_key(source));
    }
    Ok(outcome.checked)
}

fn work_key(id: i64) -> String {
    format!("obra:{id}")
}

fn source_key((extension, source): &sources::SourceKey) -> String {
    format!("fonte:{extension}/{source}")
}
