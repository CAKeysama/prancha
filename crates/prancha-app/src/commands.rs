//! Comandos expostos à interface. Operações de disco/banco rodam fora da thread principal.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tauri::utils::config::BundleType;
#[cfg(not(target_os = "android"))]
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, State};
#[cfg(not(target_os = "android"))]
use tauri::{WebviewUrl, WebviewWindowBuilder};
#[cfg(not(target_os = "android"))]
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
#[cfg(desktop)]
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

use crate::backup;
use crate::core::Core;
use crate::covers::{self, COVER_PARAMS_VERSION};
use crate::error::{AppError, AppResult};
use crate::extensions::doh::{self, Provider};
use crate::extensions::downloads::{self, DownloadView};
use crate::extensions::install::{self, InstalledExtension};
use crate::extensions::net::Cancel;
use crate::extensions::recommended::{self, RecommendedList};
use crate::extensions::reading::{self, ChapterReadInfo};
use crate::extensions::repository::{self, CatalogItem, CatalogQuery, RepositoryInfo, RepositoryPreview};
use crate::extensions::sources::{self, BrowsePage, ChapterSession, ComicOrigin, Listing, SeriesCard, SeriesView, SourceSummary};
#[cfg(not(target_os = "android"))]
use crate::extensions::suwayomi;
use crate::extensions::updates::{self as extension_updates, PendingUpdate, UpdateAllReport};
use crate::formats;
#[cfg(not(target_os = "android"))]
use crate::formats::COMIC_EXTENSIONS;
use crate::guided::{self, store::{self, GuidedPage, GuidedRegion}};
use crate::import::{self, EVENT_LIBRARY};
use crate::location;
use crate::library::{
    self, CollectionInfo, ComicDetails, ComicSummary, HomeData, LibraryQuery, MetadataPatch, Progress,
};
use crate::notifications::{self, NotificationPage};
use crate::pages::dir_size;
use crate::updates;

type S<'a> = State<'a, Arc<Core>>;

async fn blocking<T: Send + 'static>(
    core: &Arc<Core>,
    f: impl FnOnce(&Core) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    let core = core.clone();
    tauri::async_runtime::spawn_blocking(move || f(&core))
        .await
        .map_err(|e| AppError::user("internal", format!("Falha interna: {e}")))?
}

fn library_changed(core: &Core) {
    (core.emit)(EVENT_LIBRARY, json!({}));
}

/// Como `blocking`, e avisa a interface de que a biblioteca mudou quando `f` dá certo.
async fn changing<T: Send + 'static>(
    core: &Arc<Core>,
    f: impl FnOnce(&Core) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    blocking(core, move |c| {
        let out = f(c)?;
        library_changed(c);
        Ok(out)
    })
    .await
}

// ---------------------------------------------------------------------------
// App e configurações
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    tauri_version: String,
    schema_version: i64,
}

#[tauri::command]
pub async fn get_app_info(app: AppHandle) -> AppResult<AppInfo> {
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        tauri_version: tauri::VERSION.to_string(),
        schema_version: crate::db::schema_version(),
    })
}

// ---------------------------------------------------------------------------
// Diagnóstico (registro local, nada sai do computador)
// ---------------------------------------------------------------------------

/// Erros da interface entram no mesmo arquivo de registro, com limite por minuto e filtro de privacidade.
#[tauri::command]
pub fn diagnostics_log(level: String, scope: String, message: String, detail: Option<String>) {
    crate::diagnostics::log_from_ui(&level, &scope, &message, detail.as_deref());
}

#[tauri::command]
pub async fn diagnostics_status(state: S<'_>) -> AppResult<crate::diagnostics::Status> {
    blocking(&state, |c| crate::diagnostics::status(&c.db())).await
}

/// Texto para a pessoa copiar e colar num relato de problema. Só é gerado quando ela pede.
#[tauri::command]
pub async fn diagnostics_report(app: AppHandle, state: S<'_>) -> AppResult<String> {
    let meta = crate::diagnostics::ReportMeta {
        version: app.package_info().version.to_string(),
        tauri: tauri::VERSION.to_string(),
        webview: tauri::webview_version().unwrap_or_else(|_| "?".into()),
        os: String::new(),
    };
    blocking(&state, move |c| {
        let meta = crate::diagnostics::ReportMeta { os: crate::diagnostics::os_description(), ..meta };
        Ok(crate::diagnostics::report(&c.db(), &c.paths.data_dir, &meta, c.telemetry.enabled(), crate::diagnostics::previous_run_crashed()))
    })
    .await
}

#[tauri::command]
pub async fn diagnostics_open_logs(app: AppHandle, state: S<'_>) -> AppResult<()> {
    let dir = crate::diagnostics::log_dir(&state.paths.data_dir);
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| AppError::user("opener", format!("Não foi possível abrir a pasta ({e}).")))
}

#[tauri::command]
pub async fn get_settings(state: S<'_>) -> AppResult<HashMap<String, Value>> {
    blocking(&state, |c| library::get_settings(&c.db())).await
}

#[tauri::command]
pub async fn set_setting(state: S<'_>, key: String, value: Value) -> AppResult<()> {
    // O consentimento da telemetria só muda pelos comandos dela, que também param os envios.
    if crate::telemetry::is_reserved(&key) {
        return Err(AppError::user("invalid", "Esta configuração só muda pela tela de Privacidade."));
    }
    blocking(&state, move |c| {
        library::set_setting(&c.db(), &key, &value)?;
        if key == doh::SETTING {
            let provider = Provider::from_setting(value.as_str());
            if c.net.doh().provider() != provider {
                c.net.doh().set_provider(provider);
                // O servidor das fontes do Mihon só lê o túnel ao iniciar: o próximo uso o inicia com a escolha nova.
                #[cfg(not(target_os = "android"))]
                suwayomi::stop(c);
                // No Android as extensões rodam no app: o resolvedor delas troca na hora.
                #[cfg(target_os = "android")]
                crate::extensions::mihon::set_dns(value.as_str());
            }
        }
        // No Android a passagem automática roda no app, junto das extensões: troca na hora. No Windows, o solver lê a
        // configuração a cada verificação.
        #[cfg(target_os = "android")]
        if key == "sources.autoVerify" {
            crate::extensions::mihon::set_auto_verify(value.as_bool().unwrap_or(true));
        }
        Ok(())
    })
    .await
}

// ---------------------------------------------------------------------------
// Biblioteca
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_comics(state: S<'_>, query: LibraryQuery) -> AppResult<Vec<ComicSummary>> {
    blocking(&state, move |c| library::list_comics(&c.db(), &query)).await
}

#[tauri::command]
pub async fn get_home(state: S<'_>) -> AppResult<HomeData> {
    blocking(&state, |c| library::home(&c.db())).await
}

#[tauri::command]
pub async fn get_comic(state: S<'_>, id: i64) -> AppResult<ComicDetails> {
    blocking(&state, move |c| {
        // Confere a existência do arquivo a cada abertura dos detalhes.
        let info = library::file_info(&c.db(), id)?;
        let exists = location::exists(Path::new(&info.path));
        if exists == info.missing {
            library::set_missing(&c.db(), id, !exists)?;
        }
        library::details(&c.db(), id)
    })
    .await
}

#[tauri::command]
pub async fn list_tags(state: S<'_>) -> AppResult<Vec<String>> {
    blocking(&state, |c| library::all_tags(&c.db())).await
}

#[tauri::command]
pub async fn update_metadata(state: S<'_>, id: i64, patch: MetadataPatch) -> AppResult<ComicDetails> {
    changing(&state, move |c| {
        let mut db = c.db();
        library::update_metadata(&mut db, id, &patch)?;
        library::details(&db, id)
    })
    .await
}

#[tauri::command]
pub async fn set_favorite(state: S<'_>, id: i64, favorite: bool) -> AppResult<()> {
    changing(&state, move |c| library::set_favorite(&c.db(), id, favorite)).await
}

#[tauri::command]
pub async fn set_read_status(state: S<'_>, id: i64, status: String) -> AppResult<()> {
    changing(&state, move |c| library::set_read_status(&c.db(), id, &status)).await
}

#[tauri::command]
pub async fn reset_progress(state: S<'_>, id: i64) -> AppResult<()> {
    changing(&state, move |c| library::reset_progress(&c.db(), id)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveResult {
    trashed: bool,
}

#[cfg(desktop)]
fn move_to_trash(path: &str) -> AppResult<()> {
    trash::delete(path).map_err(|e| {
        AppError::user(
            "trash_failed",
            format!("Não foi possível mover o arquivo original para a Lixeira ({e}). Nada foi removido."),
        )
    })
}

/// O Android não tem Lixeira para arquivos de outras pastas; apagar o original chega com o acesso a pastas.
#[cfg(mobile)]
fn move_to_trash(_path: &str) -> AppResult<()> {
    Err(AppError::user("trash_failed", "No Android ainda não dá para apagar o arquivo original. Nada foi removido."))
}

/// Remove do catálogo. Com `delete_original`, o arquivo vai para a Lixeira do sistema (reversível).
#[tauri::command]
pub async fn remove_comic(state: S<'_>, id: i64, delete_original: bool) -> AppResult<RemoveResult> {
    changing(&state, move |c| {
        let info = library::file_info(&c.db(), id)?;
        let trashed = delete_original && location::exists(Path::new(&info.path));
        if trashed {
            move_to_trash(&info.path)?;
        }
        library::delete_comic(&c.db(), id)?;
        if let Some(file) = info.cover_file {
            let _ = std::fs::remove_file(c.paths.covers.join(file));
        }
        c.pages.forget_comic(id);
        Ok(RemoveResult { trashed })
    })
    .await
}

/// A mesma ação para várias HQs e obras (M26). Tudo ou nada; marcar como lido não vai ao MyAnimeList.
#[tauri::command]
pub async fn library_batch(state: S<'_>, selection: crate::batch::Selection, action: crate::batch::BatchAction) -> AppResult<crate::batch::BatchOutcome> {
    let core = state.inner().clone();
    changing(&state, move |_| crate::batch::apply(&core, &selection, &action)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelocateResult {
    /// `false` quando o usuário cancelou o seletor.
    picked: bool,
    /// O conteúdo novo é idêntico ao registrado.
    matched: bool,
    updated: bool,
    path: Option<String>,
}

/// Localiza novamente o arquivo de uma HQ ausente. Se o conteúdo for diferente,
/// só atualiza quando `force` for verdadeiro (a interface pede confirmação).
#[tauri::command]
pub async fn relocate_comic(app: AppHandle, state: S<'_>, id: i64, path: Option<String>, force: bool) -> AppResult<RelocateResult> {
    let core = state.inner().clone();
    let info = blocking(&core, move |c| library::file_info(&c.db(), id)).await?;
    let picked = match path {
        Some(p) => Some(PathBuf::from(p)),
        None => {
            let is_folder = info.format == "folder";
            pick_paths(app, if is_folder { PickMode::Folder } else { PickMode::Files }, "Localizar o arquivo da HQ")
                .await?
                .and_then(|v| v.into_iter().next())
        }
    };
    let Some(picked) = picked else {
        return Ok(RelocateResult { picked: false, matched: false, updated: false, path: None });
    };
    blocking(&core, move |c| {
        let path = import::canonical(&picked)?;
        let format = formats::detect(&path)?;
        let listing = formats::list(format, &path)?;
        let fp = import::fingerprint(format, &path, &listing)?;
        let matched = fp == info.fingerprint;
        if !matched && !force {
            return Ok(RelocateResult { picked: true, matched, updated: false, path: Some(path.to_string_lossy().into()) });
        }
        let path_str = path.to_string_lossy().to_string();
        if let Some(other) = library::find_by_path(&c.db(), &path_str)? {
            if other != id {
                return Err(AppError::user("duplicate", "Esse arquivo já está registrado como outra HQ da biblioteca."));
            }
        }
        let size = import::content_size(format, &listing, &location::metadata(&path)?);
        {
            let db = c.db();
            library::relink(&db, id, &path_str, &import::display_name(&path), size)?;
            if !matched {
                library::set_content(&db, id, &fp, format.as_str(), import::known_page_count(format, &listing))?;
                import::apply_cover(&db, &c.paths.covers, id, format, &path, &listing)?;
            }
        }
        c.pages.forget_comic(id);
        library_changed(c);
        Ok(RelocateResult { picked: true, matched, updated: true, path: Some(path_str) })
    })
    .await
}

#[tauri::command]
pub async fn reveal_comic(app: AppHandle, state: S<'_>, id: i64) -> AppResult<()> {
    let info = blocking(&state, move |c| library::file_info(&c.db(), id)).await?;
    if !location::exists(Path::new(&info.path)) {
        return Err(AppError::user("file_missing", "O arquivo não está mais nesse local."));
    }
    app.opener()
        .reveal_item_in_dir(&info.path)
        .map_err(|e| AppError::user("opener", format!("Não foi possível abrir a pasta ({e}).")))
}

#[tauri::command]
pub async fn open_data_dir(app: AppHandle, state: S<'_>) -> AppResult<()> {
    app.opener()
        .open_path(state.paths.data_dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| AppError::user("opener", format!("Não foi possível abrir a pasta ({e}).")))
}

// ---------------------------------------------------------------------------
// Cópias de segurança
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn backup_list(state: S<'_>) -> AppResult<Vec<backup::AutoCopy>> {
    blocking(&state, |c| Ok(backup::list(&c.paths.data_dir))).await
}

/// Pede o destino e exporta. `None` quando a pessoa cancela o diálogo.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn backup_export(app: AppHandle, state: S<'_>) -> AppResult<Option<String>> {
    let dest = match e2e_pick() {
        Some(picked) => picked.and_then(|paths| paths.into_iter().next()),
        None => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                app.dialog()
                    .file()
                    .set_title("Exportar backup do Prancha")
                    .set_file_name(backup::suggested_name())
                    .add_filter("Backup do Prancha", &[backup::EXTENSION])
                    .blocking_save_file()
                    .and_then(|f| f.into_path().ok())
            })
            .await
            .map_err(|e| AppError::user("internal", e.to_string()))?
        }
    };
    let Some(dest) = dest else { return Ok(None) };
    let dest = backup::with_extension(dest);
    let version = app.package_info().version.to_string();
    blocking(&state, move |c| {
        backup::export(&c.paths.db, &c.paths.data_dir, &dest, &version)?;
        log::info!("backup exportado");
        Ok(Some(dest.to_string_lossy().to_string()))
    })
    .await
}

/// No Android a pasta do app é privada: o backup é feito nela e copiado para onde a pessoa escolher no seletor do
/// sistema. Devolve o nome do arquivo salvo.
#[cfg(target_os = "android")]
#[tauri::command]
pub async fn backup_export(app: AppHandle, state: S<'_>) -> AppResult<Option<String>> {
    let version = app.package_info().version.to_string();
    let name = backup::suggested_name();
    let staged = blocking(&state, {
        let name = name.clone();
        move |c| {
            let folder = c.paths.data_dir.join("backups").join("para-salvar");
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder)?;
            let file = folder.join(&name);
            backup::export(&c.paths.db, &c.paths.data_dir, &file, &version)?;
            Ok(file)
        }
    })
    .await?;
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let saved = crate::android::save_copy_as(&app, &name, "application/octet-stream", &staged);
        if let Some(folder) = staged.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
        saved
    })
    .await
    .map_err(|e| AppError::user("internal", e.to_string()))?
    .map_err(|e| AppError::user("backup_write", format!("Não foi possível salvar o backup: {e}")))?;
    if saved.is_some() {
        log::info!("backup exportado");
    }
    Ok(saved)
}

/// Escolhe um `.prancha-backup` para restaurar. `None` quando a pessoa cancela.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn backup_pick(app: AppHandle) -> AppResult<Option<String>> {
    let picked = match e2e_pick() {
        Some(picked) => picked.and_then(|paths| paths.into_iter().next()),
        None => tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Restaurar backup do Prancha")
                .add_filter("Backup do Prancha", &[backup::EXTENSION])
                .blocking_pick_file()
                .and_then(|f| f.into_path().ok())
        })
        .await
        .map_err(|e| AppError::user("internal", e.to_string()))?,
    };
    Ok(picked.map(|p| p.to_string_lossy().to_string()))
}

/// No Android o arquivo escolhido é um endereço `content://`: vem para a pasta do app, onde o núcleo lê e confere.
#[cfg(target_os = "android")]
#[tauri::command]
pub async fn backup_pick(app: AppHandle, state: S<'_>) -> AppResult<Option<String>> {
    let folder = state.paths.data_dir.join("backups").join("escolhido");
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let _ = std::fs::remove_dir_all(&folder);
        crate::android::pick_copy(&app, &folder)
    })
    .await
    .map_err(|e| AppError::user("internal", e.to_string()))?
    .map_err(|e| AppError::user("backup_read", format!("Não foi possível ler o arquivo escolhido: {e}")))?;
    Ok(picked.map(|p| p.to_string_lossy().to_string()))
}

/// Valida e mostra o que o backup traz. Não muda nada nos dados atuais.
#[tauri::command]
pub async fn backup_inspect(state: S<'_>, source: backup::Source) -> AppResult<backup::Preview> {
    blocking(&state, move |c| backup::inspect(&c.paths.data_dir, &source)).await
}

/// Deixa o backup pronto para a troca e reinicia o app, que troca os dados antes de abrir o banco.
#[tauri::command]
pub async fn backup_restore(app: AppHandle, state: S<'_>, source: backup::Source) -> AppResult<()> {
    blocking(&state, move |c| backup::prepare_restore(&c.paths.data_dir, &source)).await?;
    log::info!("restauração preparada; reiniciando");
    // Um instante para a resposta chegar à interface, que mostra "Reiniciando…".
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        // Nos testes E2E o app só fecha: quem reabre é o teste, que não acompanharia um processo novo.
        #[cfg(debug_assertions)]
        if std::env::var_os("PRANCHA_E2E_PICK_FILE").is_some() {
            app.exit(0);
            return;
        }
        #[cfg(target_os = "android")]
        if let Err(e) = crate::android::relaunch(&app) {
            log::warn!("o app não reabriu sozinho: {e}");
        }
        #[cfg(not(target_os = "android"))]
        app.restart();
    });
    Ok(())
}

/// Resultado da restauração feita nesta abertura, uma vez.
#[tauri::command]
pub fn backup_status() -> Option<backup::RestoreOutcome> {
    backup::take_outcome()
}

// ---------------------------------------------------------------------------
// Importação
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PickMode {
    Files,
    Folder,
}

/// Em builds de depuração, `PRANCHA_E2E_PICK_FILE` aponta para um JSON
/// (`{"paths": [...]}` ou `{"cancel": true}`) consumido no lugar do diálogo nativo,
/// para que os testes E2E possam automatizar a escolha. A importação continua real.
#[cfg(debug_assertions)]
fn e2e_pick() -> Option<Option<Vec<PathBuf>>> {
    let file = std::env::var_os("PRANCHA_E2E_PICK_FILE")?;
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    let v: Value = serde_json::from_str(&text).ok()?;
    if v.get("cancel").and_then(Value::as_bool) == Some(true) {
        return Some(None);
    }
    let paths = v.get("paths")?.as_array()?.iter().filter_map(|p| p.as_str().map(PathBuf::from)).collect();
    Some(Some(paths))
}

#[cfg(not(debug_assertions))]
fn e2e_pick() -> Option<Option<Vec<PathBuf>>> {
    None
}

async fn pick_paths(app: AppHandle, mode: PickMode, title: &str) -> AppResult<Option<Vec<PathBuf>>> {
    if let Some(result) = e2e_pick() {
        return Ok(result);
    }
    // No Android, o seletor do sistema: devolve endereços content:// com a permissão de leitura guardada.
    #[cfg(target_os = "android")]
    {
        let _ = title;
        tauri::async_runtime::spawn_blocking(move || crate::android::pick(&app, matches!(mode, PickMode::Folder)))
            .await
            .map_err(|e| AppError::user("internal", e.to_string()))?
            .map_err(|e| AppError::user("internal", e.to_string()))
    }
    #[cfg(not(target_os = "android"))]
    {
        let title = title.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            let dialog = app.dialog().file().set_title(&title);
            let picked = match mode {
                PickMode::Files => dialog
                    .add_filter("Quadrinhos (CBZ, CBR, CB7, CBT, PDF)", COMIC_EXTENSIONS)
                    .blocking_pick_files()
                    .map(|v| v.into_iter().filter_map(|f| f.into_path().ok()).collect::<Vec<_>>()),
                #[cfg(desktop)]
                PickMode::Folder => dialog.blocking_pick_folder().and_then(|f| f.into_path().ok()).map(|p| vec![p]),
                #[cfg(mobile)]
                PickMode::Folder => None,
            };
            Ok(picked)
        })
        .await
        .map_err(|e| AppError::user("internal", e.to_string()))?
    }
}

/// A HQ que outro app abriu (Android) e que a interface ainda não mostrou.
#[derive(Default)]
pub struct OpenedComic(pub std::sync::Mutex<Option<i64>>);

#[tauri::command]
pub fn take_opened_comic(opened: State<'_, OpenedComic>) -> Option<i64> {
    opened.0.lock().unwrap().take()
}

/// O atalho do ícone ou o toque num widget (Android) que abriu o app e que a interface ainda não atendeu.
#[derive(Default)]
pub struct ChosenShortcut(pub std::sync::Mutex<Option<String>>);

#[tauri::command]
pub fn take_shortcut(chosen: State<'_, ChosenShortcut>) -> Option<String> {
    chosen.0.lock().unwrap().take()
}

// A tela no Android (barras do sistema, leitor em tela cheia, Voltar na tela inicial). No desktop não fazem nada:
// lá a tela cheia do leitor é a da janela.

/// Leitor em tela cheia, sem as barras do sistema.
#[tauri::command]
pub async fn screen_immersive(app: AppHandle, on: bool) -> AppResult<()> {
    #[cfg(target_os = "android")]
    tauri::async_runtime::spawn_blocking(move || crate::android::set_immersive(&app, on))
        .await
        .map_err(|e| AppError::user("internal", e.to_string()))?
        .map_err(|e| AppError::user("internal", e.to_string()))?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, on);
    Ok(())
}

/// A cor atrás das barras do sistema e o tom dos ícones delas, iguais ao tema do app.
#[tauri::command]
pub async fn screen_bars(app: AppHandle, dark: bool, color: String) -> AppResult<()> {
    #[cfg(target_os = "android")]
    tauri::async_runtime::spawn_blocking(move || crate::android::set_bars(&app, dark, &color))
        .await
        .map_err(|e| AppError::user("internal", e.to_string()))?
        .map_err(|e| AppError::user("internal", e.to_string()))?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, dark, color);
    Ok(())
}

/// Abre o teclado no campo já focado: o WebView só faz isso sozinho quando a pessoa toca no campo.
#[tauri::command]
pub async fn screen_keyboard(app: AppHandle) -> AppResult<()> {
    #[cfg(target_os = "android")]
    tauri::async_runtime::spawn_blocking(move || crate::android::show_keyboard(&app))
        .await
        .map_err(|e| AppError::user("internal", e.to_string()))?
        .map_err(|e| AppError::user("internal", e.to_string()))?;
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

/// Voltar na tela inicial: o app vai para segundo plano.
#[tauri::command]
pub async fn screen_leave(app: AppHandle) -> AppResult<()> {
    #[cfg(target_os = "android")]
    tauri::async_runtime::spawn_blocking(move || crate::android::move_to_back(&app))
        .await
        .map_err(|e| AppError::user("internal", e.to_string()))?
        .map_err(|e| AppError::user("internal", e.to_string()))?;
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

#[tauri::command]
pub async fn pick_import_paths(app: AppHandle, mode: PickMode) -> AppResult<Option<Vec<String>>> {
    let title = match mode {
        PickMode::Files => "Adicionar quadrinhos",
        PickMode::Folder => "Adicionar uma pasta de quadrinhos",
    };
    Ok(pick_paths(app, mode, title)
        .await?
        .map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect()))
}

#[tauri::command]
pub async fn start_import(state: S<'_>, paths: Vec<String>) -> AppResult<i64> {
    if paths.is_empty() {
        return Err(AppError::user("invalid", "Nenhum arquivo foi selecionado."));
    }
    blocking(&state, move |c| {
        let job_id = library::create_import_job(&c.db())?;
        c.importer.enqueue_import(job_id, paths.into_iter().map(PathBuf::from).collect());
        Ok(job_id)
    })
    .await
}

#[tauri::command]
pub async fn cancel_import(state: S<'_>, job_id: i64) -> AppResult<bool> {
    Ok(state.importer.cancel(job_id))
}

// ---------------------------------------------------------------------------
// Leitor
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderSession {
    comic: ComicSummary,
    path: String,
    page_count: i64,
    start: Progress,
    #[serde(flatten)]
    reader: library::ReaderPrefs,
}

#[tauri::command]
pub async fn open_comic(state: S<'_>, id: i64) -> AppResult<ReaderSession> {
    blocking(&state, move |c| {
        let info = library::file_info(&c.db(), id)?;
        if !location::exists(Path::new(&info.path)) {
            library::set_missing(&c.db(), id, true)?;
            library_changed(c);
            return Err(AppError::user(
                "file_missing",
                format!(
                    "O arquivo desta HQ não foi encontrado em “{}”. Abra os detalhes e use “Localizar arquivo” para indicar o novo local.",
                    info.path
                ),
            ));
        }
        if info.missing {
            library::set_missing(&c.db(), id, false)?;
        }
        let listing = c.pages.listing(&info)?;
        let mut count = listing.page_count as i64;
        if count == 0 {
            // PDF muito grande: o PDF.js informará o total ao abrir.
            count = info.page_count.unwrap_or(0);
        }
        let db = c.db();
        if count > 0 && info.page_count != Some(count) {
            library::set_page_count(&db, id, count)?;
        }
        let start = library::mark_opened(&db, id, count.max(1))?;
        let comic = library::summary(&db, id)?;
        let reader = library::reader_prefs(&db, id)?;
        drop(db);
        library_changed(c);
        Ok(ReaderSession { comic, path: info.path, page_count: count, start, reader })
    })
    .await
}

#[tauri::command]
pub async fn save_progress(state: S<'_>, id: i64, page_index: i64, page_count: i64, scroll_ratio: f64) -> AppResult<String> {
    changing(&state, move |c| library::save_progress(&c.db(), id, page_index, page_count, scroll_ratio)).await
}

/// O PDF.js informa o número real de páginas de um PDF.
#[tauri::command]
pub async fn set_pdf_page_count(state: S<'_>, id: i64, page_count: i64) -> AppResult<()> {
    if page_count <= 0 {
        return Err(AppError::user("invalid", "Número de páginas inválido."));
    }
    blocking(&state, move |c| {
        let info = library::file_info(&c.db(), id)?;
        if info.format != "pdf" {
            return Err(AppError::user("invalid", "Apenas PDFs aceitam essa atualização."));
        }
        if info.page_count != Some(page_count) {
            library::set_page_count(&c.db(), id, page_count)?;
            library_changed(c);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn pending_pdf_covers(state: S<'_>) -> AppResult<Vec<i64>> {
    blocking(&state, |c| library::pending_covers(&c.db(), true)).await
}

/// Recebe a primeira página de um PDF renderizada pelo PDF.js. Os bytes são validados
/// e normalizados no backend antes de virarem miniatura.
#[tauri::command]
pub async fn save_pdf_cover(state: S<'_>, id: i64, image: Vec<u8>, page_count: Option<i64>) -> AppResult<()> {
    changing(&state, move |c| {
        let info = library::file_info(&c.db(), id)?;
        if info.format != "pdf" {
            return Err(AppError::user("invalid", "Apenas PDFs aceitam capa renderizada pela interface."));
        }
        let db = c.db();
        if let Some(n) = page_count.filter(|n| *n > 0) {
            if info.page_count != Some(n) {
                library::set_page_count(&db, id, n)?;
            }
        }
        match covers::normalize_rendered(&image) {
            Ok(jpeg) => {
                let file = import::write_cover_file(&c.paths.covers, id, &jpeg)?;
                library::set_cover(&db, id, "first_page", Some(&file), Some(0), None, COVER_PARAMS_VERSION)?;
            }
            Err(e) => library::set_cover(&db, id, "placeholder", None, None, Some(&e), COVER_PARAMS_VERSION)?,
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn report_pdf_cover_failure(state: S<'_>, id: i64, message: String) -> AppResult<()> {
    changing(&state, move |c| {
        let msg: String = message.chars().take(300).collect();
        library::set_cover(&c.db(), id, "placeholder", None, None, Some(&msg), COVER_PARAMS_VERSION)
    })
    .await
}

// ---------------------------------------------------------------------------
// Leitura Guiada
// ---------------------------------------------------------------------------

/// Analisa os bytes de uma página e grava o resultado. Uma análise por vez, para não repetir
/// o trabalho quando a pré-carga e a leitura pedem a mesma página.
fn analyze_page(c: &Core, info: &library::ComicFileInfo, page: i64, rtl: bool, image: &[u8]) -> AppResult<GuidedPage> {
    let decoded = covers::decode_limited(image)
        .map_err(|e| AppError::user("undecodable", format!("Não foi possível analisar esta página ({e}).")))?;
    let analysis = guided::analyze(&decoded);
    let mut db = c.db();
    store::save_analysis(&mut db, info.id, page, &info.fingerprint, &analysis)?;
    store::read_page(&db, info.id, page, &info.fingerprint, rtl)?
        .ok_or_else(|| AppError::user("internal", "A análise não foi gravada."))
}

/// Regiões da página: correções do usuário ou análise automática (feita agora, se faltar).
/// PDFs são desenhados pela interface: sem análise guardada, devolve `None` e ela envia a imagem.
#[tauri::command]
pub async fn guided_page(state: S<'_>, comic_id: i64, page_index: i64, rtl: bool) -> AppResult<Option<GuidedPage>> {
    blocking(&state, move |c| {
        let info = library::file_info(&c.db(), comic_id)?;
        let _one_at_a_time = c.guided_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(page) = store::read_page(&c.db(), comic_id, page_index, &info.fingerprint, rtl)? {
            return Ok(Some(page));
        }
        if info.format == "pdf" {
            return Ok(None);
        }
        let (bytes, _) = c.pages.read_page(&info, page_index as usize)?;
        analyze_page(c, &info, page_index, rtl, &bytes).map(Some)
    })
    .await
}

/// Recebe uma página de PDF desenhada pelo PDF.js.
#[tauri::command]
pub async fn guided_analyze_image(state: S<'_>, comic_id: i64, page_index: i64, rtl: bool, image: Vec<u8>) -> AppResult<GuidedPage> {
    blocking(&state, move |c| {
        let info = library::file_info(&c.db(), comic_id)?;
        let _one_at_a_time = c.guided_lock.lock().unwrap_or_else(|e| e.into_inner());
        analyze_page(c, &info, page_index, rtl, &image)
    })
    .await
}

#[tauri::command]
pub async fn guided_save_corrections(state: S<'_>, comic_id: i64, page_index: i64, regions: Vec<GuidedRegion>) -> AppResult<()> {
    blocking(&state, move |c| {
        let info = library::file_info(&c.db(), comic_id)?;
        store::save_corrections(&mut c.db(), comic_id, page_index, &info.fingerprint, &regions)
    })
    .await
}

#[tauri::command]
pub async fn guided_clear_corrections(state: S<'_>, comic_id: i64, page_index: i64) -> AppResult<()> {
    blocking(&state, move |c| store::clear_corrections(&mut c.db(), comic_id, page_index)).await
}

// ---------------------------------------------------------------------------
// Coleções
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_collections(state: S<'_>) -> AppResult<Vec<CollectionInfo>> {
    blocking(&state, |c| library::list_collections(&c.db())).await
}

#[tauri::command]
pub async fn create_collection(state: S<'_>, name: String) -> AppResult<i64> {
    blocking(&state, move |c| library::create_collection(&c.db(), &name)).await
}

#[tauri::command]
pub async fn rename_collection(state: S<'_>, id: i64, name: String) -> AppResult<()> {
    blocking(&state, move |c| library::rename_collection(&c.db(), id, &name)).await
}

#[tauri::command]
pub async fn delete_collection(state: S<'_>, id: i64) -> AppResult<()> {
    changing(&state, move |c| library::delete_collection(&c.db(), id)).await
}

#[tauri::command]
pub async fn set_comic_collections(state: S<'_>, comic_id: i64, collection_ids: Vec<i64>) -> AppResult<()> {
    changing(&state, move |c| library::set_comic_collections(&mut c.db(), comic_id, &collection_ids)).await
}

#[tauri::command]
pub async fn add_to_collection(state: S<'_>, collection_id: i64, comic_ids: Vec<i64>) -> AppResult<()> {
    changing(&state, move |c| library::add_to_collection(&mut c.db(), collection_id, &comic_ids)).await
}

#[tauri::command]
pub async fn remove_from_collection(state: S<'_>, collection_id: i64, comic_id: i64) -> AppResult<()> {
    changing(&state, move |c| library::remove_from_collection(&c.db(), collection_id, comic_id)).await
}

// ---------------------------------------------------------------------------
// Armazenamento e manutenção
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    data_dir: String,
    database_bytes: u64,
    covers_bytes: u64,
    pages_bytes: u64,
    online_bytes: u64,
}

#[tauri::command]
pub async fn storage_info(state: S<'_>) -> AppResult<StorageInfo> {
    blocking(&state, |c| {
        let db_bytes = ["prancha.db", "prancha.db-wal", "prancha.db-shm"]
            .iter()
            .filter_map(|f| std::fs::metadata(c.paths.data_dir.join(f)).ok())
            .map(|m| m.len())
            .sum();
        Ok(StorageInfo {
            data_dir: c.paths.data_dir.to_string_lossy().to_string(),
            database_bytes: db_bytes,
            covers_bytes: dir_size(&c.paths.covers),
            pages_bytes: c.pages.cache_size(),
            online_bytes: c.page_cache.size(),
        })
    })
    .await
}

/// Apaga as miniaturas em cache e agenda a recriação. Progresso e HQs originais não são tocados.
#[tauri::command]
pub async fn clear_cover_cache(state: S<'_>) -> AppResult<u64> {
    changing(&state, |c| {
        let freed = dir_size(&c.paths.covers);
        if let Ok(entries) = std::fs::read_dir(&c.paths.covers) {
            for e in entries.filter_map(Result::ok) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        library::reset_all_covers(&c.db())?;
        c.importer.enqueue_covers();
        Ok(freed)
    })
    .await
}

#[tauri::command]
pub async fn clear_page_cache(state: S<'_>) -> AppResult<u64> {
    blocking(&state, |c| Ok(c.pages.clear_cache())).await
}

/// Apaga as páginas lidas online guardadas no disco. Capítulos baixados não são tocados.
#[tauri::command]
pub async fn clear_online_cache(state: S<'_>) -> AppResult<u64> {
    blocking(&state, |c| Ok(c.page_cache.clear())).await
}

/// Refaz todas as capas (útil após trocar arquivos de lugar ou atualizar o app).
#[tauri::command]
pub async fn regenerate_covers(state: S<'_>) -> AppResult<()> {
    changing(&state, |c| {
        library::reset_all_covers(&c.db())?;
        c.importer.enqueue_covers();
        Ok(())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResult {
    missing: usize,
    restored: usize,
}

#[tauri::command]
pub async fn verify_library(state: S<'_>) -> AppResult<VerifyResult> {
    blocking(&state, |c| {
        let (missing, restored) = c.verify_files()?;
        Ok(VerifyResult { missing, restored })
    })
    .await
}

// ---------------------------------------------------------------------------
// Pastas monitoradas
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn library_folders_list(state: S<'_>) -> AppResult<Vec<crate::folders::FolderView>> {
    blocking(&state, |c| c.folders.view(&c.db())).await
}

/// A pasta vem do seletor de pastas da interface (`pick_import_paths`).
#[tauri::command]
pub async fn library_folder_add(state: S<'_>, path: String) -> AppResult<Vec<crate::folders::FolderView>> {
    blocking(&state, move |c| {
        crate::folders::add(&c.db(), Path::new(&path), &c.paths.data_dir)?;
        c.folders.reload();
        c.folders.view(&c.db())
    })
    .await
}

/// Para de observar a pasta. As HQs dela continuam na biblioteca.
#[tauri::command]
pub async fn library_folder_remove(state: S<'_>, id: i64) -> AppResult<Vec<crate::folders::FolderView>> {
    blocking(&state, move |c| {
        crate::folders::remove(&c.db(), id)?;
        c.folders.reload();
        c.folders.view(&c.db())
    })
    .await
}

#[tauri::command]
pub async fn library_folder_rescan(state: S<'_>, id: i64) -> AppResult<()> {
    state.folders.rescan(id);
    Ok(())
}

// ---------------------------------------------------------------------------
// Atualizações
// ---------------------------------------------------------------------------

type Updates<'a> = State<'a, updates::Session>;

/// A cada quanto o download avisa a interface.
#[cfg(any(desktop, target_os = "android"))]
const PROGRESS_STEP: u64 = 128 * 1024;
/// Tempo para o aviso aparecer: quando o instalador abre, o aplicativo fecha na hora.
#[cfg(desktop)]
const INSTALL_NOTICE: std::time::Duration = std::time::Duration::from_millis(800);

/// A origem oficial é a que veio configurada no próprio aplicativo. O Android traz a mesma configuração do
/// desktop no seu `tauri.conf.json`, lida por este código e não pelo plugin, que lá não existe.
fn release_endpoint(app: &AppHandle) -> String {
    let updater = app.config().plugins.0.get("updater");
    updater.and_then(|u| u["endpoints"][0].as_str()).unwrap_or_default().to_string()
}

#[cfg(target_os = "android")]
fn release_pubkey(app: &AppHandle) -> String {
    let updater = app.config().plugins.0.get("updater");
    updater.and_then(|u| u["pubkey"].as_str()).unwrap_or_default().to_string()
}

async fn update_snapshot(app: &AppHandle, core: &Arc<Core>) -> AppResult<updates::Snapshot> {
    let current = app.package_info().version.clone();
    // Só o pacote MSI instala para todos os usuários e pede a confirmação do Windows.
    let needs_admin = matches!(tauri::utils::platform::bundle_type(), Some(BundleType::Msi));
    blocking(core, move |c| updates::snapshot(&c.db(), &current, needs_admin)).await
}

/// O canal da pessoa: se está no Early Access e onde fica o `latest.json` que vale para ela. Sem ele, é o endereço
/// fixo da versão oficial mais recente, que não gasta o limite da API do GitHub.
#[cfg(any(desktop, target_os = "android"))]
async fn update_channel(app: &AppHandle, core: &Arc<Core>) -> AppResult<(bool, String)> {
    let stable = release_endpoint(app);
    let early = blocking(core, |c| updates::early_access(&c.db())).await?;
    let Some(api) = updates::releases_api(&stable).filter(|_| early) else {
        return Ok((early, stable));
    };
    let found = match updates::fetch_releases(&api).await {
        Ok(raw) => updates::early_access_endpoint(&stable, &raw).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    match found {
        Ok(endpoint) => Ok((early, endpoint.unwrap_or(stable))),
        Err(e) => {
            updates::log(&core.paths.data_dir, &format!("consulta do Early Access: {e}"));
            Err(AppError::user("network", "Não foi possível falar com o GitHub. Verifique sua conexão e tente novamente."))
        }
    }
}

/// Procura a versão mais nova do canal da pessoa e descarta o que não vier das releases oficiais.
#[cfg(desktop)]
async fn find_update(app: &AppHandle, core: &Arc<Core>) -> AppResult<Option<Update>> {
    let (early, manifest) = update_channel(app, core).await?;
    let (handle, closing) = (app.clone(), core.clone());
    let manifest = manifest.parse().map_err(|e| AppError::user("internal", format!("Endereço de atualização inválido: {e}")))?;
    let builder = app
        .updater_builder()
        .timeout(updates::CHECK_TIMEOUT)
        // No Windows, o plugin abre o instalador e encerra o processo sem passar pelo `RunEvent::Exit`. Esta chamada
        // substitui a do plugin, que só faz a limpeza do Tauri.
        .on_before_exit(move || {
            crate::close_session(&closing);
            log::info!("Prancha fechado para atualizar");
            handle.cleanup_before_exit();
        })
        .version_comparator(move |current, remote| updates::is_newer(&current, &remote.version, early));
    let result = match builder.endpoints(vec![manifest]).and_then(|b| b.build()) {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    let found = match result {
        Ok(found) => found,
        // A release não tem pacote para este sistema: não há o que oferecer.
        Err(UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_)) => None,
        Err(e) => {
            updates::log(&core.paths.data_dir, &format!("consulta: {e}"));
            return Err(updates::describe(&e));
        }
    };
    let endpoint = release_endpoint(app);
    Ok(found.filter(|u| {
        let official = updates::is_official_package(&endpoint, &u.version, u.download_url.as_str());
        if !official {
            updates::log(&core.paths.data_dir, &format!("pacote fora das releases oficiais: {}", u.download_url));
        }
        official
    }))
}

/// Procura no `latest.json` do canal da pessoa o APK de uma versão mais nova, para a arquitetura deste celular.
#[cfg(target_os = "android")]
async fn find_apk(app: &AppHandle, core: &Arc<Core>) -> AppResult<Option<updates::ApkUpdate>> {
    let (early, address) = update_channel(app, core).await?;
    let manifest = updates::fetch_manifest(&address).await.map_err(|e| {
        updates::log(&core.paths.data_dir, &format!("consulta: {e}"));
        AppError::user("network", "Não foi possível falar com o GitHub. Verifique sua conexão e tente novamente.")
    })?;
    let current = app.package_info().version.clone();
    Ok(updates::apk_from_manifest(&manifest, &current, &release_endpoint(app), std::env::consts::ARCH, early))
}

#[cfg(any(desktop, target_os = "android"))]
async fn record_check(app: &AppHandle, core: &Arc<Core>, found: Option<updates::ReleaseInfo>) -> AppResult<()> {
    let current = app.package_info().version.clone();
    blocking(core, move |c| {
        let version = found.as_ref().map(|r| r.version.clone());
        updates::record_check(&c.db(), &current, found)?;
        // Só uma versão encontrada de verdade vira aviso, e cada versão uma vez.
        if let Some(version) = version {
            notifications::publish(c, &updates::update_notice(notifications::Kind::UpdateAvailable, &version));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn updates_snapshot(app: AppHandle, state: S<'_>) -> AppResult<updates::Snapshot> {
    update_snapshot(&app, &state).await
}

#[tauri::command]
pub async fn updates_check(app: AppHandle, state: S<'_>, session: Updates<'_>) -> AppResult<updates::Snapshot> {
    #[cfg(all(mobile, not(target_os = "android")))]
    let _ = session;
    #[cfg(desktop)]
    if updates::ENABLED {
        let update = find_update(&app, &state).await?;
        let found = update.as_ref().map(|u| updates::release_from_update(u, &release_endpoint(&app)));
        *session.update.lock().unwrap() = update;
        record_check(&app, &state, found).await?;
    }
    #[cfg(target_os = "android")]
    if updates::ENABLED {
        let update = find_apk(&app, &state).await?;
        let found = update.as_ref().map(|u| u.release.clone());
        *session.apk.lock().unwrap() = update;
        record_check(&app, &state, found).await?;
    }
    update_snapshot(&app, &state).await
}

#[tauri::command]
pub async fn updates_decline(state: S<'_>, version: String) -> AppResult<()> {
    blocking(&state, move |c| updates::decline(&c.db(), &version)).await
}

#[tauri::command]
pub async fn updates_notes_shown(state: S<'_>, version: String) -> AppResult<()> {
    blocking(&state, move |c| updates::notes_shown(&c.db(), &version)).await
}

/// Baixa, confere e abre o instalador. Se der certo, o instalador fecha o aplicativo e o abre de
/// novo; só a próxima execução confirma a atualização, em `updates::reconcile`.
#[cfg(desktop)]
async fn download_and_install(app: &AppHandle, core: &Arc<Core>, session: &updates::Session, on_progress: &Channel<updates::Progress>) -> AppResult<()> {
    let data_dir = core.paths.data_dir.clone();
    if core.importer.is_busy() {
        return Err(AppError::user("busy", "Aguarde a importação terminar para atualizar o Prancha."));
    }
    let known = session.update.lock().unwrap().clone();
    let mut update = match known {
        Some(update) => update,
        None => match find_update(app, core).await? {
            Some(update) => update,
            None => {
                record_check(app, core, None).await?;
                return Err(AppError::user("up_to_date", "O Prancha já está na versão mais recente."));
            }
        },
    };
    let release = updates::release_from_update(&update, &release_endpoint(app));
    let version = release.version.clone();
    blocking(core, move |c| updates::remember_release(&c.db(), &release)).await?;
    update.timeout = Some(updates::DOWNLOAD_TIMEOUT);

    // Tarefa própria para poder cancelar. O plugin confere a assinatura antes de devolver os bytes.
    let (task, chunks, finished) = (update.clone(), on_progress.clone(), on_progress.clone());
    let download = tauri::async_runtime::spawn(async move {
        let (mut downloaded, mut reported) = (0u64, 0u64);
        task.download(
            move |chunk, total| {
                downloaded += chunk as u64;
                if downloaded - reported >= PROGRESS_STEP || Some(downloaded) == total {
                    reported = downloaded;
                    let _ = chunks.send(updates::Progress::Downloading { downloaded, total });
                }
            },
            move || {
                let _ = finished.send(updates::Progress::Verifying);
            },
        )
        .await
    });
    let abort = download.inner().abort_handle();
    *session.abort_download.lock().unwrap() = Some(Box::new(move || abort.abort()));
    let outcome = download.await;
    *session.abort_download.lock().unwrap() = None;
    let bytes = match outcome {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            updates::log(&data_dir, &format!("download de {version}: {e}"));
            return Err(updates::describe(&e));
        }
        Err(_) => return Err(AppError::user("cancelled", "Download cancelado.")),
    };
    if let Some(expected) = updates::expected_sha256(&update.raw_json, update.download_url.as_str()) {
        if !updates::sha256_matches(&bytes, &expected) {
            updates::log(&data_dir, &format!("SHA-256 diferente do anunciado em {version}"));
            return Err(AppError::user("hash", "O arquivo baixado não confere com o publicado e foi descartado. Nada foi alterado."));
        }
    }

    let ready = version.clone();
    blocking(core, move |c| updates::mark_ready_to_install(&c.db(), &ready)).await?;
    let _ = on_progress.send(updates::Progress::Installing);
    let installed = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(INSTALL_NOTICE);
        update.install(bytes)
    })
    .await
    .map_err(|e| AppError::user("internal", format!("Falha interna: {e}")))?;
    if let Err(e) = installed {
        updates::log(&data_dir, &format!("instalador de {version}: {e}"));
        blocking(core, |c| {
            // O instalador não abriu e o app continua: a sessão volta a contar como aberta.
            crate::diagnostics::mark_running(&c.db())?;
            updates::install_not_started(&c.db())
        })
        .await?;
        return Err(updates::describe(&e));
    }
    Ok(())
}

/// No Android: baixa o APK para a pasta de cache do app, confere a assinatura e o SHA-256 e abre o instalador do
/// sistema, que pede a confirmação da pessoa. O Android ainda recusa um APK assinado com outra chave que não a do
/// app instalado. Como no desktop, só a próxima execução confirma a atualização.
#[cfg(target_os = "android")]
async fn download_and_install_apk(app: &AppHandle, core: &Arc<Core>, session: &updates::Session, on_progress: &Channel<updates::Progress>) -> AppResult<()> {
    let data_dir = core.paths.data_dir.clone();
    if core.importer.is_busy() {
        return Err(AppError::user("busy", "Aguarde a importação terminar para atualizar o Prancha."));
    }
    let known = session.apk.lock().unwrap().clone();
    let update = match known {
        Some(update) => update,
        None => match find_apk(app, core).await? {
            Some(update) => update,
            None => {
                record_check(app, core, None).await?;
                return Err(AppError::user("up_to_date", "O Prancha já está na versão mais recente."));
            }
        },
    };
    let version = update.release.version.clone();
    let release = update.release.clone();
    blocking(core, move |c| updates::remember_release(&c.db(), &release)).await?;
    let path = crate::android::update_file(app).map_err(|e| {
        updates::log(&data_dir, &format!("pasta da atualização: {e}"));
        AppError::user("disk", "Não foi possível preparar o espaço da atualização no celular.")
    })?;

    let (url, target, chunks) = (update.url.clone(), path.clone(), on_progress.clone());
    let download = tauri::async_runtime::spawn(async move {
        let mut reported = 0u64;
        updates::download_to(&url, &target, move |downloaded, total| {
            if downloaded - reported >= PROGRESS_STEP || Some(downloaded) == total {
                reported = downloaded;
                let _ = chunks.send(updates::Progress::Downloading { downloaded, total });
            }
        })
        .await
    });
    let abort = download.inner().abort_handle();
    *session.abort_download.lock().unwrap() = Some(Box::new(move || abort.abort()));
    let outcome = download.await;
    *session.abort_download.lock().unwrap() = None;
    let discard = |path: &Path| {
        let _ = std::fs::remove_file(path);
    };
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            updates::log(&data_dir, &format!("download de {version}: {e}"));
            discard(&path);
            return Err(AppError::user("network", "Não foi possível baixar a atualização. Verifique sua conexão e tente novamente."));
        }
        Err(_) => {
            discard(&path);
            return Err(AppError::user("cancelled", "Download cancelado."));
        }
    }

    let _ = on_progress.send(updates::Progress::Verifying);
    let (checked, pubkey) = (path.clone(), release_pubkey(app));
    let verified = tauri::async_runtime::spawn_blocking(move || updates::verify_apk(&checked, &update, &pubkey))
        .await
        .map_err(|e| AppError::user("internal", format!("Falha interna: {e}")))?;
    if let Err(rejected) = verified {
        updates::log(&data_dir, &format!("APK de {version} recusado: {rejected:?}"));
        discard(&path);
        return Err(match rejected {
            updates::ApkRejected::Signature => AppError::user("signature", "A atualização não passou na verificação de segurança e foi descartada. Nada foi alterado."),
            updates::ApkRejected::Hash => AppError::user("hash", "O arquivo baixado não confere com o publicado e foi descartado. Nada foi alterado."),
            updates::ApkRejected::Io(_) => AppError::user("disk", "Não foi possível ler a atualização baixada. Libere espaço e tente novamente."),
        });
    }

    let ready = version.clone();
    blocking(core, move |c| updates::mark_ready_to_install(&c.db(), &ready)).await?;
    let _ = on_progress.send(updates::Progress::Installing);
    let handle = app.clone();
    let opened = tauri::async_runtime::spawn_blocking(move || crate::android::install_apk(&handle))
        .await
        .map_err(|e| AppError::user("internal", format!("Falha interna: {e}")))?;
    if let Err(e) = opened {
        updates::log(&data_dir, &format!("instalador de {version}: {e}"));
        blocking(core, |c| updates::install_not_started(&c.db())).await?;
        return Err(AppError::user("install", "Não foi possível abrir o instalador do Android. A versão atual continua funcionando."));
    }
    Ok(())
}

#[tauri::command]
pub async fn updates_install(app: AppHandle, state: S<'_>, session: Updates<'_>, on_progress: Channel<updates::Progress>) -> AppResult<()> {
    if !updates::ENABLED {
        return Err(AppError::user("unavailable", "Atualizações não estão disponíveis nesta compilação."));
    }
    #[cfg(all(mobile, not(target_os = "android")))]
    {
        let _ = (app, state, session, on_progress);
        Err(AppError::user("unavailable", "Atualizações não estão disponíveis nesta compilação."))
    }
    #[cfg(target_os = "android")]
    {
        let outcome = download_and_install_apk(&app, &state, &session, &on_progress).await;
        if let Err(error) = &outcome {
            let version = session.apk.lock().unwrap().as_ref().map(|u| u.release.version.clone());
            if let Some(version) = version.filter(|_| !matches!(error.code(), "cancelled" | "up_to_date" | "busy")) {
                blocking(&state, move |c| Ok(notifications::publish(c, &updates::update_notice(notifications::Kind::UpdateFailed, &version)))).await?;
            }
        }
        outcome
    }
    #[cfg(desktop)]
    {
        let outcome = download_and_install(&app, &state, &session, &on_progress).await;
        if let Err(error) = &outcome {
            let version = session.update.lock().unwrap().as_ref().map(|u| u.version.clone());
            if let Some(version) = version.filter(|_| !matches!(error.code(), "cancelled" | "up_to_date" | "busy")) {
                blocking(&state, move |c| Ok(notifications::publish(c, &updates::update_notice(notifications::Kind::UpdateFailed, &version)))).await?;
            }
        }
        outcome
    }
}

#[tauri::command]
pub fn updates_cancel(session: Updates<'_>) {
    if let Some(abort) = session.abort_download.lock().unwrap().take() {
        abort();
    }
}

/// As notas vêm das releases do GitHub e ficam guardadas: uma consulta por hora, ou quando a pessoa pedir.
#[tauri::command]
pub async fn updates_history(app: AppHandle, state: S<'_>, force: bool) -> AppResult<updates::History> {
    let fresh = blocking(&state, |c| updates::history_is_fresh(&c.db())).await?;
    let url = updates::releases_api(&release_endpoint(&app));
    let current = app.package_info().version.clone();
    let early = blocking(&state, |c| updates::early_access(&c.db())).await?;
    let stale = match url.filter(|_| updates::ENABLED && (force || !fresh)) {
        None => false,
        Some(url) => match updates::fetch_releases(&url).await.and_then(|raw| updates::parse_releases(&raw, &current, early).map_err(|e| e.to_string())) {
            Ok(releases) => {
                let saved = releases.clone();
                blocking(&state, move |c| updates::store_history(&c.db(), &saved)).await?;
                return Ok(updates::History { releases, stale: false });
            }
            Err(e) => {
                updates::log(&state.paths.data_dir, &format!("histórico: {e}"));
                true
            }
        },
    };
    let releases = blocking(&state, |c| updates::load_releases(&c.db())).await?;
    Ok(updates::History { releases, stale })
}

#[tauri::command]
pub async fn updates_open_release(app: AppHandle, version: String) -> AppResult<()> {
    let invalid = || AppError::user("not_found", "Versão desconhecida.");
    semver::Version::parse(&version).map_err(|_| invalid())?;
    let url = updates::release_page(&release_endpoint(&app), &version).ok_or_else(invalid)?;
    open_in_browser(&app, &url)
}

/// Endereço fixo: a tela só manda o texto. O formulário é `.github/ISSUE_TEMPLATE/melhoria.yml`.
const IMPROVEMENT_FORM: &str = "https://github.com/CAKeysama/prancha/issues/new";
const IMPROVEMENT_TEMPLATE: &str = "melhoria.yml";
/// O campo `id: ideia` do formulário; o GitHub preenche campos pelo `id` na consulta do endereço.
const IMPROVEMENT_FIELD: &str = "ideia";
const IMPROVEMENT_TITLE_MAX: usize = 100;
const IMPROVEMENT_TEXT_MAX: usize = 1500;
/// Se a pessoa não estiver conectada, o GitHub repete o endereço inteiro no login; 4000 deixa folga para isso.
const IMPROVEMENT_URL_MAX: usize = 4000;

/// O texto vai codificado na consulta: `&` ou `#` digitados não viram outros parâmetros.
fn improvement_url(title: &str, text: &str) -> AppResult<String> {
    let (title, text) = (title.trim(), text.trim());
    let invalid = |message: &str| Err(AppError::user("invalid", message));
    if title.is_empty() || text.is_empty() {
        return invalid("Preencha o título e a descrição.");
    }
    if title.chars().count() > IMPROVEMENT_TITLE_MAX || text.chars().count() > IMPROVEMENT_TEXT_MAX {
        return invalid("O título ou a descrição passou do tamanho máximo.");
    }
    let url = url::Url::parse_with_params(IMPROVEMENT_FORM, [("template", IMPROVEMENT_TEMPLATE), ("title", &format!("Melhoria: {title}")), (IMPROVEMENT_FIELD, text)])
        .map_err(|e| AppError::user("internal", format!("Falha interna: {e}")))?;
    if url.as_str().len() > IMPROVEMENT_URL_MAX {
        return invalid("A sugestão ficou longa demais para enviar pelo navegador. Encurte a descrição e tente de novo.");
    }
    Ok(url.into())
}

/// Só abre o formulário já preenchido: quem envia é a pessoa, no GitHub.
#[tauri::command]
pub async fn open_improvement_form(app: AppHandle, title: String, text: String) -> AppResult<()> {
    open_in_browser(&app, &improvement_url(&title, &text)?)
}

/// Página pública com as métricas do projeto (releases, downloads e CI). Endereço fixo: o app não consulta o GitHub para isso.
const PROJECT_OVERVIEW: &str = "https://prancha-beta.vercel.app/visao-geral";

#[tauri::command]
pub async fn open_project_overview(app: AppHandle) -> AppResult<()> {
    open_in_browser(&app, PROJECT_OVERVIEW)
}

fn open_in_browser(app: &AppHandle, url: &str) -> AppResult<()> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::user("opener", format!("Não foi possível abrir o navegador ({e}).")))
}

// ---------------------------------------------------------------------------
// Repositórios de extensões
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn repositories_list(state: S<'_>) -> AppResult<Vec<RepositoryInfo>> {
    blocking(&state, |c| repository::list(&c.db())).await
}

/// Lista curta mantida pelo projeto. Só descreve: adicionar continua pela revisão da chave.
#[tauri::command]
pub async fn repositories_recommended(state: S<'_>, refresh: bool) -> AppResult<RecommendedList> {
    blocking(&state, move |c| recommended::load(c, refresh)).await
}

#[tauri::command]
pub async fn repository_preview(state: S<'_>, address: String) -> AppResult<RepositoryPreview> {
    blocking(&state, move |c| repository::preview(c, &address)).await
}

#[tauri::command]
pub async fn repository_add(state: S<'_>, address: String, fingerprint: String) -> AppResult<RepositoryInfo> {
    blocking(&state, move |c| repository::add(c, &address, &fingerprint)).await
}

#[tauri::command]
pub async fn repository_accept_key(state: S<'_>, id: String, fingerprint: String) -> AppResult<RepositoryInfo> {
    blocking(&state, move |c| repository::accept_key(c, &id, &fingerprint)).await
}

#[tauri::command]
pub async fn repository_remove(state: S<'_>, id: String) -> AppResult<()> {
    blocking(&state, move |c| {
        repository::remove(&c.db(), &id)?;
        extension_updates::announce(c);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn repository_set_enabled(state: S<'_>, id: String, enabled: bool) -> AppResult<RepositoryInfo> {
    blocking(&state, move |c| {
        let info = repository::set_enabled(&c.db(), &id, enabled)?;
        extension_updates::announce(c);
        Ok(info)
    })
    .await
}

#[tauri::command]
pub async fn repository_sync(state: S<'_>, id: String) -> AppResult<RepositoryInfo> {
    blocking(&state, move |c| {
        let outcome = repository::sync(c, &id);
        extension_updates::notify(c);
        outcome
    })
    .await
}

#[tauri::command]
pub async fn repositories_sync_all(state: S<'_>) -> AppResult<Vec<RepositoryInfo>> {
    blocking(&state, |c| {
        let outcome = repository::sync_all(c);
        extension_updates::notify(c);
        outcome
    })
    .await
}

// ---------------------------------------------------------------------------
// Extensões
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn extension_catalog(state: S<'_>, query: CatalogQuery) -> AppResult<Vec<CatalogItem>> {
    blocking(&state, move |c| repository::catalog(&c.db(), &query, env!("CARGO_PKG_VERSION"))).await
}

#[tauri::command]
pub async fn extension_catalog_languages(state: S<'_>) -> AppResult<Vec<String>> {
    blocking(&state, |c| repository::catalog_languages(&c.db())).await
}

#[tauri::command]
pub async fn extensions_list(state: S<'_>) -> AppResult<Vec<InstalledExtension>> {
    blocking(&state, |c| install::list(&c.db())).await
}

#[tauri::command]
pub async fn extension_install(state: S<'_>, repository_id: String, extension_id: String) -> AppResult<InstalledExtension> {
    blocking(&state, move |c| {
        let installed = install::install(c, &repository_id, &extension_id)?;
        extension_updates::announce(c);
        Ok(installed)
    })
    .await
}

#[tauri::command]
pub async fn extension_update(state: S<'_>, id: String) -> AppResult<InstalledExtension> {
    blocking(&state, move |c| {
        let updated = install::update(c, &id)?;
        extension_updates::announce(c);
        Ok(updated)
    })
    .await
}

#[tauri::command]
pub async fn extension_updates(state: S<'_>) -> AppResult<Vec<PendingUpdate>> {
    blocking(&state, |c| extension_updates::pending(&c.db(), env!("CARGO_PKG_VERSION"))).await
}

#[tauri::command]
pub async fn extensions_update_all(state: S<'_>) -> AppResult<UpdateAllReport> {
    blocking(&state, extension_updates::update_all).await
}

#[tauri::command]
pub async fn extension_remove(state: S<'_>, id: String) -> AppResult<()> {
    blocking(&state, move |c| {
        install::remove(c, &id)?;
        extension_updates::announce(c);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn extension_set_enabled(state: S<'_>, id: String, enabled: bool) -> AppResult<InstalledExtension> {
    blocking(&state, move |c| install::set_enabled(&c.db(), &id, enabled)).await
}

// ---------------------------------------------------------------------------
// Fontes e obras
// ---------------------------------------------------------------------------

/// Roda uma consulta que a interface pode abandonar com `source_cancel`.
async fn cancellable<T: Send + 'static>(state: &Arc<Core>, request_id: String, f: impl FnOnce(&Core, &Cancel) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    blocking(state, move |c| {
        let cancel = c.requests.begin(&request_id);
        let out = f(c, &cancel);
        c.requests.end(&request_id);
        out
    })
    .await
}

#[tauri::command]
pub async fn sources_list(state: S<'_>) -> AppResult<Vec<SourceSummary>> {
    blocking(&state, |c| sources::available_sources(&c.db())).await
}

/// O que da página já pode aparecer. O resto a tela confere obra por obra (`series_check`), e mostra conforme chega.
fn browse(c: &Core, extension_id: &str, source_id: &str, listing: Listing, page: u32, kind: Option<&str>, cancel: &Cancel) -> AppResult<BrowsePage> {
    let out = sources::browse(c, extension_id, source_id, listing, page, kind, Some(cancel));
    c.telemetry.source_query(extension_id, source_id, out.as_ref().err());
    out
}

#[tauri::command]
pub async fn source_popular(state: S<'_>, request_id: String, extension_id: String, source_id: String, page: u32, kind: Option<String>) -> AppResult<BrowsePage> {
    cancellable(&state, request_id, move |c, cancel| browse(c, &extension_id, &source_id, Listing::Popular, page, kind.as_deref(), cancel)).await
}

#[tauri::command]
pub async fn source_latest(state: S<'_>, request_id: String, extension_id: String, source_id: String, page: u32, kind: Option<String>) -> AppResult<BrowsePage> {
    cancellable(&state, request_id, move |c, cancel| browse(c, &extension_id, &source_id, Listing::Latest, page, kind.as_deref(), cancel)).await
}

#[tauri::command]
pub async fn source_search(state: S<'_>, request_id: String, extension_id: String, source_id: String, query: String, page: u32, kind: Option<String>) -> AppResult<BrowsePage> {
    cancellable(&state, request_id, move |c, cancel| browse(c, &extension_id, &source_id, Listing::Search(&query), page, kind.as_deref(), cancel)).await
}

/// Confere uma obra da lista. `null`: ela não pode aparecer.
#[tauri::command]
pub async fn series_check(state: S<'_>, request_id: String, id: i64) -> AppResult<Option<SeriesCard>> {
    cancellable(&state, request_id, move |c, cancel| sources::check_one(c, id, Some(cancel))).await
}

/// As obras de uma lista que a tela guardou, para ela aparecer antes de a fonte responder.
#[tauri::command]
pub async fn series_cards(state: S<'_>, ids: Vec<i64>) -> AppResult<Vec<SeriesCard>> {
    blocking(&state, move |c| sources::known_cards(&c.db(), &ids)).await
}

#[tauri::command]
pub async fn source_cancel(state: S<'_>, request_id: String) -> AppResult<()> {
    state.requests.cancel(&request_id);
    Ok(())
}

#[tauri::command]
pub async fn series_stored(state: S<'_>, id: i64) -> AppResult<SeriesView> {
    blocking(&state, move |c| sources::stored_series(&c.db(), id)).await
}

#[tauri::command]
pub async fn series_open(state: S<'_>, request_id: String, id: i64) -> AppResult<SeriesView> {
    cancellable(&state, request_id, move |c, cancel| {
        let started = std::time::Instant::now();
        let out = sources::open_series_now(c, id, Some(cancel));
        if let Ok(view) = &out {
            c.telemetry.source_open(&view.series.extension_id, &view.series.source_id, view.failure);
            c.telemetry.timing("series_open", started.elapsed().as_millis() as u64);
        } else if let Err(e) = &out {
            if !crate::telemetry::is_cancel(e) {
                c.telemetry.error("source", "series_open", e.code(), e.http_status());
            }
        }
        out
    })
    .await
}

#[tauri::command]
pub async fn series_set_following(state: S<'_>, id: i64, following: bool) -> AppResult<SeriesCard> {
    changing(&state, move |c| sources::set_following(&c.db(), id, following)).await
}

/// Com o DNS sobre HTTPS ligado, a janela de verificação também passa pelo túnel (dns_proxy.rs): um site que o DNS
/// da operadora bloqueia não abriria nela, e a liberação nunca chegaria. O navegador do sistema só aceita outro proxy
/// num perfil próprio, então essas janelas usam uma pasta de dados separada da janela principal.
#[cfg(not(target_os = "android"))]
fn through_dns_tunnel<'a>(app: &AppHandle, core: &Core, builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let Some(port) = suwayomi::dns_tunnel_port(core) else { return builder };
    let Ok(dir) = app.path().app_local_data_dir() else { return builder };
    let Ok(proxy) = format!("http://127.0.0.1:{port}").parse::<tauri::Url>() else { return builder };
    builder.proxy_url(proxy).data_directory(dir.join("verificacao-dns"))
}

const VERIFICATION_WINDOW: &str = "verificacao";
const MAIN_WINDOW: &str = "main";

/// Abre o site numa janela, e quem passa pela verificação é a pessoa, à mão. O Prancha não responde
/// por ninguém: só leva ao servidor das fontes o que o site entregou depois. A janela não tem acesso
/// a nada do app (as permissões valem só para `main`, e o protocolo recusa as outras), e é anônima
/// para cada verificação começar do zero.
#[cfg(not(target_os = "android"))]
fn verify_site(app: &AppHandle, core: &Core, address: &str) -> AppResult<bool> {
    let refused = |message: String| AppError::user("verification_failed", message);
    let url: tauri::Url = address.parse().map_err(|_| refused("O endereço deste site não é válido.".into()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(refused("O endereço deste site não é válido.".into()));
    }
    let window = through_dns_tunnel(app, core, WebviewWindowBuilder::new(app, VERIFICATION_WINDOW, WebviewUrl::External(url.clone())))
        .title("Confirme no site e feche esta janela")
        .inner_size(560.0, 760.0)
        .user_agent(suwayomi::USER_AGENT)
        .incognito(true)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()
        .map_err(|e| refused(format!("Não foi possível abrir a janela: {e}")))?;

    let mut cookies = Vec::new();
    let mut cleared = false;
    while app.get_webview_window(VERIFICATION_WINDOW).is_some() {
        if app.get_webview_window(MAIN_WINDOW).is_none() {
            let _ = window.destroy();
            return Ok(false);
        }
        // A cada volta, porque depois de fechada a janela não responde mais.
        let found = cookies_of(&window, &url);
        if !found.is_empty() {
            cookies = found;
        }
        // A marca de que o site liberou. Sem ela, a janela fica até a pessoa fechar.
        cleared = has_clearance(&cookies);
        if cleared {
            let _ = window.destroy();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }

    let mut seen = std::collections::HashSet::new();
    let site: Vec<suwayomi::SiteCookie> = cookies
        .iter()
        .flat_map(|(host, list)| list.iter().map(move |cookie| (host, cookie)))
        .filter(|(host, cookie)| seen.insert((cookie.domain().unwrap_or(host.as_str()).to_string(), cookie.name().to_string())))
        .map(|(host, cookie)| suwayomi::SiteCookie { domain: cookie.domain().unwrap_or(host).trim_start_matches('.').to_string(), text: cookie.to_string() })
        .collect();
    if !site.is_empty() {
        suwayomi::hand_over_cookies(core, &site)?;
    }
    Ok(cleared)
}

/// No Android, o site abre numa tela do app (`VerifyActivity`), com o navegador do sistema que as extensões do Mihon
/// usam: a liberação fica nos cookies dele, e não há o que entregar depois.
#[cfg(target_os = "android")]
fn verify_site(_app: &AppHandle, _core: &Core, address: &str) -> AppResult<bool> {
    let url: tauri::Url = address.parse().map_err(|_| AppError::user("verification_failed", "O endereço deste site não é válido."))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::user("verification_failed", "O endereço deste site não é válido."));
    }
    crate::extensions::mihon::verify(url.as_str())
}

#[cfg(not(target_os = "android"))]
type SiteCookies = Vec<(String, Vec<tauri::webview::Cookie<'static>>)>;

/// Os cookies do endereço pedido e da página em que a janela está agora, por host.
#[cfg(not(target_os = "android"))]
fn cookies_of(window: &tauri::WebviewWindow, url: &tauri::Url) -> SiteCookies {
    let pages = [Some(url.clone()), window.url().ok()];
    pages.into_iter().flatten().filter_map(|page| Some((page.host_str()?.to_string(), window.cookies_for_url(page).ok()?))).collect()
}

#[cfg(not(target_os = "android"))]
fn has_clearance(cookies: &SiteCookies) -> bool {
    cookies.iter().any(|(_, list)| list.iter().any(|cookie| crate::extensions::solver::is_clearance(cookie.name())))
}

#[cfg(not(target_os = "android"))]
const AUTO_VERIFICATION_WINDOW: &str = "verificacao-automatica";
#[cfg(not(target_os = "android"))]
const AUTO_VERIFICATION_STEP: std::time::Duration = std::time::Duration::from_millis(300);

/// Passagem automática da verificação (solver.rs): o site abre no navegador do sistema, numa janela fora da tela,
/// sem foco e fora da barra de tarefas, que fecha assim que o site libera. Quem resolve o desafio é o navegador;
/// se o site pedir um clique, o tempo esgota e a tela oferece "Verificar no site". A janela, como a manual, é
/// anônima e não alcança nada do app.
#[cfg(not(target_os = "android"))]
pub fn solve_automatically(app: &AppHandle, core: &Core, url: &tauri::Url, timeout: std::time::Duration) -> Result<crate::extensions::solver::Solved, String> {
    use crate::extensions::solver::{Solved, SolvedCookie};
    let enabled = library::get_setting(&core.db(), "sources.autoVerify").ok().flatten().and_then(|v| v.as_bool()).unwrap_or(true);
    if !enabled {
        return Err("a passagem automática está desligada nas configurações".into());
    }
    // No Wayland, quem escolhe o lugar da janela é o sistema: ela apareceria no meio da tela, sem a pessoa pedir nada.
    if cfg!(target_os = "linux") {
        return Err("no Linux a verificação é feita pela pessoa, em \"Verificar no site\"".into());
    }
    if app.get_webview_window(MAIN_WINDOW).is_none() {
        return Err("o Prancha está fechando".into());
    }
    if app.get_webview_window(VERIFICATION_WINDOW).is_some() || app.get_webview_window(AUTO_VERIFICATION_WINDOW).is_some() {
        return Err("outra verificação está aberta".into());
    }
    let window = through_dns_tunnel(app, core, WebviewWindowBuilder::new(app, AUTO_VERIFICATION_WINDOW, WebviewUrl::External(url.clone())))
        .title("Prancha: verificação do site")
        .inner_size(480.0, 640.0)
        .position(-32000.0, -32000.0)
        .focused(false)
        .skip_taskbar(true)
        .user_agent(suwayomi::USER_AGENT)
        .incognito(true)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()
        .map_err(|e| format!("a janela não abriu: {e}"))?;
    let deadline = std::time::Instant::now() + timeout;
    let outcome = loop {
        if app.get_webview_window(MAIN_WINDOW).is_none() {
            break Err("o Prancha está fechando".to_string());
        }
        let cookies = cookies_of(&window, url);
        if has_clearance(&cookies) {
            break Ok(cookies);
        }
        if std::time::Instant::now() >= deadline {
            break Err("o site não liberou sozinho; ele pode pedir um clique".to_string());
        }
        std::thread::sleep(AUTO_VERIFICATION_STEP);
    };
    let _ = window.destroy();
    let cookies = outcome?;
    let mut seen = std::collections::HashSet::new();
    let cookies = cookies
        .iter()
        .flat_map(|(host, list)| list.iter().map(move |cookie| (host, cookie)))
        .filter(|(host, cookie)| seen.insert((cookie.domain().unwrap_or(host.as_str()).to_string(), cookie.name().to_string())))
        .map(|(host, cookie)| SolvedCookie {
            name: cookie.name().to_string(),
            value: cookie.value().to_string(),
            domain: cookie.domain().map_or_else(|| host.clone(), str::to_string),
            path: cookie.path().unwrap_or("/").to_string(),
            expires: cookie.expires_datetime().map_or(-1, |at| at.unix_timestamp()),
            http_only: cookie.http_only().unwrap_or(false),
            secure: cookie.secure().unwrap_or(false),
            same_site: cookie.same_site().map(|s| s.to_string()),
        })
        .collect();
    log::info!("verificação anti-robô passou sozinha em {}", url.host_str().unwrap_or_default());
    Ok(Solved { url: url.to_string(), user_agent: suwayomi::USER_AGENT.to_string(), cookies })
}

/// Termina quando a janela do site fecha, para a tela que pediu tentar de novo, e diz se o site liberou.
#[tauri::command]
pub async fn source_verify(app: AppHandle, state: S<'_>, chapter_id: Option<i64>, series_id: Option<i64>, source_id: Option<String>) -> AppResult<bool> {
    if let Some(open) = app.get_webview_window(VERIFICATION_WINDOW) {
        let _ = open.set_focus();
        return Ok(false);
    }
    blocking(&state, move |core| {
        // Em builds de depuração, um site local faz o papel do site da fonte nos testes.
        let local = std::env::var("PRANCHA_E2E_VERIFY_URL").ok().filter(|_| cfg!(debug_assertions));
        let address = match local {
            Some(address) => address,
            None => sources::site_to_verify(core, chapter_id, series_id, source_id)?,
        };
        verify_site(&app, core, &address)
    })
    .await
}

/// Apaga os cookies dos sites das fontes ("Limpar cookies" do Mihon), no Android. No Windows não há o que apagar: cada
/// janela de verificação é anônima e o servidor das fontes recebe só a liberação de cada vez.
#[tauri::command]
pub async fn sources_clear_cookies(state: S<'_>) -> AppResult<()> {
    blocking(&state, |_core| {
        #[cfg(target_os = "android")]
        crate::extensions::mihon::clear_cookies()?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn series_library(state: S<'_>) -> AppResult<Vec<sources::LibrarySeries>> {
    blocking(&state, |c| sources::library_series(&c.db())).await
}

#[tauri::command]
pub async fn series_set_favorite(state: S<'_>, id: i64, favorite: bool) -> AppResult<()> {
    changing(&state, move |c| sources::set_favorite(&c.db(), id, favorite)).await
}

#[tauri::command]
pub async fn series_set_collections(state: S<'_>, id: i64, collection_ids: Vec<i64>) -> AppResult<()> {
    changing(&state, move |c| sources::set_series_collections(&mut c.db(), id, &collection_ids)).await
}

#[tauri::command]
pub async fn series_add_to_collection(state: S<'_>, collection_id: i64, ids: Vec<i64>) -> AppResult<()> {
    changing(&state, move |c| sources::add_series_to_collection(&mut c.db(), collection_id, &ids)).await
}

#[tauri::command]
pub async fn series_remove_from_collection(state: S<'_>, collection_id: i64, id: i64) -> AppResult<()> {
    changing(&state, move |c| sources::remove_series_from_collection(&c.db(), collection_id, id)).await
}

#[tauri::command]
pub async fn series_set_read(state: S<'_>, id: i64, read: bool) -> AppResult<()> {
    changing(&state, move |c| sources::set_series_read(&mut c.db(), id, read)).await
}

#[tauri::command]
pub async fn series_forget(state: S<'_>, id: i64) -> AppResult<()> {
    changing(&state, move |c| sources::forget_series(c, id)).await
}

#[tauri::command]
pub async fn series_set_chapter_sort(state: S<'_>, id: i64, sort: String) -> AppResult<SeriesCard> {
    blocking(&state, move |c| sources::set_chapter_sort(&c.db(), id, &sort)).await
}

/// Novidades (M21): capítulos que chegaram nas obras da biblioteca, do mais recente ao mais antigo.
#[tauri::command]
pub async fn chapter_feed(state: S<'_>, query: crate::extensions::chapter_feed::FeedQuery) -> AppResult<crate::extensions::chapter_feed::FeedPage> {
    blocking(&state, move |c| crate::extensions::chapter_feed::feed(&c.db(), &query)).await
}

/// Obras parecidas já guardadas (M24): outra fonte ou HQs locais da mesma série. Só informa.
#[tauri::command]
pub async fn series_similar(state: S<'_>, id: i64) -> AppResult<crate::extensions::similar::SimilarReport> {
    blocking(&state, move |c| crate::extensions::similar::similar_in_library(&c.db(), id)).await
}

/// Recomendados do Início: a prateleira do dia, calculada no aparelho e sem consultar as fontes.
#[tauri::command]
pub async fn series_suggestions(state: S<'_>) -> AppResult<Vec<crate::extensions::suggestions::Suggestion>> {
    blocking(&state, crate::extensions::suggestions::shelf).await
}

/// "Não me interessa" numa recomendação, ou desfazer.
#[tauri::command]
pub async fn series_suggestion_dismiss(state: S<'_>, id: i64, dismissed: bool) -> AppResult<()> {
    changing(&state, move |c| crate::extensions::suggestions::set_dismissed(&c.db(), id, dismissed)).await
}

/// Trocar a fonte da obra (M16): as obras parecidas que uma fonte tem.
#[tauri::command]
pub async fn series_migration_candidates(state: S<'_>, request_id: String, id: i64, extension_id: String, source_id: String) -> AppResult<Vec<crate::extensions::migrate::Candidate>> {
    cancellable(&state, request_id, move |c, cancel| crate::extensions::migrate::candidates(c, id, &extension_id, &source_id, Some(cancel))).await
}

/// O que a troca de fonte faria, depois de abrir a obra nova na fonte.
#[tauri::command]
pub async fn series_migration_preview(state: S<'_>, request_id: String, from: i64, to: i64) -> AppResult<crate::extensions::migrate::Plan> {
    cancellable(&state, request_id, move |c, cancel| crate::extensions::migrate::preview(c, from, to, Some(cancel))).await
}

/// Troca a fonte da obra: leitura, downloads, coleções e vínculo com o MyAnimeList passam para a nova.
#[tauri::command]
pub async fn series_migrate(state: S<'_>, request_id: String, from: i64, to: i64) -> AppResult<crate::extensions::migrate::Plan> {
    let out = cancellable(&state, request_id, move |c, cancel| crate::extensions::migrate::migrate(c, from, to, Some(cancel))).await?;
    library_changed(&state);
    Ok(out)
}

/// Marcadores de uma HQ ou de um capítulo (M15), em ordem de página.
#[tauri::command]
pub async fn bookmarks_list(state: S<'_>, target: crate::bookmarks::Target) -> AppResult<Vec<crate::bookmarks::Bookmark>> {
    blocking(&state, move |c| crate::bookmarks::list(&c.db(), target)).await
}

/// Marca ou desmarca uma página (M15). Devolve se a página ficou marcada.
#[tauri::command]
pub async fn bookmark_toggle(state: S<'_>, target: crate::bookmarks::Target, page_index: i64) -> AppResult<bool> {
    blocking(&state, move |c| crate::bookmarks::toggle(&c.db(), target, page_index)).await
}

/// O que o leitor mediu da leitura de agora, para o Recap. Não muda o que as telas mostram.
#[tauri::command]
pub async fn reading_log_record(state: S<'_>, entry: crate::reading_log::Entry) -> AppResult<()> {
    blocking(&state, move |c| crate::reading_log::record(&mut c.db(), &entry)).await
}

/// Apaga o histórico de leitura guardado para o Recap.
#[tauri::command]
pub async fn reading_log_clear(state: S<'_>) -> AppResult<()> {
    changing(&state, move |c| crate::reading_log::clear(&mut c.db())).await
}

/// O histórico todo, para o Recap do ano. `refresh`: antes, traz o dos outros aparelhos da conta. As contas são da interface.
#[tauri::command]
pub async fn recap_history(state: S<'_>, refresh: bool) -> AppResult<crate::recap::History> {
    let core = state.inner().clone();
    blocking(&state, move |c| {
        if refresh {
            crate::sync::refresh_history(&core, std::time::Duration::from_secs(6));
        }
        crate::recap::history(&c.db())
    })
    .await
}

/// A imagem do Recap (PNG em base64) num arquivo só dela, com o nome que a pessoa vai ver.
fn recap_image(data_dir: &Path, year: i32, png: &str) -> AppResult<PathBuf> {
    use base64::Engine;
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    let bytes = base64::engine::general_purpose::STANDARD.decode(png).ok().filter(|bytes| bytes.starts_with(SIGNATURE));
    let bytes = bytes.ok_or_else(|| AppError::user("invalid", "A imagem do Recap não pôde ser gerada."))?;
    let folder = data_dir.join("recap");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("Prancha Recap {year}.png"));
    std::fs::write(&file, bytes)?;
    Ok(file)
}

fn recap_image_failed(action: &str, error: impl std::fmt::Display) -> AppError {
    AppError::user("recap_image", format!("Não foi possível {action} a imagem: {error}"))
}

/// Salva a imagem do Recap: no computador a pessoa escolhe onde, no Android ela vai para a galeria. Devolve se salvou
/// (`false` quando a pessoa cancela).
#[tauri::command]
pub async fn recap_image_save(app: AppHandle, state: S<'_>, year: i32, png: String) -> AppResult<bool> {
    let staged = blocking(&state, move |c| recap_image(&c.paths.data_dir, year, &png)).await?;
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let saved = save_recap_image(&app, &staged);
        let _ = std::fs::remove_file(&staged);
        saved
    });
    saved.await.map_err(|e| AppError::user("internal", e.to_string()))?
}

#[cfg(not(target_os = "android"))]
fn save_recap_image(app: &AppHandle, staged: &Path) -> AppResult<bool> {
    let name = location::file_name(staged).unwrap_or_default();
    let dest = match e2e_pick() {
        Some(picked) => picked.and_then(|paths| paths.into_iter().next()),
        None => app.dialog().file().set_title("Salvar a imagem do Recap").set_file_name(name).add_filter("Imagem PNG", &["png"]).blocking_save_file().and_then(|f| f.into_path().ok()),
    };
    let Some(mut dest) = dest else { return Ok(false) };
    if dest.extension().is_none() {
        dest.set_extension("png");
    }
    std::fs::copy(staged, &dest).map_err(|e| recap_image_failed("salvar", e))?;
    Ok(true)
}

#[cfg(target_os = "android")]
fn save_recap_image(app: &AppHandle, staged: &Path) -> AppResult<bool> {
    crate::android::save_image(app, staged).map_err(|e| recap_image_failed("salvar", e))
}

/// Abre o compartilhar do Android com a imagem do Recap. No computador a interface copia a imagem.
#[tauri::command]
pub async fn recap_image_share(app: AppHandle, state: S<'_>, year: i32, png: String) -> AppResult<()> {
    let staged = blocking(&state, move |c| recap_image(&c.paths.data_dir, year, &png)).await?;
    let shared = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "android")]
        let shared = crate::android::share_image(&app, &staged).map_err(|e| recap_image_failed("compartilhar", e));
        #[cfg(not(target_os = "android"))]
        let shared = {
            let _ = &app;
            Err(recap_image_failed("compartilhar", "isso só existe no Android"))
        };
        let _ = std::fs::remove_file(&staged);
        shared
    });
    shared.await.map_err(|e| AppError::user("internal", e.to_string()))?
}

/// Apaga um marcador (M15).
#[tauri::command]
pub async fn bookmark_remove(state: S<'_>, id: i64) -> AppResult<()> {
    blocking(&state, move |c| crate::bookmarks::remove(&c.db(), id)).await
}

/// Marcadores de todos os capítulos de uma obra (M15).
#[tauri::command]
pub async fn series_bookmarks(state: S<'_>, id: i64) -> AppResult<Vec<crate::bookmarks::SeriesBookmark>> {
    blocking(&state, move |c| crate::bookmarks::of_series(&c.db(), id)).await
}

/// Esconde grupos de tradução na obra (M13). Devolve a obra como ficou, sem consultar a fonte.
#[tauri::command]
pub async fn series_set_hidden_groups(state: S<'_>, id: i64, hidden: Vec<String>) -> AppResult<sources::SeriesView> {
    blocking(&state, move |c| {
        let mut conn = c.db();
        sources::set_hidden_groups(&mut conn, id, &hidden)?;
        sources::stored_series(&conn, id)
    })
    .await
}

#[tauri::command]
pub async fn comic_set_reader_mode(state: S<'_>, id: i64, mode: Option<String>) -> AppResult<()> {
    blocking(&state, move |c| library::set_reader_mode(&c.db(), id, mode.as_deref())).await
}

#[tauri::command]
pub async fn comic_set_reader_direction(state: S<'_>, id: i64, direction: Option<String>) -> AppResult<()> {
    blocking(&state, move |c| library::set_reader_direction(&c.db(), id, direction.as_deref())).await
}

#[tauri::command]
pub async fn series_set_reader_direction(state: S<'_>, id: i64, direction: String) -> AppResult<()> {
    blocking(&state, move |c| sources::set_reader_direction(&c.db(), id, &direction)).await
}

#[tauri::command]
pub async fn series_set_reader_mode(state: S<'_>, id: i64, mode: String) -> AppResult<()> {
    blocking(&state, move |c| sources::set_reader_mode(&c.db(), id, &mode)).await
}

#[tauri::command]
pub async fn chapter_open(state: S<'_>, request_id: String, id: i64) -> AppResult<ChapterSession> {
    cancellable(&state, request_id, move |c, cancel| {
        let started = std::time::Instant::now();
        let out = sources::open_chapter(c, id, Some(cancel));
        if c.telemetry.enabled() {
            if out.is_ok() {
                c.telemetry.timing("chapter_open", started.elapsed().as_millis() as u64);
            }
            let origin: Option<(String, String)> = c
                .db()
                .query_row(
                    "SELECT s.extension_id, s.source_id FROM online_chapters ch JOIN online_series s ON s.id = ch.series_id WHERE ch.id = ?",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            if let Some((extension_id, source_id)) = origin {
                c.telemetry.source_chapter(&extension_id, &source_id, out.as_ref().err());
            }
        }
        out
    })
    .await
}

#[tauri::command]
pub async fn chapter_save_progress(state: S<'_>, id: i64, page_index: i64, page_count: i64, scroll_ratio: f64) -> AppResult<()> {
    changing(&state, move |c| sources::save_chapter_progress(&c.db(), id, page_index, page_count, scroll_ratio)).await
}

/// A página na tela de um capítulo online: ela passa na frente na fila da fonte. Não grava nada.
#[tauri::command]
pub fn chapter_focus(state: S<'_>, id: i64, index: usize) {
    sources::focus_page(&state, id, index);
}

#[tauri::command]
pub async fn chapter_reset_progress(state: S<'_>, id: i64) -> AppResult<()> {
    changing(&state, move |c| sources::reset_chapter_progress(&c.db(), id)).await
}

// Estado de leitura de cada capítulo. Ver extensions/reading.rs.

#[tauri::command]
pub async fn chapter_acknowledge(state: S<'_>, id: i64) -> AppResult<ChapterReadInfo> {
    changing(&state, move |c| reading::acknowledge(&c.db(), id)).await
}

#[tauri::command]
pub async fn chapter_reading_start(state: S<'_>, id: i64) -> AppResult<ChapterReadInfo> {
    changing(&state, move |c| reading::start(&mut c.db(), id)).await
}

/// Só mantém a sessão viva: não muda o que as telas mostram, e por isso não avisa a biblioteca.
#[tauri::command]
pub async fn chapter_reading_touch(state: S<'_>, id: i64) -> AppResult<bool> {
    blocking(&state, move |c| reading::touch(&c.db(), id)).await
}

#[tauri::command]
pub async fn chapter_reading_end(state: S<'_>, id: i64) -> AppResult<ChapterReadInfo> {
    changing(&state, move |c| reading::end(&c.db(), id)).await
}

/// Chegar ao fim do capítulo é o único momento em que o progresso vai para o MyAnimeList. A fila só é gravada aqui;
/// a rede fica com a thread do MAL, e uma falha dela nunca impede a leitura de ser registrada.
#[tauri::command]
pub async fn chapter_reading_complete(state: S<'_>, id: i64) -> AppResult<ChapterReadInfo> {
    changing(&state, move |c| {
        let info = reading::complete(&mut c.db(), id)?;
        match crate::mal::enqueue_completion(&c.db(), id) {
            Ok(true) => {
                (c.emit)(crate::mal::EVENT_CHANGED, json!({}));
                c.mal.notify();
            }
            Ok(false) => {}
            Err(e) => log::warn!("myanimelist: capítulo não enfileirado: {}", e.code()),
        }
        Ok(info)
    })
    .await
}

#[tauri::command]
pub async fn chapters_set_read(state: S<'_>, ids: Vec<i64>, read: bool) -> AppResult<Vec<ChapterReadInfo>> {
    changing(&state, move |c| reading::set_read(&mut c.db(), &ids, read)).await
}

#[tauri::command]
pub async fn chapters_mark_previous_read(state: S<'_>, id: i64) -> AppResult<Vec<ChapterReadInfo>> {
    changing(&state, move |c| reading::mark_previous_read(&mut c.db(), id)).await
}

/// Consulta a fonte de cada obra acompanhada, uma de cada vez, e devolve a lista com os contadores de novos.
#[tauri::command]
pub async fn series_refresh_following(state: S<'_>, request_id: String) -> AppResult<Vec<SeriesCard>> {
    let out = cancellable(&state, request_id, move |c, cancel| sources::refresh_following(c, Some(cancel))).await?;
    library_changed(&state);
    Ok(out)
}

#[tauri::command]
pub async fn online_stop(state: S<'_>) -> AppResult<()> {
    blocking(&state, sources::stop_online).await
}

#[tauri::command]
pub async fn series_following(state: S<'_>) -> AppResult<Vec<SeriesCard>> {
    blocking(&state, |c| sources::list_following(&c.db())).await
}

#[tauri::command]
pub async fn comic_origin(state: S<'_>, id: i64) -> AppResult<Option<ComicOrigin>> {
    blocking(&state, move |c| sources::comic_origin(&c.db(), id)).await
}

// ---------------------------------------------------------------------------
// Downloads
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn downloads_list(state: S<'_>, limit: i64) -> AppResult<Vec<DownloadView>> {
    blocking(&state, move |c| downloads::list(&c.db(), limit)).await
}

#[tauri::command]
pub async fn downloads_enqueue(state: S<'_>, chapter_ids: Vec<i64>) -> AppResult<Vec<i64>> {
    let core = state.inner().clone();
    blocking(&state, move |_| downloads::enqueue(&core, &chapter_ids)).await
}

#[tauri::command]
pub async fn download_pause(state: S<'_>, id: i64) -> AppResult<()> {
    blocking(&state, move |c| downloads::pause(c, id)).await
}

#[tauri::command]
pub async fn download_resume(state: S<'_>, id: i64) -> AppResult<()> {
    let core = state.inner().clone();
    blocking(&state, move |_| downloads::resume(&core, id)).await
}

#[tauri::command]
pub async fn download_cancel(state: S<'_>, id: i64) -> AppResult<()> {
    blocking(&state, move |c| downloads::cancel(c, id)).await
}

#[tauri::command]
pub async fn download_retry(state: S<'_>, id: i64) -> AppResult<()> {
    let core = state.inner().clone();
    blocking(&state, move |_| downloads::retry(&core, id)).await
}

#[tauri::command]
pub async fn download_now(state: S<'_>, id: i64) -> AppResult<()> {
    let core = state.inner().clone();
    blocking(&state, move |_| downloads::download_now(&core, id)).await
}

#[tauri::command]
pub async fn downloads_pause_all(state: S<'_>) -> AppResult<()> {
    blocking(&state, downloads::pause_all).await
}

#[tauri::command]
pub async fn downloads_resume_all(state: S<'_>) -> AppResult<()> {
    let core = state.inner().clone();
    blocking(&state, move |_| downloads::resume_all(&core)).await
}

#[tauri::command]
pub async fn downloads_cancel_all(state: S<'_>) -> AppResult<()> {
    blocking(&state, downloads::cancel_all).await
}

#[tauri::command]
pub async fn downloads_clear_finished(state: S<'_>) -> AppResult<usize> {
    blocking(&state, downloads::clear_finished).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn improvement_form_points_to_a_template_in_the_repo() {
        let template = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/ISSUE_TEMPLATE").join(IMPROVEMENT_TEMPLATE)).unwrap();
        assert!(template.lines().any(|line| line.trim() == format!("id: {IMPROVEMENT_FIELD}")), "o campo preenchido pelo endereço precisa existir no formulário");
    }

    #[test]
    fn improvement_url_carries_the_text_as_plain_values() {
        let url = url::Url::parse(&improvement_url("  Modo noturno & mais ", "Ler à noite #1\nsem cansar &labels=bug").unwrap()).unwrap();
        assert_eq!(url.as_str().split('?').next(), Some(IMPROVEMENT_FORM));
        let pairs: Vec<(String, String)> = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        assert_eq!(
            pairs,
            [
                ("template".into(), IMPROVEMENT_TEMPLATE.into()),
                ("title".into(), "Melhoria: Modo noturno & mais".into()),
                (IMPROVEMENT_FIELD.into(), "Ler à noite #1\nsem cansar &labels=bug".into()),
            ]
        );
    }

    #[test]
    fn improvement_url_refuses_empty_or_oversized_text() {
        assert!(improvement_url("  ", "texto").is_err());
        assert!(improvement_url("Título", "\n ").is_err());
        assert!(improvement_url(&"a".repeat(IMPROVEMENT_TITLE_MAX + 1), "texto").is_err());
        assert!(improvement_url("Título", &"a".repeat(IMPROVEMENT_TEXT_MAX + 1)).is_err());
        // Dentro do limite de caracteres, mas com acentos que triplicam no endereço.
        assert!(improvement_url("Título", &"çã".repeat(IMPROVEMENT_TEXT_MAX / 2)).is_err());
        assert!(improvement_url("Título", &"a".repeat(IMPROVEMENT_TEXT_MAX)).is_ok());
    }
}

// ---------------------------------------------------------------------------
// Notificações
// ---------------------------------------------------------------------------

/// Toda alteração avisa a interface com a contagem já gravada: a badge não precisa consultar de novo.
async fn notifications_changing(core: &Arc<Core>, f: impl FnOnce(&Core) -> AppResult<i64> + Send + 'static) -> AppResult<i64> {
    blocking(core, move |c| {
        let unread = f(c)?;
        notifications::changed(c, unread);
        Ok(unread)
    })
    .await
}

#[tauri::command]
pub async fn notifications_list(state: S<'_>, query: notifications::ListQuery) -> AppResult<NotificationPage> {
    blocking(&state, move |c| notifications::list(&c.db(), &query)).await
}

#[tauri::command]
pub async fn notifications_unread(state: S<'_>) -> AppResult<i64> {
    blocking(&state, |c| notifications::unread_count(&c.db())).await
}

#[tauri::command]
pub async fn notifications_set_read(state: S<'_>, ids: Vec<i64>, read: bool) -> AppResult<i64> {
    notifications_changing(&state, move |c| notifications::set_read(&c.db(), &ids, read, crate::db::now_ms())).await
}

#[tauri::command]
pub async fn notifications_mark_all_read(state: S<'_>, category: Option<String>) -> AppResult<i64> {
    notifications_changing(&state, move |c| notifications::mark_all_read(&c.db(), category.as_deref(), crate::db::now_ms())).await
}

#[tauri::command]
pub async fn notifications_remove(state: S<'_>, ids: Vec<i64>) -> AppResult<i64> {
    notifications_changing(&state, move |c| notifications::remove(&c.db(), &ids)).await
}

#[tauri::command]
pub async fn notifications_clear_read(state: S<'_>) -> AppResult<i64> {
    notifications_changing(&state, |c| {
        let conn = c.db();
        notifications::clear_read(&conn)?;
        notifications::unread_count(&conn)
    })
    .await
}

#[tauri::command]
pub async fn notification_target(state: S<'_>, id: i64, action: Option<notifications::Action>) -> AppResult<notifications::Target> {
    blocking(&state, move |c| notifications::resolve(&c.db(), id, action)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeStatus {
    /// granted | denied | prompt
    permission: String,
}

#[tauri::command]
pub async fn notifications_native_status(app: AppHandle) -> AppResult<NativeStatus> {
    use tauri_plugin_notification::{NotificationExt, PermissionState};
    let permission = match app.notification().permission_state() {
        Ok(PermissionState::Granted) => "granted",
        Ok(PermissionState::Denied) => "denied",
        Ok(_) => "prompt",
        Err(_) => "denied",
    };
    Ok(NativeStatus { permission: permission.into() })
}

/// Pede a permissão (no desktop ela já vem concedida) e mostra um aviso de teste, sem guardar nada.
#[tauri::command]
pub async fn notifications_native_test(app: AppHandle) -> AppResult<NativeStatus> {
    use tauri_plugin_notification::{NotificationExt, PermissionState};
    // No Android, o plugin nunca responde a um pedido de permissão já concedida: só pede quando falta.
    let state = match app.notification().permission_state() {
        Ok(PermissionState::Granted) => PermissionState::Granted,
        _ => app.notification().request_permission().map_err(|e| AppError::user("native_failed", format!("O sistema não permitiu notificações: {e}")))?,
    };
    if state != PermissionState::Granted {
        return Ok(NativeStatus { permission: "denied".into() });
    }
    crate::native_notice(&app)
        .title("Notificações do Prancha")
        .body("É assim que os avisos importantes aparecem fora da janela.")
        .show()
        .map_err(|e| AppError::user("native_failed", format!("O sistema não exibiu a notificação: {e}")))?;
    Ok(NativeStatus { permission: "granted".into() })
}

// ---------------------------------------------------------------------------
// Telemetria (ver telemetry.rs). Nada aqui bloqueia a interface: a rede só entra em `telemetry_forget`,
// pedido pela própria pessoa.
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn telemetry_status(state: S<'_>) -> AppResult<crate::telemetry::Status> {
    blocking(&state, |c| c.telemetry.status(&c.db())).await
}

#[tauri::command]
pub async fn telemetry_set_consent(state: S<'_>, granted: bool) -> AppResult<crate::telemetry::Status> {
    blocking(&state, move |c| {
        let status = c.telemetry.set_consent(&c.db(), granted)?;
        if granted {
            c.telemetry.request_flush();
        }
        Ok(status)
    })
    .await
}

#[tauri::command]
pub async fn telemetry_reset_id(state: S<'_>) -> AppResult<crate::telemetry::Status> {
    blocking(&state, |c| c.telemetry.reset_id(&c.db())).await
}

/// Revoga e pede ao servidor que apague o que esta instalação enviou. Os envios param antes da rede.
#[tauri::command]
pub async fn telemetry_forget(state: S<'_>) -> AppResult<crate::telemetry::Status> {
    blocking(&state, |c| {
        let id = c.telemetry.begin_forget(&c.db())?;
        if let Some(id) = id {
            c.telemetry.send_forget(&id)?;
            c.telemetry.finish_forget(&c.db())?;
        }
        c.telemetry.status(&c.db())
    })
    .await
}

#[tauri::command]
pub async fn telemetry_record(state: S<'_>, events: Vec<Value>) -> AppResult<usize> {
    Ok(state.telemetry.record_from_ui(&events))
}

#[tauri::command]
pub async fn telemetry_ready(state: S<'_>) -> AppResult<()> {
    state.telemetry.ready();
    Ok(())
}

// ---------------------------------------------------------------------------
// MyAnimeList (ver mal/mod.rs). A rede só entra no que a pessoa pede ou ao abrir uma obra, sempre fora da
// thread principal; os tokens nunca chegam à interface.
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn mal_status(state: S<'_>) -> AppResult<crate::mal::Status> {
    blocking(&state, |c| c.mal.status(&c.db())).await
}

// ---------------------------------------------------------------------------
// Conta do Prancha e sincronização
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn account_status(state: S<'_>) -> AppResult<crate::account::Status> {
    blocking(&state, |c| c.account.status(&c.db())).await
}

/// Abre o login (Google ou Discord) no navegador e espera a volta. Depois, a primeira sincronização começa sozinha.
#[tauri::command]
pub async fn account_sign_in(app: AppHandle, state: S<'_>, provider: String) -> AppResult<crate::account::Status> {
    let opener = app.clone();
    let status = blocking(&state, move |c| {
        let status = c.account.sign_in(&provider, &|url| {
            opener.opener().open_url(url, None::<&str>).map_err(|_| AppError::user("open_failed", "Não foi possível abrir o navegador para entrar na conta."))
        })?;
        c.sync.request();
        Ok(status)
    })
    .await?;
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        #[cfg(desktop)]
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok(status)
}

#[tauri::command]
pub async fn account_cancel(state: S<'_>) -> AppResult<()> {
    state.account.cancel_sign_in();
    Ok(())
}

/// O retorno do login que o sistema entregou ao app (`app.prancha://auth?code=...`, no Android).
#[tauri::command]
pub async fn account_deliver_redirect(state: S<'_>, url: String) -> AppResult<bool> {
    Ok(state.account.deliver_redirect(&url))
}

#[tauri::command]
pub async fn account_sign_out(state: S<'_>) -> AppResult<()> {
    blocking(&state, |c| c.account.sign_out(&c.db())).await
}

#[tauri::command]
pub async fn account_devices(state: S<'_>) -> AppResult<Value> {
    blocking(&state, |c| c.account.devices()).await
}

#[tauri::command]
pub async fn account_remove_device(state: S<'_>, id: String) -> AppResult<bool> {
    blocking(&state, move |c| c.account.remove_device(&id)).await
}

/// Tudo o que a conta tem na nuvem, num arquivo JSON que a pessoa escolhe onde salvar. Devolve o caminho, ou nada se
/// a pessoa cancelou.
#[cfg(desktop)]
#[tauri::command]
pub async fn account_export(app: AppHandle, state: S<'_>) -> AppResult<Option<String>> {
    let data = blocking(&state, |c| c.account.export()).await?;
    let date = chrono_like_date(prancha_core::db::now_ms());
    let picked = app.dialog().file().set_file_name(format!("prancha-conta-{date}.json")).add_filter("JSON", &["json"]).blocking_save_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let text = serde_json::to_string_pretty(&data).map_err(|_| AppError::user("internal", "Falha interna."))?;
    std::fs::write(&path, text).map_err(|e| AppError::user("export_failed", format!("Não foi possível salvar o arquivo: {e}")))?;
    Ok(Some(path.display().to_string()))
}

/// No Android ainda não há onde salvar o arquivo: a exportação fica no PC.
#[cfg(mobile)]
#[tauri::command]
pub async fn account_export() -> AppResult<Option<String>> {
    Err(AppError::user("unsupported", "Exporte os dados pelo Prancha no computador."))
}

/// AAAA-MM-DD em UTC, sem depender de uma biblioteca de datas.
#[cfg(desktop)]
fn chrono_like_date(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    // Algoritmo de Howard Hinnant (dias desde 1970-01-01 para a data civil).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Apaga na nuvem os dados e a própria conta. O que está neste aparelho fica.
#[tauri::command]
pub async fn account_delete(state: S<'_>) -> AppResult<()> {
    blocking(&state, |c| c.account.delete_everything(&c.db())).await
}

#[tauri::command]
pub async fn sync_status(state: S<'_>) -> AppResult<crate::sync::SyncStatus> {
    blocking(&state, |c| crate::sync::status(c, &c.db())).await
}

#[tauri::command]
pub async fn sync_now(state: S<'_>) -> AppResult<()> {
    state.sync.request();
    Ok(())
}

/// Abre a autorização no navegador e espera a pessoa voltar (até alguns minutos, ou `mal_connect_cancel`).
#[tauri::command]
pub async fn mal_connect(app: AppHandle, state: S<'_>) -> AppResult<crate::mal::Status> {
    let opener = app.clone();
    let status = blocking(&state, move |c| {
        c.mal.connect(&|url| {
            opener
                .opener()
                .open_url(url, None::<&str>)
                .map_err(|_| AppError::user("open_failed", "Não foi possível abrir o navegador para entrar no MyAnimeList."))
        })
    })
    .await?;
    // A pessoa estava no navegador: traz o Prancha de volta para mostrar a conta conectada.
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        #[cfg(desktop)]
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok(status)
}

#[tauri::command]
pub async fn mal_connect_cancel(state: S<'_>) -> AppResult<()> {
    state.mal.cancel_connect();
    Ok(())
}

/// Devolve quantas atualizações pendentes foram descartadas.
#[tauri::command]
pub async fn mal_disconnect(state: S<'_>) -> AppResult<i64> {
    blocking(&state, |c| c.mal.disconnect(&mut c.db())).await
}

/// A associação da obra. Com `lookup`, procura no MAL se ainda não há nada decidido.
#[tauri::command]
pub async fn mal_series(state: S<'_>, series_id: i64, lookup: bool) -> AppResult<crate::mal::SeriesStatus> {
    blocking(&state, move |c| c.mal.series_status(series_id, lookup)).await
}

#[tauri::command]
pub async fn mal_search(state: S<'_>, series_id: i64, query: String) -> AppResult<Vec<crate::mal::Candidate>> {
    blocking(&state, move |c| c.mal.search(series_id, &query)).await
}

#[tauri::command]
pub async fn mal_link(state: S<'_>, series_id: i64, mal_id: i64) -> AppResult<crate::mal::SeriesStatus> {
    blocking(&state, move |c| c.mal.link(series_id, mal_id)).await
}

#[tauri::command]
pub async fn mal_unlink(state: S<'_>, series_id: i64) -> AppResult<crate::mal::SeriesStatus> {
    blocking(&state, move |c| c.mal.unlink(series_id)).await
}

#[tauri::command]
pub async fn mal_reset_link(state: S<'_>, series_id: i64) -> AppResult<crate::mal::SeriesStatus> {
    blocking(&state, move |c| c.mal.reset_link(series_id)).await
}

#[tauri::command]
pub async fn mal_retry(state: S<'_>) -> AppResult<usize> {
    blocking(&state, |c| c.mal.retry(&c.db())).await
}

#[tauri::command]
pub async fn mal_discard_failed(state: S<'_>) -> AppResult<usize> {
    blocking(&state, |c| c.mal.discard_failed(&c.db())).await
}

/// A página da obra no site do MAL, no navegador.
#[tauri::command]
pub async fn mal_open(app: AppHandle, mal_id: i64) -> AppResult<()> {
    if mal_id <= 0 {
        return Err(AppError::user("mal_not_found", "Esta obra não foi encontrada no MyAnimeList."));
    }
    app.opener()
        .open_url(format!("https://myanimelist.net/manga/{mal_id}"), None::<&str>)
        .map_err(|_| AppError::user("open_failed", "Não foi possível abrir o navegador."))
}
