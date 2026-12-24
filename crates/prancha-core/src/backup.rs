//! Cópias de segurança: automáticas (antes de migrar, diária e antes de restaurar) e portáteis (`.prancha-backup`).
//!
//! O backup é o próprio banco SQLite: a cópia sai por `VACUUM INTO`, consistente sem parar o app, e um backup de
//! versão antiga sobe pelas mesmas migrações de `db.rs`. O arquivo portátil é um ZIP com `manifest.json` e
//! `prancha.db`, tirados os dados que só valem neste computador (acesso ao MyAnimeList, telemetria, diagnóstico,
//! dados das extensões) e o histórico de importações. Arquivos de HQ, capítulos baixados e caches não entram.
//!
//! Restaurar substitui os dados. A troca acontece na abertura seguinte, antes de o banco abrir
//! (`apply_pending`), com uma cópia dos dados anteriores em `backups/auto/`.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::{AppError, AppResult};

/// Extensão do arquivo portátil.
pub const EXTENSION: &str = "prancha-backup";
/// Versão do formato do arquivo portátil. Só ganha campos opcionais; um formato novo é recusado por versões antigas.
pub const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const DATABASE: &str = "prancha.db";
const MANIFEST_MAX: u64 = 1024 * 1024;
/// Cópias de cada tipo que ficam guardadas.
const KEEP_MIGRATION: usize = 2;
const KEEP_DAILY: usize = 4;
const KEEP_RESTORE: usize = 2;
const DAILY_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const PENDING: &str = "pendente.db";
const STAGED: &str = "validado.db";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoKind {
    /// Antes de uma migração do banco (atualização do app).
    Migration,
    /// Uma por dia, na abertura.
    Daily,
    /// Os dados que estavam aqui antes de uma restauração.
    Restore,
}

impl AutoKind {
    fn prefix(self) -> &'static str {
        match self {
            AutoKind::Migration => "antes-da-v",
            AutoKind::Daily => "diaria-",
            AutoKind::Restore => "antes-da-restauracao-",
        }
    }

    fn keep(self) -> usize {
        match self {
            AutoKind::Migration => KEEP_MIGRATION,
            AutoKind::Daily => KEEP_DAILY,
            AutoKind::Restore => KEEP_RESTORE,
        }
    }

    fn of(name: &str) -> Option<Self> {
        [AutoKind::Migration, AutoKind::Daily, AutoKind::Restore].into_iter().find(|k| name.starts_with(k.prefix()))
    }
}

pub fn auto_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups").join("auto")
}

fn restore_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("restore")
}

/// `AAAAMMDD-HHMMSS` na hora local (UTC se o fuso não puder ser lido). Ordena pelo nome.
fn stamp() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let format = time::macros::format_description!("[year][month][day]-[hour][minute][second]");
    now.format(&format).unwrap_or_else(|_| db::now_ms().to_string())
}

/// Nome sugerido ao exportar: `Prancha-AAAA-MM-DD.prancha-backup`.
pub fn suggested_name() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let format = time::macros::format_description!("[year]-[month]-[day]");
    format!("Prancha-{}.{EXTENSION}", now.format(&format).unwrap_or_default())
}

/// Garante a extensão `.prancha-backup` no destino escolhido.
pub fn with_extension(mut dest: PathBuf) -> PathBuf {
    if dest.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case(EXTENSION)) {
        let mut name = dest.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(".");
        name.push(EXTENSION);
        dest.set_file_name(name);
    }
    dest
}

fn sql_text(path: &Path) -> AppResult<String> {
    path.to_str().map(str::to_string).ok_or_else(|| AppError::user("backup_path", "O caminho da cópia tem caracteres que o banco não aceita."))
}

/// Cópia consistente do banco aberto em `conn`. Grava num arquivo provisório e só então dá o nome final,
/// para que uma cópia pela metade nunca pareça pronta.
fn vacuum_into(conn: &Connection, dest: &Path) -> AppResult<()> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = dest.with_extension("parcial");
    let _ = fs::remove_file(&partial);
    if let Err(e) = conn.execute("VACUUM INTO ?1", [sql_text(&partial)?]) {
        let _ = fs::remove_file(&partial);
        return Err(e.into());
    }
    fs::rename(&partial, dest)?;
    Ok(())
}

/// Espaço livre no disco da pasta, quando o sistema informa.
#[cfg(windows)]
pub(crate) fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut available = 0u64;
    // SAFETY: o caminho termina em zero e os ponteiros de saída apontam para variáveis desta função.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(available)
}

#[cfg(target_os = "linux")]
pub(crate) fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: a estrutura só tem números, e zero vale para todos.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: o caminho termina em zero e o ponteiro de saída aponta para uma variável desta função.
    let ok = unsafe { libc::statvfs(path.as_ptr(), &mut stats) };
    (ok == 0).then(|| stats.f_bavail as u64 * stats.f_frsize as u64)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) fn free_space(_dir: &Path) -> Option<u64> {
    None
}

fn database_bytes(db_path: &Path) -> u64 {
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    size(db_path) + size(&with_suffix(db_path, "-wal"))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Pelo menos o dobro do banco livre no disco da cópia. Sem informação do sistema, segue.
fn ensure_space(dir: &Path, bytes: u64) -> AppResult<()> {
    fs::create_dir_all(dir)?;
    match free_space(dir) {
        Some(free) if free < bytes.saturating_mul(2) => Err(AppError::user(
            "backup_no_space",
            format!(
                "Não há espaço livre suficiente para a cópia de segurança (faltam cerca de {} MB). Libere espaço no disco e abra o Prancha de novo.",
                (bytes.saturating_mul(2) - free).div_ceil(1024 * 1024)
            ),
        )),
        _ => Ok(()),
    }
}

/// Apaga as cópias mais antigas de um tipo, deixando as `keep` mais novas.
fn rotate(dir: &Path, kind: AutoKind) {
    let mut copies: Vec<(SystemTime, PathBuf)> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".db") && AutoKind::of(n) == Some(kind)))
            .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), e.path()))
            .collect(),
        Err(_) => return,
    };
    copies.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, path) in copies.into_iter().skip(kind.keep()) {
        if let Err(e) = fs::remove_file(&path) {
            log::warn!("cópia antiga não apagada: {e}");
        }
    }
}

/// Chamada por `db::open` quando o banco vai migrar. Sem espaço, o banco não migra (e o app não abre),
/// para nunca aplicar uma migração sem volta sem uma cópia antes.
pub fn before_migration(conn: &Connection, db_path: &Path, from: i64, to: i64) -> AppResult<()> {
    let Some(data_dir) = db_path.parent() else { return Ok(()) };
    let dir = auto_dir(data_dir);
    ensure_space(&dir, database_bytes(db_path))?;
    vacuum_into(conn, &dir.join(format!("{}{from}-para-v{to}-{}.db", AutoKind::Migration.prefix(), stamp())))?;
    rotate(&dir, AutoKind::Migration);
    log::info!("cópia de segurança antes de migrar da v{from} para a v{to}");
    Ok(())
}

/// Uma cópia por dia, numa conexão própria. Devolve se fez a cópia. Sem espaço, só registra.
pub fn daily(db_path: &Path, data_dir: &Path) -> AppResult<bool> {
    let dir = auto_dir(data_dir);
    let newest = list(data_dir).into_iter().filter(|c| c.kind == AutoKind::Daily).map(|c| c.created_at).max();
    if newest.is_some_and(|at| db::now_ms() - at < DAILY_EVERY.as_millis() as i64) {
        return Ok(false);
    }
    if let Err(e) = ensure_space(&dir, database_bytes(db_path)) {
        log::warn!("cópia diária não feita: {e}");
        return Ok(false);
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    vacuum_into(&conn, &dir.join(format!("{}{}.db", AutoKind::Daily.prefix(), stamp())))?;
    rotate(&dir, AutoKind::Daily);
    Ok(true)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCopy {
    pub name: String,
    pub kind: AutoKind,
    /// Milissegundos desde a época, pela data do arquivo.
    pub created_at: i64,
    pub bytes: u64,
}

/// Cópias automáticas, da mais nova para a mais antiga.
pub fn list(data_dir: &Path) -> Vec<AutoCopy> {
    let Ok(entries) = fs::read_dir(auto_dir(data_dir)) else { return Vec::new() };
    let mut out: Vec<AutoCopy> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let kind = AutoKind::of(&name).filter(|_| name.ends_with(".db"))?;
            let meta = e.metadata().ok()?;
            let created_at = meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis() as i64;
            Some(AutoCopy { name, kind, created_at, bytes: meta.len() })
        })
        .collect();
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.name.cmp(&a.name)));
    out
}

// ---------------------------------------------------------------------------
// Arquivo portátil
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub comics: i64,
    pub online_series: i64,
    pub collections: i64,
    pub extensions: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub repository: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryInfo {
    pub name: String,
    pub url: String,
    pub key_fingerprint: String,
}

/// `manifest.json`. Campos novos entram sempre com `#[serde(default)]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: u32,
    #[serde(default)]
    pub app_version: String,
    pub schema: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub counts: Counts,
    #[serde(default)]
    pub extensions: Vec<ExtensionInfo>,
    #[serde(default)]
    pub repositories: Vec<RepositoryInfo>,
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

fn counts(conn: &Connection) -> Counts {
    Counts {
        comics: count(conn, "SELECT COUNT(*) FROM comics"),
        online_series: count(conn, "SELECT COUNT(*) FROM online_series WHERE following = 1 OR favorite = 1"),
        collections: count(conn, "SELECT COUNT(*) FROM collections"),
        extensions: count(conn, "SELECT COUNT(*) FROM installed_extensions"),
    }
}

fn extensions(conn: &Connection) -> AppResult<Vec<ExtensionInfo>> {
    let mut stmt = conn.prepare("SELECT id, name, version, repository_name FROM installed_extensions ORDER BY name")?;
    let rows = stmt.query_map([], |r| Ok(ExtensionInfo { id: r.get(0)?, name: r.get(1)?, version: r.get(2)?, repository: r.get(3)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn repositories(conn: &Connection) -> AppResult<Vec<RepositoryInfo>> {
    let mut stmt = conn.prepare("SELECT name, url, key_fingerprint FROM source_repositories ORDER BY name")?;
    let rows = stmt.query_map([], |r| Ok(RepositoryInfo { name: r.get(0)?, url: r.get(1)?, key_fingerprint: r.get(2)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn schema_of(conn: &Connection) -> AppResult<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Tira da cópia o que só vale neste computador ou pode guardar segredos. Nunca roda no banco em uso.
/// `secure_delete` e o `VACUUM` final garantem que nada do que foi apagado fique nas páginas livres do arquivo.
fn strip_private(conn: &Connection) -> AppResult<()> {
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.execute_batch(
        "DELETE FROM mal_account;
         DELETE FROM settings WHERE key LIKE 'telemetry.%' OR key LIKE 'diagnostics.%';
         DELETE FROM extension_storage;
         DELETE FROM import_job_items;
         DELETE FROM import_jobs;",
    )?;
    conn.execute_batch("VACUUM")?;
    Ok(())
}

/// Exporta o backup portátil para `dest`. O arquivo só aparece com o nome final quando está completo.
pub fn export(db_path: &Path, data_dir: &Path, dest: &Path, app_version: &str) -> AppResult<Manifest> {
    let work = data_dir.join("backups").join("exportando");
    let _ = fs::remove_dir_all(&work);
    ensure_space(&work, database_bytes(db_path))?;
    let result = (|| {
        let copy = work.join(DATABASE);
        {
            let source = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            source.busy_timeout(Duration::from_secs(5))?;
            vacuum_into(&source, &copy)?;
        }
        let manifest = {
            let conn = Connection::open(&copy)?;
            strip_private(&conn)?;
            Manifest {
                format: FORMAT,
                app_version: app_version.to_string(),
                schema: schema_of(&conn)?,
                created_at: db::now_ms(),
                counts: counts(&conn),
                extensions: extensions(&conn)?,
                repositories: repositories(&conn)?,
            }
        };
        let partial = with_suffix(dest, ".parcial");
        {
            let mut zip = zip::ZipWriter::new(File::create(&partial)?);
            let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
            zip.start_file(MANIFEST, options).map_err(zip_error)?;
            zip.write_all(&serde_json::to_vec_pretty(&manifest).map_err(|e| AppError::user("backup_write", e.to_string()))?)?;
            zip.start_file(DATABASE, options).map_err(zip_error)?;
            io::copy(&mut File::open(&copy)?, &mut zip)?;
            zip.finish().map_err(zip_error)?.sync_all()?;
        }
        fs::rename(&partial, dest)?;
        Ok(manifest)
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

fn zip_error(e: zip::result::ZipError) -> AppError {
    AppError::user("backup_invalid", format!("O arquivo de backup não pôde ser lido ou gravado ({e})."))
}

// ---------------------------------------------------------------------------
// Validação e restauração
// ---------------------------------------------------------------------------

/// De onde vem o backup a restaurar.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// Um `.prancha-backup` escolhido pela pessoa.
    File { path: String },
    /// Uma cópia automática, pelo nome dentro de `backups/auto/`.
    Auto { name: String },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// "file" ou "auto".
    pub kind: &'static str,
    /// Data do backup (do manifesto, ou do arquivo numa cópia automática).
    pub created_at: i64,
    pub app_version: Option<String>,
    pub schema: i64,
    /// O backup é de um esquema anterior: as migrações atualizam ao abrir.
    pub older: bool,
    pub counts: Counts,
    pub repositories: Vec<RepositoryInfo>,
    /// Extensões do backup sem o pacote neste computador: precisam ser instaladas de novo pelo repositório.
    pub missing_extensions: Vec<ExtensionInfo>,
}

fn refused(code: &'static str, message: &str) -> AppError {
    AppError::user(code, message)
}

/// Abre a cópia só para leitura e confere se é um banco do Prancha íntegro e de uma versão que este app entende.
fn validate_db(path: &Path) -> AppResult<i64> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|_| refused("backup_invalid", "O banco dentro do backup não pôde ser aberto."))?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|_| refused("backup_invalid", "O banco dentro do backup está corrompido."))?;
    if check != "ok" {
        return Err(refused("backup_invalid", "O banco dentro do backup está corrompido."));
    }
    let schema = schema_of(&conn).map_err(|_| refused("backup_invalid", "O banco dentro do backup não é do Prancha."))?;
    if schema > db::schema_version() {
        return Err(refused("backup_newer", "Este backup é de uma versão mais nova do Prancha. Atualize o aplicativo para restaurá-lo."));
    }
    let has_library = conn
        .query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'comics'", [], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some();
    if schema < 1 || !has_library {
        return Err(refused("backup_invalid", "O banco dentro do backup não é do Prancha."));
    }
    Ok(schema)
}

fn read_manifest(archive: &mut zip::ZipArchive<File>) -> AppResult<Manifest> {
    let entry = archive.by_name(MANIFEST).map_err(|_| refused("backup_invalid", "Este arquivo não é um backup do Prancha."))?;
    if entry.size() > MANIFEST_MAX {
        return Err(refused("backup_invalid", "Este arquivo não é um backup do Prancha."));
    }
    let mut text = String::new();
    entry.take(MANIFEST_MAX).read_to_string(&mut text).map_err(|_| refused("backup_invalid", "O backup está incompleto ou corrompido."))?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|_| refused("backup_invalid", "Este arquivo não é um backup do Prancha."))?;
    if manifest.format != FORMAT {
        return Err(refused("backup_newer", "Este backup usa um formato que esta versão do Prancha não conhece. Atualize o aplicativo para restaurá-lo."));
    }
    if manifest.schema > db::schema_version() {
        return Err(refused("backup_newer", "Este backup é de uma versão mais nova do Prancha. Atualize o aplicativo para restaurá-lo."));
    }
    Ok(manifest)
}

/// Copia o banco do backup para `restore/validado.db` e confere tudo, sem tocar nos dados em uso.
fn stage(data_dir: &Path, source: &Source) -> AppResult<(PathBuf, Option<Manifest>, i64)> {
    let dir = restore_dir(data_dir);
    fs::create_dir_all(&dir)?;
    let staged = dir.join(STAGED);
    let _ = fs::remove_file(&staged);
    let partial = staged.with_extension("parcial");
    let _ = fs::remove_file(&partial);
    let (manifest, created_at) = match source {
        Source::File { path } => {
            let file = File::open(path).map_err(|_| refused("backup_invalid", "O arquivo de backup não pôde ser aberto."))?;
            let mut archive = zip::ZipArchive::new(file).map_err(|_| refused("backup_invalid", "Este arquivo não é um backup do Prancha ou está incompleto."))?;
            let manifest = read_manifest(&mut archive)?;
            let mut entry = archive.by_name(DATABASE).map_err(|_| refused("backup_invalid", "O backup está incompleto: falta o banco de dados."))?;
            ensure_space(&dir, entry.size())?;
            let mut out = File::create(&partial)?;
            io::copy(&mut entry, &mut out).map_err(|_| {
                let _ = fs::remove_file(&partial);
                refused("backup_invalid", "O backup está incompleto ou corrompido.")
            })?;
            out.sync_all()?;
            let created_at = manifest.created_at;
            (Some(manifest), created_at)
        }
        Source::Auto { name } => {
            let valid = !name.is_empty() && !name.contains(['/', '\\']) && !name.contains("..") && name.ends_with(".db") && AutoKind::of(name).is_some();
            let path = auto_dir(data_dir).join(name);
            if !valid || !path.is_file() {
                return Err(refused("backup_not_found", "Esta cópia automática não existe mais."));
            }
            ensure_space(&dir, fs::metadata(&path)?.len())?;
            fs::copy(&path, &partial)?;
            let created_at = list(data_dir).into_iter().find(|c| &c.name == name).map(|c| c.created_at).unwrap_or(0);
            (None, created_at)
        }
    };
    if let Err(e) = validate_db(&partial) {
        let _ = fs::remove_file(&partial);
        return Err(e);
    }
    fs::rename(&partial, &staged)?;
    Ok((staged, manifest, created_at))
}

/// Valida o backup e mostra o que ele traz, sem mudar nada nos dados atuais.
pub fn inspect(data_dir: &Path, source: &Source) -> AppResult<Preview> {
    let (staged, manifest, created_at) = stage(data_dir, source)?;
    let conn = Connection::open_with_flags(&staged, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let schema = schema_of(&conn)?;
    let packages = data_dir.join("extensions");
    let missing_extensions = if schema >= 3 {
        let mut stmt = conn.prepare("SELECT id, name, version, repository_name, file_name FROM installed_extensions ORDER BY name")?;
        let rows = stmt.query_map([], |r| {
            Ok((ExtensionInfo { id: r.get(0)?, name: r.get(1)?, version: r.get(2)?, repository: r.get(3)? }, r.get::<_, String>(4)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|(_, file)| !file.is_empty() && !packages.join(file).is_file())
            .map(|(info, _)| info)
            .collect()
    } else {
        Vec::new()
    };
    let repositories = if schema >= 3 { repositories(&conn)? } else { Vec::new() };
    Ok(Preview {
        kind: match source {
            Source::File { .. } => "file",
            Source::Auto { .. } => "auto",
        },
        created_at,
        app_version: manifest.map(|m| m.app_version).filter(|v| !v.is_empty()),
        schema,
        older: schema < db::schema_version(),
        counts: counts(&conn),
        repositories,
        missing_extensions,
    })
}

/// Valida de novo e deixa o backup à espera da próxima abertura, que faz a troca. Quem chama reinicia o app.
pub fn prepare_restore(data_dir: &Path, source: &Source) -> AppResult<()> {
    let (staged, _, _) = stage(data_dir, source)?;
    fs::rename(&staged, restore_dir(data_dir).join(PENDING))?;
    Ok(())
}

/// Resultado da restauração aplicada nesta abertura, para a interface avisar uma vez.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub ok: bool,
    pub message: Option<String>,
}

static OUTCOME: Mutex<Option<RestoreOutcome>> = Mutex::new(None);

pub fn take_outcome() -> Option<RestoreOutcome> {
    OUTCOME.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Na abertura, antes de o banco abrir: se há uma restauração pendente, guarda uma cópia dos dados atuais
/// e troca o arquivo. A troca é um `rename`: uma queda no meio deixa os dados antigos ou os novos, nunca uma mistura.
/// Se algo falha, os dados atuais ficam como estão e a interface avisa.
pub fn apply_pending(data_dir: &Path) -> Option<RestoreOutcome> {
    let pending = restore_dir(data_dir).join(PENDING);
    if !pending.is_file() {
        return None;
    }
    let outcome = match swap_in(data_dir, &pending) {
        Ok(()) => {
            log::info!("backup restaurado");
            RestoreOutcome { ok: true, message: None }
        }
        Err(e) => {
            log::error!("restauração não aplicada: {e}");
            let _ = fs::remove_file(&pending);
            RestoreOutcome { ok: false, message: Some(e.to_string()) }
        }
    };
    *OUTCOME.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome.clone());
    Some(outcome)
}

fn swap_in(data_dir: &Path, pending: &Path) -> AppResult<()> {
    validate_db(pending)?;
    // As capas e as páginas em cache são de outros números de HQ: tudo é refeito a partir do banco restaurado.
    {
        let conn = Connection::open(pending)?;
        conn.execute(
            "UPDATE comics SET cover_kind = 'pending', cover_file = NULL, cover_page = NULL, cover_error = NULL, cover_params = 0",
            [],
        )?;
    }
    let db_path = data_dir.join("prancha.db");
    if db_path.is_file() {
        let dir = auto_dir(data_dir);
        ensure_space(&dir, database_bytes(&db_path))?;
        let conn = Connection::open(&db_path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        // O que ainda estava no WAL vai para o arquivo principal: depois da troca, o WAL antigo fica vazio.
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        vacuum_into(&conn, &dir.join(format!("{}{}.db", AutoKind::Restore.prefix(), stamp())))?;
        drop(conn);
        rotate(&dir, AutoKind::Restore);
    }
    fs::rename(pending, &db_path)?;
    for suffix in ["-wal", "-shm"] {
        match fs::remove_file(with_suffix(&db_path, suffix)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => log::warn!("arquivo {suffix} do banco antigo não apagado: {e}"),
            _ => {}
        }
    }
    let _ = fs::remove_dir_all(data_dir.join("cache"));
    Ok(())
}

/// Sobras de uma validação que não chegou a virar restauração.
pub fn clean_staging(data_dir: &Path) {
    let dir = restore_dir(data_dir);
    for name in [STAGED, "validado.parcial"] {
        let _ = fs::remove_file(dir.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(dir: &Path) -> PathBuf {
        let path = dir.join("prancha.db");
        let conn = db::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO comics (id, path, file_name, title, format, fingerprint, added_at, updated_at, cover_kind, cover_file)
                 VALUES (1, 'C:/HQs/a.cbz', 'a.cbz', 'Um Título', 'cbz', 'f1', 1, 1, 'first_page', '1.jpg');
             INSERT INTO reading_progress (comic_id, page_index, page_count, updated_at) VALUES (1, 4, 20, 5);
             INSERT INTO collections (id, name, created_at, updated_at) VALUES (1, 'Favoritas', 1, 1);
             INSERT INTO comic_collections (collection_id, comic_id, added_at) VALUES (1, 1, 1);
             INSERT INTO settings (key, value) VALUES ('appearance.theme', '\"light\"'), ('telemetry.install_id', '\"8c1f0d6e-1d2b-4c3a-9e8f-0123456789ab\"'), ('diagnostics.running', 'true');
             INSERT INTO mal_account (id, user_name, secret, expires_at, connected_at) VALUES (1, 'leitor', x'DEADBEEF', 1, 1);
             INSERT INTO source_repositories (id, url, name, index_url, public_key, key_fingerprint, added_at)
                 VALUES ('repo', 'https://exemplo.org/r.json', 'Repo', 'https://exemplo.org/i.json', 'k', 'fp', 1);
             INSERT INTO installed_extensions (id, repository_id, repository_name, public_key, key_fingerprint, name, version, entry, file_name, sha256, installed_at, updated_at)
                 VALUES ('ext', 'repo', 'Repo', 'k', 'fp', 'Extensão', '1.0.0', '{}', 'ext.wasm', 'aa', 1, 1);
             INSERT INTO extension_storage (extension_id, key, value) VALUES ('ext', 'cookie', 'segredo-da-fonte');",
        )
        .unwrap();
        path
    }

    fn table(conn: &Connection, sql: &str) -> Vec<String> {
        let mut stmt = conn.prepare(sql).unwrap();
        stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn exportar_e_restaurar_traz_a_biblioteca_sem_os_dados_privados() {
        let origin = tempfile::tempdir().unwrap();
        let db_path = filled(origin.path());
        let file = origin.path().join("copia.prancha-backup");
        let manifest = export(&db_path, origin.path(), &file, "0.15.0").unwrap();
        assert_eq!(manifest.format, FORMAT);
        assert_eq!(manifest.schema, db::schema_version());
        assert_eq!(manifest.counts, Counts { comics: 1, online_series: 0, collections: 1, extensions: 1 });
        assert_eq!(manifest.extensions[0].id, "ext");
        assert!(!origin.path().join("backups").join("exportando").exists());

        // O arquivo inteiro, sem descompactar o banco: nenhum segredo nem nas páginas livres.
        let mut archive = zip::ZipArchive::new(File::open(&file).unwrap()).unwrap();
        let mut bytes = Vec::new();
        archive.by_name(DATABASE).unwrap().read_to_end(&mut bytes).unwrap();
        let raw = String::from_utf8_lossy(&bytes);
        for secret in ["segredo-da-fonte", "8c1f0d6e", "leitor"] {
            assert!(!raw.contains(secret), "{secret} ficou no backup");
        }

        let target = tempfile::tempdir().unwrap();
        let preview = inspect(target.path(), &Source::File { path: file.to_string_lossy().into() }).unwrap();
        assert_eq!(preview.app_version.as_deref(), Some("0.15.0"));
        assert_eq!(preview.counts.comics, 1);
        assert!(!preview.older);
        assert_eq!(preview.missing_extensions.len(), 1, "o pacote da extensão não está neste computador");
        assert_eq!(preview.repositories[0].url, "https://exemplo.org/r.json");

        prepare_restore(target.path(), &Source::File { path: file.to_string_lossy().into() }).unwrap();
        assert_eq!(apply_pending(target.path()), Some(RestoreOutcome { ok: true, message: None }));
        let conn = db::open(&target.path().join("prancha.db")).unwrap();
        assert_eq!(table(&conn, "SELECT title FROM comics"), ["Um Título"]);
        assert_eq!(conn.query_row("SELECT page_index FROM reading_progress WHERE comic_id = 1", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
        assert_eq!(table(&conn, "SELECT name FROM collections"), ["Favoritas"]);
        assert_eq!(table(&conn, "SELECT key FROM settings ORDER BY key"), ["appearance.theme"]);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM mal_account"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM extension_storage"), 0);
        assert_eq!(table(&conn, "SELECT cover_kind FROM comics"), ["pending"], "a capa é refeita");
    }

    #[test]
    fn restaurar_guarda_os_dados_anteriores_e_troca_mesmo_com_wal() {
        let origin = tempfile::tempdir().unwrap();
        let db_path = filled(origin.path());
        let file = origin.path().join("b.prancha-backup");
        export(&db_path, origin.path(), &file, "0.15.0").unwrap();

        let target = tempfile::tempdir().unwrap();
        let current = target.path().join("prancha.db");
        // Um banco com algo ainda só no WAL, como depois de uma queda: os arquivos são copiados com a conexão
        // ainda aberta noutra pasta (no Windows, um arquivo aberto não pode ser substituído).
        let scratch = tempfile::tempdir().unwrap();
        let crashed = scratch.path().join("prancha.db");
        let open = db::open(&crashed).unwrap();
        open.execute("INSERT INTO collections (name, created_at, updated_at) VALUES ('Só aqui', 1, 1)", []).unwrap();
        for suffix in ["", "-wal", "-shm"] {
            fs::copy(with_suffix(&crashed, suffix), with_suffix(&current, suffix)).unwrap();
        }
        drop(open);
        assert!(fs::metadata(with_suffix(&current, "-wal")).unwrap().len() > 0);

        prepare_restore(target.path(), &Source::File { path: file.to_string_lossy().into() }).unwrap();
        assert!(apply_pending(target.path()).unwrap().ok);
        let copies = list(target.path());
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].kind, AutoKind::Restore);
        let before = Connection::open(auto_dir(target.path()).join(&copies[0].name)).unwrap();
        assert_eq!(table(&before, "SELECT name FROM collections"), ["Só aqui"], "a cópia leva o que estava no WAL");
        let after = db::open(&current).unwrap();
        assert_eq!(table(&after, "SELECT name FROM collections"), ["Favoritas"]);
        assert!(!restore_dir(target.path()).join(PENDING).exists());
    }

    #[test]
    fn backup_de_versao_futura_ou_corrompido_e_recusado_sem_tocar_nos_dados() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = filled(dir.path());
        let file = dir.path().join("a.prancha-backup");
        export(&db_path, dir.path(), &file, "0.15.0").unwrap();
        let before = fs::read(&db_path).unwrap();

        // Esquema mais novo no manifesto.
        let future = dir.path().join("futuro.prancha-backup");
        {
            let mut archive = zip::ZipArchive::new(File::open(&file).unwrap()).unwrap();
            let mut manifest: Manifest = {
                let mut text = String::new();
                archive.by_name(MANIFEST).unwrap().read_to_string(&mut text).unwrap();
                serde_json::from_str(&text).unwrap()
            };
            manifest.schema = db::schema_version() + 1;
            let mut db_bytes = Vec::new();
            archive.by_name(DATABASE).unwrap().read_to_end(&mut db_bytes).unwrap();
            let mut zip = zip::ZipWriter::new(File::create(&future).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(MANIFEST, options).unwrap();
            zip.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
            zip.start_file(DATABASE, options).unwrap();
            zip.write_all(&db_bytes).unwrap();
            zip.finish().unwrap();
        }
        let err = inspect(dir.path(), &Source::File { path: future.to_string_lossy().into() }).unwrap_err();
        assert_eq!(err.code(), "backup_newer");

        // Arquivo cortado pela metade.
        let truncated = dir.path().join("cortado.prancha-backup");
        let bytes = fs::read(&file).unwrap();
        fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();
        assert_eq!(inspect(dir.path(), &Source::File { path: truncated.to_string_lossy().into() }).unwrap_err().code(), "backup_invalid");

        // Banco com páginas estragadas.
        let broken = dir.path().join("estragado.prancha-backup");
        {
            let mut archive = zip::ZipArchive::new(File::open(&file).unwrap()).unwrap();
            let mut manifest = String::new();
            archive.by_name(MANIFEST).unwrap().read_to_string(&mut manifest).unwrap();
            let mut db_bytes = Vec::new();
            archive.by_name(DATABASE).unwrap().read_to_end(&mut db_bytes).unwrap();
            let len = db_bytes.len();
            for b in &mut db_bytes[len / 2..len / 2 + 4096] {
                *b = 0xAB;
            }
            let mut zip = zip::ZipWriter::new(File::create(&broken).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(MANIFEST, options).unwrap();
            zip.write_all(manifest.as_bytes()).unwrap();
            zip.start_file(DATABASE, options).unwrap();
            zip.write_all(&db_bytes).unwrap();
            zip.finish().unwrap();
        }
        assert!(inspect(dir.path(), &Source::File { path: broken.to_string_lossy().into() }).is_err());

        // Um arquivo qualquer.
        let other = dir.path().join("outro.prancha-backup");
        fs::write(&other, b"nada a ver").unwrap();
        assert_eq!(inspect(dir.path(), &Source::File { path: other.to_string_lossy().into() }).unwrap_err().code(), "backup_invalid");

        assert_eq!(fs::read(&db_path).unwrap(), before);
        assert!(!restore_dir(dir.path()).join(PENDING).exists());
    }

    #[test]
    fn destino_sempre_com_a_extensao_do_backup() {
        assert_eq!(with_extension(PathBuf::from("C:/x/meu")), PathBuf::from("C:/x/meu.prancha-backup"));
        assert_eq!(with_extension(PathBuf::from("C:/x/meu.PRANCHA-BACKUP")), PathBuf::from("C:/x/meu.PRANCHA-BACKUP"));
        assert_eq!(with_extension(PathBuf::from("C:/x/meu.zip")), PathBuf::from("C:/x/meu.zip.prancha-backup"));
        assert!(suggested_name().starts_with("Prancha-") && suggested_name().ends_with(".prancha-backup"));
    }

    #[test]
    fn copia_automatica_fora_da_pasta_e_recusada() {
        let dir = tempfile::tempdir().unwrap();
        filled(dir.path());
        for name in ["../prancha.db", "diaria-x.db/../../prancha.db", "qualquer.db", ""] {
            let err = inspect(dir.path(), &Source::Auto { name: name.into() }).unwrap_err();
            assert_eq!(err.code(), "backup_not_found", "{name}");
        }
    }

    #[test]
    fn backup_de_esquema_antigo_e_restaurado_e_migrado() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("antigo.db");
        {
            let conn = Connection::open(&old).unwrap();
            for sql in &db::MIGRATIONS[..9] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 9).unwrap();
            conn.execute(
                "INSERT INTO comics (path, file_name, title, format, fingerprint, added_at, updated_at) VALUES ('a', 'a.cbz', 'Antiga', 'cbz', 'f', 1, 1)",
                [],
            )
            .unwrap();
        }
        let auto = auto_dir(dir.path());
        fs::create_dir_all(&auto).unwrap();
        fs::copy(&old, auto.join("diaria-20260101-000000.db")).unwrap();
        let preview = inspect(dir.path(), &Source::Auto { name: "diaria-20260101-000000.db".into() }).unwrap();
        assert!(preview.older);
        assert_eq!(preview.schema, 9);

        prepare_restore(dir.path(), &Source::Auto { name: "diaria-20260101-000000.db".into() }).unwrap();
        assert!(apply_pending(dir.path()).unwrap().ok);
        let conn = db::open(&dir.path().join("prancha.db")).unwrap();
        assert_eq!(schema_of(&conn).unwrap(), db::schema_version());
        assert_eq!(table(&conn, "SELECT title FROM comics"), ["Antiga"]);
    }

    #[test]
    fn migrar_faz_copia_antes_e_guarda_so_as_duas_mais_novas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prancha.db");
        // Um banco parado na versão anterior à atual, copiado de novo a cada rodada para forçar a migração.
        let older = db::schema_version() - 1;
        let template = dir.path().join("modelo.db");
        {
            let conn = Connection::open(&template).unwrap();
            for sql in &db::MIGRATIONS[..older as usize] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", older).unwrap();
        }
        for _ in 0..3 {
            fs::copy(&template, &path).unwrap();
            db::open(&path).unwrap();
            std::thread::sleep(Duration::from_millis(1100));
        }
        let copies = list(dir.path());
        assert_eq!(copies.len(), 2);
        let prefix = format!("antes-da-v{older}-para-v{}-", db::schema_version());
        assert!(copies.iter().all(|c| c.kind == AutoKind::Migration && c.name.starts_with(&prefix)), "{copies:?}");
        // Um banco novo, que não migra de versão nenhuma, não faz cópia.
        let fresh = tempfile::tempdir().unwrap();
        db::open(&fresh.path().join("prancha.db")).unwrap();
        assert!(list(fresh.path()).is_empty());
    }

    #[test]
    fn copia_diaria_uma_por_dia_e_quatro_guardadas() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = filled(dir.path());
        assert!(daily(&db_path, dir.path()).unwrap());
        assert!(!daily(&db_path, dir.path()).unwrap(), "a segunda no mesmo dia não acontece");
        let auto = auto_dir(dir.path());
        // Cópias antigas, de dias anteriores.
        for day in 1..=5 {
            let name = auto.join(format!("diaria-202601{day:02}-000000.db"));
            fs::copy(&db_path, &name).unwrap();
            let old = SystemTime::now() - Duration::from_secs(86_400 * (10 - day));
            File::options().write(true).open(&name).unwrap().set_modified(old).unwrap();
        }
        rotate(&auto, AutoKind::Daily);
        let names: Vec<_> = list(dir.path()).into_iter().map(|c| c.name).collect();
        assert_eq!(names.len(), 4);
        assert!(!names.iter().any(|n| n == "diaria-20260101-000000.db" || n == "diaria-20260102-000000.db"));
    }

    #[test]
    fn falha_na_troca_mantem_os_dados_e_avisa() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = filled(dir.path());
        let before = table(&Connection::open(&db_path).unwrap(), "SELECT title FROM comics");
        fs::create_dir_all(restore_dir(dir.path())).unwrap();
        fs::write(restore_dir(dir.path()).join(PENDING), b"isto nao e um banco").unwrap();
        let outcome = apply_pending(dir.path()).unwrap();
        assert!(!outcome.ok);
        assert!(apply_pending(dir.path()).is_none(), "o pendente estragado não fica para a próxima abertura");
        assert!(!restore_dir(dir.path()).join(PENDING).exists());
        assert_eq!(table(&db::open(&db_path).unwrap(), "SELECT title FROM comics"), before);
    }
}
