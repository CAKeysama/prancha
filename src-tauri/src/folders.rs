//! Pastas monitoradas (M06).
//!
//! A pessoa escolhe pastas em Configurações › Biblioteca. Na abertura do app elas são percorridas e,
//! enquanto ele está aberto, observadas (ReadDirectoryChangesW no Windows, pelo crate `notify`).
//!
//! - Um arquivo só entra quando para de mudar (tamanho e data iguais por `Timing::settle`) e, no
//!   Windows, quando nenhum outro programa o tem aberto para escrita: uma cópia pela metade não vira HQ.
//! - Tudo passa por `import::process_one`: duplicatas pelo conteúdo e religação de arquivo movido,
//!   com o progresso mantido.
//! - Arquivo que sumiu fica ausente. Uma pasta inteira indisponível (rede, disco externo) não marca
//!   nada: as HQs dela ficam como estavam até ela voltar.
//! - Arquivo do OneDrive só na nuvem é contado e deixado lá: lê-lo forçaria o download.
//! - Arquivo que não virou HQ (repetido ou que não abre) fica anotado com tamanho e data e só é lido
//!   de novo quando mudar.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, UNIX_EPOCH};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

use crate::core::Core;
use crate::db::{self, now_ms};
use crate::error::{AppError, AppResult};
use crate::formats;
use crate::import::{self, EVENT_LIBRARY};
use crate::library;
use crate::notifications::{self, Event, Kind, NewNotification};

/// A lista de pastas ou o estado de uma delas mudou (procura, disponibilidade, arquivos na nuvem).
pub const EVENT_FOLDERS: &str = "library:folders";

/// Arquivos com problema mostrados por pasta nas configurações.
const MAX_PROBLEMS_SHOWN: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryFolder {
    pub id: i64,
    pub path: PathBuf,
    pub added_at: i64,
    pub last_scan_at: Option<i64>,
}

pub fn list(conn: &Connection) -> AppResult<Vec<LibraryFolder>> {
    let mut stmt = conn.prepare("SELECT id, path, added_at, last_scan_at FROM library_folders ORDER BY path COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| {
        Ok(LibraryFolder { id: r.get(0)?, path: PathBuf::from(r.get::<_, String>(1)?), added_at: r.get(2)?, last_scan_at: r.get(3)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Passa a monitorar uma pasta. Uma pasta dentro de outra já monitorada é recusada; as monitoradas
/// dentro da nova saem da lista, porque a nova já as cobre.
pub fn add(conn: &Connection, raw: &Path, data_dir: &Path) -> AppResult<LibraryFolder> {
    let meta = std::fs::metadata(raw).map_err(|e| AppError::user("folder_unavailable", format!("A pasta não pôde ser lida: {}", crate::error::io_message(&e))))?;
    if !meta.is_dir() {
        return Err(AppError::user("invalid", "Escolha uma pasta, e não um arquivo."));
    }
    let path = import::canonical(raw)?;
    let data_dir = import::canonical(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    if path.starts_with(&data_dir) {
        return Err(AppError::user("invalid", "Essa pasta é dos dados do próprio Prancha e não pode ser monitorada."));
    }
    let existing = list(conn)?;
    if let Some(same) = existing.iter().find(|f| f.path == path) {
        return Err(AppError::user("exists", format!("“{}” já é monitorada.", same.path.display())));
    }
    if let Some(outer) = existing.iter().find(|f| path.starts_with(&f.path)) {
        return Err(AppError::user("exists", format!("Essa pasta fica dentro de “{}”, que já é monitorada.", outer.path.display())));
    }
    let tx = conn.unchecked_transaction()?;
    for inner in existing.iter().filter(|f| f.path.starts_with(&path)) {
        tx.execute("DELETE FROM library_folders WHERE id = ?1", [inner.id])?;
    }
    let now = now_ms();
    tx.execute("INSERT INTO library_folders (path, added_at) VALUES (?1, ?2)", params![path.to_string_lossy(), now])?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(LibraryFolder { id, path, added_at: now, last_scan_at: None })
}

/// Para de monitorar. As HQs que vieram da pasta continuam na biblioteca.
pub fn remove(conn: &Connection, id: i64) -> AppResult<bool> {
    let Some(path) = conn.query_row("SELECT path FROM library_folders WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()? else {
        return Ok(false);
    };
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM library_folders WHERE id = ?1", [id])?;
    let root = PathBuf::from(&path);
    let skipped: Vec<String> = {
        let mut stmt = tx.prepare("SELECT path FROM library_folder_skips")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?.into_iter().filter(|p| Path::new(p).starts_with(&root)).collect()
    };
    for p in skipped {
        tx.execute("DELETE FROM library_folder_skips WHERE path = ?1", [p])?;
    }
    tx.commit()?;
    Ok(true)
}

/// Pastas monitoradas que não podem ser lidas agora. As HQs dentro delas não são marcadas como ausentes.
pub fn unavailable_roots(conn: &Connection) -> AppResult<Vec<PathBuf>> {
    Ok(list(conn)?.into_iter().map(|f| f.path).filter(|p| !p.is_dir()).collect())
}

// ---------------------------------------------------------------------------
// Arquivos
// ---------------------------------------------------------------------------

const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x4_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

/// Atributos de um arquivo que só existe na nuvem (OneDrive e afins): abrir ou ler baixaria o arquivo.
pub fn cloud_only_attributes(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(windows)]
fn attributes(meta: &Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

#[cfg(not(windows))]
fn attributes(_meta: &Metadata) -> u32 {
    0
}

/// Ler os atributos não baixa nada: o Windows os guarda junto com o nome.
fn is_cloud_only(path: &Path, meta: &Metadata) -> bool {
    if cloud_only_attributes(attributes(meta)) {
        return true;
    }
    meta.is_dir() && image_entries(path).iter().any(|(_, m)| cloud_only_attributes(attributes(m)))
}

/// Outro programa ainda tem o arquivo aberto para escrita (uma cópia em andamento, um download).
#[cfg(windows)]
fn in_use(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let open = |p: &Path| std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(p);
    let busy = |p: &Path| matches!(open(p), Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION));
    if path.is_dir() { image_entries(path).iter().any(|(p, _)| busy(p)) } else { busy(path) }
}

#[cfg(not(windows))]
fn in_use(_path: &Path) -> bool {
    false
}

fn image_entries(dir: &Path) -> Vec<(PathBuf, Metadata)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| formats::is_image_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| e.metadata().ok().filter(Metadata::is_file).map(|m| (e.path(), m)))
        .collect()
}

fn mtime_ms(meta: &Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

/// Tamanho e data de modificação. Uma pasta de imagens soma as páginas e usa a mais recente.
fn signature(path: &Path, meta: &Metadata) -> String {
    if meta.is_dir() {
        let pages = image_entries(path);
        let size: u64 = pages.iter().map(|(_, m)| m.len()).sum();
        let newest = pages.iter().map(|(_, m)| mtime_ms(m)).max().unwrap_or(0);
        format!("d{}:{size}:{newest}", pages.len())
    } else {
        format!("{}:{}", meta.len(), mtime_ms(meta))
    }
}

fn hidden(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// O que pode virar HQ a partir de um caminho que mudou.
fn candidates(path: &Path) -> Vec<PathBuf> {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Vec::new() };
    if meta.is_dir() {
        return import::expand(&[path.to_path_buf()]).0;
    }
    if !meta.is_file() || hidden(path) {
        return Vec::new();
    }
    if formats::is_comic_file(path) {
        return vec![path.to_path_buf()];
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match path.parent() {
        Some(parent) if formats::is_image_name(&name) => vec![parent.to_path_buf()],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Serviço
// ---------------------------------------------------------------------------

/// Intervalos do serviço. Os testes usam valores curtos.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// De quanto em quanto tempo os eventos juntados são tratados.
    pub tick: Duration,
    /// Quanto tempo um arquivo precisa ficar sem mudar para entrar.
    pub settle: Duration,
    /// De quanto em quanto tempo uma pasta indisponível é procurada de novo.
    pub recheck: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { tick: Duration::from_secs(1), settle: Duration::from_secs(3), recheck: Duration::from_secs(30) }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct RootState {
    available: bool,
    scanning: bool,
    cloud_only: usize,
}

enum Msg {
    Fs(notify::Result<notify::Event>),
    Reload,
    Rescan(i64),
    Stop,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderProblem {
    pub name: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub available: bool,
    pub scanning: bool,
    pub comics: i64,
    pub missing: i64,
    pub cloud_only: i64,
    pub problems: Vec<FolderProblem>,
    pub problem_count: i64,
    pub last_scan_at: Option<i64>,
}

#[derive(Default)]
pub struct Folders {
    tx: Mutex<Option<mpsc::Sender<Msg>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    state: Arc<Mutex<HashMap<i64, RootState>>>,
    /// Muda a cada `start` e `stop`: um serviço antigo que ainda termina uma rodada não publica estado.
    generation: Arc<AtomicU64>,
    timing: Mutex<Timing>,
}

impl Folders {
    /// Só para testes: muda os intervalos antes de `start`.
    pub fn set_timing(&self, timing: Timing) {
        *self.timing.lock().unwrap_or_else(|e| e.into_inner()) = timing;
    }

    /// Começa a observar as pastas. O canal devolvido recebe um sinal quando a primeira procura termina,
    /// para que a verificação de arquivos ausentes rode depois das religações.
    pub fn start(&self, core: &Arc<Core>) -> AppResult<mpsc::Receiver<()>> {
        self.stop();
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let conn = db::open(&core.paths.db)?;
        let data_dir = import::canonical(&core.paths.data_dir).unwrap_or_else(|_| core.paths.data_dir.clone());
        let timing = *self.timing.lock().unwrap_or_else(|e| e.into_inner());
        let worker = Worker {
            core: Arc::downgrade(core),
            conn,
            tx: tx.clone(),
            watcher: None,
            roots: Vec::new(),
            dirty: BTreeSet::new(),
            immediate: HashSet::new(),
            pending: HashMap::new(),
            cloud: HashMap::new(),
            state: self.state.clone(),
            generation: self.generation.clone(),
            mine: self.generation.fetch_add(1, Ordering::SeqCst) + 1,
            timing,
            data_dir,
            next_recheck: Instant::now() + timing.recheck,
        };
        *self.tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let thread = std::thread::Builder::new().name("prancha-folders".into()).spawn(move || worker.run(rx, ready_tx)).map_err(AppError::Io)?;
        *self.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(thread);
        Ok(ready_rx)
    }

    fn send(&self, msg: Msg) {
        if let Some(tx) = self.tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(msg);
        }
    }

    /// A lista de pastas mudou.
    pub fn reload(&self) {
        self.send(Msg::Reload);
    }

    /// Procura de novo em toda a pasta.
    pub fn rescan(&self, id: i64) {
        self.send(Msg::Rescan(id));
    }

    /// Para a observação e espera a rodada em andamento terminar.
    pub fn stop(&self) {
        if let Some(tx) = self.tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(Msg::Stop);
        }
        if let Some(thread) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if thread.thread().id() != std::thread::current().id() {
                let _ = thread.join();
            }
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.generation.fetch_add(1, Ordering::SeqCst);
        state.clear();
    }

    /// As pastas como a tela de configurações mostra.
    pub fn view(&self, conn: &Connection) -> AppResult<Vec<FolderView>> {
        let folders = list(conn)?;
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let comics: Vec<(String, bool)> = {
            let mut stmt = conn.prepare("SELECT path, missing FROM comics")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))?;
            rows.collect::<Result<_, _>>()?
        };
        let failed: Vec<(String, Option<String>)> = {
            let mut stmt = conn.prepare("SELECT path, message FROM library_folder_skips WHERE status = 'failed' ORDER BY path")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        Ok(folders
            .into_iter()
            .map(|f| {
                let inside = |p: &str| Path::new(p).starts_with(&f.path);
                let s = state.get(&f.id).cloned().unwrap_or_else(|| RootState { available: f.path.is_dir(), ..Default::default() });
                let mine: Vec<&(String, Option<String>)> = failed.iter().filter(|(p, _)| inside(p)).collect();
                FolderView {
                    id: f.id,
                    name: import::display_name(&f.path),
                    path: f.path.to_string_lossy().to_string(),
                    available: s.available,
                    scanning: s.scanning,
                    comics: comics.iter().filter(|(p, _)| inside(p)).count() as i64,
                    missing: comics.iter().filter(|(p, m)| *m && inside(p)).count() as i64,
                    cloud_only: s.cloud_only as i64,
                    problems: mine
                        .iter()
                        .take(MAX_PROBLEMS_SHOWN)
                        .map(|(p, m)| FolderProblem { name: import::display_name(Path::new(p)), message: m.clone().unwrap_or_default() })
                        .collect(),
                    problem_count: mine.len() as i64,
                    last_scan_at: f.last_scan_at,
                }
            })
            .collect())
    }
}

struct Root {
    id: i64,
    path: PathBuf,
    name: String,
    available: bool,
    watched: bool,
}

struct Pending {
    signature: String,
    since: Instant,
}

struct Worker {
    core: Weak<Core>,
    conn: Connection,
    tx: mpsc::Sender<Msg>,
    watcher: Option<RecommendedWatcher>,
    roots: Vec<Root>,
    /// Caminhos com eventos ainda não tratados.
    dirty: BTreeSet<PathBuf>,
    /// Pastas na primeira procura (abertura, pasta nova, pasta que voltou): o que já está pronto entra sem esperar.
    immediate: HashSet<PathBuf>,
    pending: HashMap<PathBuf, Pending>,
    /// Arquivos só na nuvem, por pasta.
    cloud: HashMap<i64, HashSet<PathBuf>>,
    state: Arc<Mutex<HashMap<i64, RootState>>>,
    generation: Arc<AtomicU64>,
    mine: u64,
    timing: Timing,
    data_dir: PathBuf,
    next_recheck: Instant,
}

/// O que uma rodada fez, para avisar a interface uma vez só.
#[derive(Default)]
struct Round {
    added: Vec<(i64, String, String)>,
    library_changed: bool,
}

impl Worker {
    fn run(mut self, rx: mpsc::Receiver<Msg>, ready: mpsc::Sender<()>) {
        let handler = {
            let tx = self.tx.clone();
            move |event: notify::Result<notify::Event>| {
                let _ = tx.send(Msg::Fs(event));
            }
        };
        match notify::recommended_watcher(handler) {
            Ok(w) => self.watcher = Some(w),
            Err(e) => log::warn!("pastas monitoradas sem observação (só procura na abertura): {e}"),
        }
        self.reload();
        self.tick();
        let _ = ready.send(());
        let mut next_tick = Instant::now() + self.timing.tick;
        loop {
            let wait = next_tick.saturating_duration_since(Instant::now());
            match rx.recv_timeout(wait) {
                Ok(Msg::Fs(Ok(event))) => self.on_event(event),
                Ok(Msg::Fs(Err(e))) => {
                    log::warn!("observação de pasta: {e}");
                    // Pode ter sido a pasta que sumiu: confere na próxima rodada.
                    self.next_recheck = Instant::now();
                    for p in e.paths {
                        self.mark(p);
                    }
                }
                Ok(Msg::Reload) => self.reload(),
                Ok(Msg::Rescan(id)) => {
                    if let Some(root) = self.roots.iter().find(|r| r.id == id) {
                        self.dirty.insert(root.path.clone());
                        self.immediate.insert(root.path.clone());
                    }
                }
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= next_tick {
                if self.core.strong_count() == 0 {
                    break;
                }
                self.tick();
                next_tick = Instant::now() + self.timing.tick;
            }
        }
    }

    fn root_index(&self, path: &Path) -> Option<usize> {
        self.roots.iter().position(|r| path.starts_with(&r.path))
    }

    fn mark(&mut self, path: PathBuf) {
        if self.root_index(&path).is_some() && !path.starts_with(&self.data_dir) {
            self.dirty.insert(path);
        }
    }

    fn on_event(&mut self, event: notify::Event) {
        if event.need_rescan() {
            let roots: Vec<PathBuf> = if event.paths.is_empty() {
                self.roots.iter().map(|r| r.path.clone()).collect()
            } else {
                event.paths.iter().filter_map(|p| self.root_index(p)).map(|i| self.roots[i].path.clone()).collect()
            };
            self.dirty.extend(roots);
            return;
        }
        // Abrir e ler (inclusive a leitura que o próprio Prancha faz) não muda nada.
        if let EventKind::Access(kind) = event.kind {
            if !matches!(kind, notify::event::AccessKind::Close(notify::event::AccessMode::Write)) {
                return;
            }
        }
        for p in event.paths {
            self.mark(p);
        }
    }

    fn watch(&mut self, index: usize) {
        let root = &mut self.roots[index];
        root.watched = match self.watcher.as_mut() {
            Some(w) => match w.watch(&root.path, RecursiveMode::Recursive) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("pasta monitorada sem observação: {e}");
                    false
                }
            },
            None => false,
        };
    }

    fn unwatch(&mut self, index: usize) {
        let root = &mut self.roots[index];
        if root.watched {
            if let Some(w) = self.watcher.as_mut() {
                let _ = w.unwatch(&root.path);
            }
            root.watched = false;
        }
    }

    /// Lê a lista de pastas do banco: as novas começam com uma procura completa.
    fn reload(&mut self) {
        let folders = match list(&self.conn) {
            Ok(f) => f,
            Err(e) => {
                log::warn!("lista de pastas monitoradas não lida: {e}");
                return;
            }
        };
        let wanted: HashSet<i64> = folders.iter().map(|f| f.id).collect();
        let mut index = 0;
        while index < self.roots.len() {
            if wanted.contains(&self.roots[index].id) {
                index += 1;
                continue;
            }
            self.unwatch(index);
            let root = self.roots.remove(index);
            self.pending.retain(|p, _| !p.starts_with(&root.path));
            self.dirty.retain(|p| !p.starts_with(&root.path));
            self.cloud.remove(&root.id);
        }
        for folder in folders {
            if self.roots.iter().any(|r| r.id == folder.id) {
                continue;
            }
            let available = folder.path.is_dir();
            self.roots.push(Root { id: folder.id, name: import::display_name(&folder.path), path: folder.path.clone(), available, watched: false });
            if available {
                self.watch(self.roots.len() - 1);
                self.dirty.insert(folder.path.clone());
                self.immediate.insert(folder.path);
            }
        }
        self.publish_state();
    }

    /// Pastas que sumiram ou voltaram.
    fn recheck(&mut self) {
        for index in 0..self.roots.len() {
            let here = self.roots[index].path.is_dir();
            let root = &self.roots[index];
            if here && (!root.available || !root.watched) {
                let path = root.path.clone();
                let back = !root.available;
                self.roots[index].available = true;
                self.watch(index);
                if back {
                    log::info!("pasta monitorada voltou: {}", import::display_name(&path));
                    self.dirty.insert(path.clone());
                    self.immediate.insert(path);
                }
            } else if !here && root.available {
                let path = root.path.clone();
                log::info!("pasta monitorada indisponível: {}", import::display_name(&path));
                self.unwatch(index);
                self.roots[index].available = false;
                self.pending.retain(|p, _| !p.starts_with(&path));
                self.dirty.retain(|p| !p.starts_with(&path));
            }
        }
    }

    fn tick(&mut self) {
        let Some(core) = self.core.upgrade() else { return };
        if Instant::now() >= self.next_recheck {
            self.recheck();
            self.next_recheck = Instant::now() + self.timing.recheck;
        }
        let mut round = Round::default();
        let dirty = std::mem::take(&mut self.dirty);
        let scanned: Vec<PathBuf> = dirty.iter().filter(|p| self.roots.iter().any(|r| &r.path == *p)).cloned().collect();
        if !dirty.is_empty() {
            self.check_gone(&dirty, &mut round);
            for path in &dirty {
                self.discover(path);
            }
        }
        self.import_ready(&core, &mut round);
        self.immediate.retain(|p| self.pending.keys().any(|c| c.starts_with(p)));
        for path in scanned {
            let _ = self.conn.execute("UPDATE library_folders SET last_scan_at = ?2 WHERE path = ?1", params![path.to_string_lossy(), now_ms()]);
        }
        if round.library_changed {
            (core.emit)(EVENT_LIBRARY, json!({}));
        }
        if !round.added.is_empty() {
            self.announce(&core, &round.added);
        }
        self.publish_state();
    }

    /// HQs cujo arquivo sumiu ficam ausentes; as que voltaram deixam de ficar. Só com a pasta acessível.
    fn check_gone(&mut self, dirty: &BTreeSet<PathBuf>, round: &mut Round) {
        let infos = match library::all_file_infos(&self.conn) {
            Ok(i) => i,
            Err(e) => {
                log::warn!("pastas monitoradas: biblioteca não lida: {e}");
                return;
            }
        };
        for info in infos {
            let path = Path::new(&info.path);
            if !dirty.iter().any(|d| path.starts_with(d)) {
                continue;
            }
            let Some(index) = self.root_index(path) else { continue };
            if !self.roots[index].available || !self.roots[index].path.is_dir() {
                continue;
            }
            let exists = path.exists();
            if exists == info.missing && library::set_missing(&self.conn, info.id, !exists).is_ok() {
                round.library_changed = true;
            }
        }
    }

    fn discover(&mut self, path: &Path) {
        let Some(index) = self.root_index(path) else { return };
        if !self.roots[index].available {
            return;
        }
        let ready_now = self.immediate.iter().any(|r| path.starts_with(r));
        for candidate in candidates(path) {
            if candidate.starts_with(&self.data_dir) || self.root_index(&candidate) != Some(index) {
                continue;
            }
            if matches!(library::find_by_path(&self.conn, &candidate.to_string_lossy()), Ok(Some(_))) {
                continue;
            }
            let since = if ready_now { Instant::now().checked_sub(self.timing.settle).unwrap_or_else(Instant::now) } else { Instant::now() };
            self.pending.entry(candidate).or_insert(Pending { signature: String::new(), since });
        }
    }

    fn import_ready(&mut self, core: &Core, round: &mut Round) {
        let now = Instant::now();
        let mut ready = Vec::new();
        let paths: Vec<PathBuf> = self.pending.keys().cloned().collect();
        for path in paths {
            let Some(index) = self.root_index(&path) else {
                self.pending.remove(&path);
                continue;
            };
            let root_id = self.roots[index].id;
            if !self.roots[index].available {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&path) else {
                self.pending.remove(&path);
                continue;
            };
            let cloud = self.cloud.entry(root_id).or_default();
            if is_cloud_only(&path, &meta) {
                cloud.insert(path.clone());
                self.pending.remove(&path);
                continue;
            }
            cloud.remove(&path);
            let sig = signature(&path, &meta);
            let entry = self.pending.get_mut(&path).expect("caminho da lista");
            if entry.signature.is_empty() {
                entry.signature = sig;
            } else if entry.signature != sig {
                entry.signature = sig;
                entry.since = now;
                continue;
            }
            if now.duration_since(entry.since) < self.timing.settle || in_use(&path) {
                continue;
            }
            let signature = entry.signature.clone();
            self.pending.remove(&path);
            ready.push((path, signature, index));
        }
        if ready.is_empty() {
            return;
        }
        let policy = import::duplicate_policy(&self.conn);
        for (path, signature, index) in ready {
            let path_str = path.to_string_lossy().to_string();
            let seen: Option<String> = self.conn.query_row("SELECT signature FROM library_folder_skips WHERE path = ?1", [&path_str], |r| r.get(0)).optional().unwrap_or(None);
            if seen.as_deref() == Some(signature.as_str()) {
                continue;
            }
            if matches!(library::find_by_path(&self.conn, &path_str), Ok(Some(_))) {
                continue;
            }
            let item = import::process_one(&self.conn, &core.paths.covers, &path, policy);
            match item.status.as_str() {
                "added" | "relinked" => {
                    let _ = self.conn.execute("DELETE FROM library_folder_skips WHERE path = ?1", [&path_str]);
                    round.library_changed = true;
                    if item.status == "added" {
                        if let Some(id) = item.comic_id {
                            let title = library::comic_title(&self.conn, id).unwrap_or_else(|_| item.name.clone());
                            round.added.push((id, title, self.roots[index].name.clone()));
                        }
                    } else {
                        log::info!("pasta monitorada: {} religada", item.name);
                    }
                }
                "duplicate" | "failed" => {
                    if item.status == "failed" {
                        log::info!("pasta monitorada: {} não entrou: {}", item.name, item.message.as_deref().unwrap_or(""));
                    }
                    let _ = self.conn.execute(
                        "INSERT INTO library_folder_skips (path, signature, status, message, seen_at) VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(path) DO UPDATE SET signature = excluded.signature, status = excluded.status, message = excluded.message, seen_at = excluded.seen_at",
                        params![path_str, signature, item.status, item.message, now_ms()],
                    );
                }
                _ => {}
            }
        }
    }

    /// Um aviso para as HQs novas. Somam no aviso ainda não lido dos últimos 30 minutos.
    fn announce(&self, core: &Core, added: &[(i64, String, String)]) {
        let mut n = NewNotification::new(Kind::FolderComics).subject(added[0].2.clone()).comic(added[0].0).grouped(notifications::DOWNLOADS_WINDOW_MS);
        for (id, title, _) in added {
            n = n.event(Event::new(format!("library:folder:{id}")).item(title.clone()));
        }
        notifications::publish_with(core, &self.conn, &n);
    }

    fn publish_state(&mut self) {
        let mut next = HashMap::new();
        for root in &self.roots {
            next.insert(
                root.id,
                RootState {
                    available: root.available,
                    scanning: root.available && (self.dirty.iter().any(|p| p.starts_with(&root.path)) || self.pending.keys().any(|p| p.starts_with(&root.path))),
                    cloud_only: self.cloud.get(&root.id).map_or(0, HashSet::len),
                },
            );
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(Ordering::SeqCst) != self.mine {
            return;
        }
        if *state != next {
            *state = next;
            drop(state);
            if let Some(core) = self.core.upgrade() {
                (core.emit)(EVENT_FOLDERS, json!({}));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_only_attributes_are_recognized() {
        assert!(!cloud_only_attributes(0));
        // FILE_ATTRIBUTE_ARCHIVE e READONLY não dizem nada sobre a nuvem.
        assert!(!cloud_only_attributes(0x20 | 0x1));
        // Arquivo "sempre neste dispositivo" do OneDrive: PINNED (0x80000), sem RECALL.
        assert!(!cloud_only_attributes(0x8_0000 | 0x20));
        assert!(cloud_only_attributes(0x40_0000));
        assert!(cloud_only_attributes(0x4_0000));
        assert!(cloud_only_attributes(0x1000 | 0x20));
        // Só na nuvem do OneDrive: RECALL_ON_DATA_ACCESS + UNPINNED (0x100000).
        assert!(cloud_only_attributes(0x40_0000 | 0x10_0000));
    }

    #[test]
    fn candidates_point_to_comic_files_and_image_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.cbz"), b"x").unwrap();
        std::fs::write(root.join(".oculto.cbz"), b"x").unwrap();
        std::fs::write(root.join("notas.txt"), b"x").unwrap();
        std::fs::create_dir(root.join("cap1")).unwrap();
        std::fs::write(root.join("cap1").join("01.jpg"), b"x").unwrap();
        assert_eq!(candidates(&root.join("a.cbz")), vec![root.join("a.cbz")]);
        assert!(candidates(&root.join(".oculto.cbz")).is_empty());
        assert!(candidates(&root.join("notas.txt")).is_empty());
        assert_eq!(candidates(&root.join("cap1").join("01.jpg")), vec![root.join("cap1")]);
        assert!(candidates(&root.join("sumiu.cbz")).is_empty());
        let mut all = candidates(root);
        all.sort();
        assert_eq!(all, vec![root.join("a.cbz"), root.join("cap1")]);
    }

    #[test]
    fn signature_changes_while_a_file_grows() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.cbz");
        std::fs::write(&file, b"metade").unwrap();
        let first = signature(&file, &std::fs::metadata(&file).unwrap());
        std::fs::write(&file, b"metade e o resto").unwrap();
        let second = signature(&file, &std::fs::metadata(&file).unwrap());
        assert_ne!(first, second);
        assert_eq!(second, signature(&file, &std::fs::metadata(&file).unwrap()));
        let pages = dir.path().join("cap");
        std::fs::create_dir(&pages).unwrap();
        std::fs::write(pages.join("01.png"), b"um").unwrap();
        let before = signature(&pages, &std::fs::metadata(&pages).unwrap());
        std::fs::write(pages.join("02.png"), b"dois").unwrap();
        assert_ne!(before, signature(&pages, &std::fs::metadata(&pages).unwrap()));
    }
}
