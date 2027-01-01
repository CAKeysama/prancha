//! Prancha — comandos da interface, protocolo `prancha://` e atualizador, sobre o núcleo `prancha-core`.
//! O aplicativo (apps/desktop) só monta o contexto do Tauri e chama [`run`].

#[cfg(target_os = "android")]
pub mod android;
pub mod commands;
pub mod diagnostics;
pub mod protocol;
pub mod updates;

// Os módulos do núcleo ficam acessíveis como `crate::db`, `crate::core`… como eram antes da separação.
#[cfg(target_os = "android")]
use prancha_core::exit_reason;
use prancha_core::{account, backup, batch, bookmarks, core, covers, db, error, extensions, folders, formats, guided, import, library, location, mal, notifications, pages, reading_log, sync, telemetry};

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{Emitter, Manager, RunEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::core::Core;
use crate::import::Emit;

/// Pasta de dados: `PRANCHA_DATA_DIR` (testes e instalações portáteis) ou a pasta padrão do sistema.
fn resolve_data_dir(app: &tauri::App) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("PRANCHA_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Atende os pedidos de passagem da verificação anti-robô do servidor das fontes do Mihon (solver.rs).
/// Antes de o servidor iniciar, que só acontece no primeiro uso de uma fonte dessas. No Android não há servidor: a
/// verificação abre numa tela do app (`VerifyActivity`).
#[cfg(not(target_os = "android"))]
fn start_solver(app: &tauri::AppHandle, core: &Arc<Core>) {
    let (app, weak) = (app.clone(), Arc::downgrade(core));
    let solve: extensions::solver::Solve = Arc::new(move |url, timeout| {
        let core = weak.upgrade().ok_or("o Prancha está fechando")?;
        commands::solve_automatically(&app, &core, url, timeout)
    });
    match extensions::solver::serve(solve) {
        Ok(endpoint) => {
            let _ = core.suwayomi.solver_url.set(endpoint.url);
        }
        Err(e) => log::warn!("passagem automática da verificação indisponível: {e}"),
    }
}

/// Um aviso do sistema com a identidade do app. No Android, sem ícone próprio, o plugin usa um "i" genérico; o desenho é
/// `res/drawable/ic_notification.xml` e a cor, a do fundo do ícone do app (`ic_launcher_background`).
pub(crate) fn native_notice(app: &tauri::AppHandle) -> tauri_plugin_notification::NotificationBuilder<tauri::Wry> {
    use tauri_plugin_notification::NotificationExt;
    let notice = app.notification().builder();
    #[cfg(target_os = "android")]
    let notice = notice.icon("ic_notification").icon_color("#1F6FEB");
    notice
}

/// Notificações do sistema: só com a janela fora de foco (com ela à vista, a central basta), e um
/// clique traz o Prancha para a frente e executa a ação da notificação.
fn connect_native_notifications(app: &tauri::AppHandle, core: &Core) {
    use notifications::{NativeNotice, NativeOutcome};
    use tauri_plugin_notification::{NotificationExt, PermissionState};
    let handle = app.clone();
    let notifier: notifications::Notifier = Arc::new(move |notice: &NativeNotice| {
        #[cfg(not(target_os = "android"))]
        let focused = handle.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
        // No Android a janela não sabe se tem foco: vale se o app está na tela.
        #[cfg(target_os = "android")]
        let focused = android::app_visible(&handle);
        #[cfg(target_os = "android")]
        android::ask_notifications_once(&handle, focused);
        if focused {
            return NativeOutcome::Skipped;
        }
        match handle.notification().permission_state() {
            Ok(PermissionState::Granted) => {}
            Ok(_) => return NativeOutcome::Denied,
            Err(_) => return NativeOutcome::Failed,
        }
        let Ok(id) = i32::try_from(notice.id) else { return NativeOutcome::Failed };
        match native_notice(&handle).id(id).title(&notice.title).body(&notice.body).show() {
            Ok(()) => NativeOutcome::Shown,
            Err(e) => {
                log::warn!("notificação do sistema: {e}");
                NativeOutcome::Failed
            }
        }
    });
    let _ = core.notifier.set(notifier);
    let handle = app.clone();
    let _ = app.notification().on_action(move |performed| {
        if performed.action_id() != "tap" {
            return;
        }
        if let Some(window) = handle.get_webview_window("main") {
            #[cfg(desktop)]
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        if let Some(notification) = performed.notification() {
            let _ = handle.emit(notifications::EVENT_ACTIVATE, serde_json::json!({ "id": notification.id() }));
        }
    });
}

/// Conta a abertura (só com consentimento) e inicia a thread de envio, que dorme até ter o que mandar.
fn start_telemetry(app: &tauri::App, core: &Arc<Core>) {
    use tauri::utils::config::BundleType;
    let channel = if cfg!(debug_assertions) {
        "dev"
    } else if cfg!(target_os = "android") {
        // O APK publicado nas releases do GitHub; o servidor aceita desde a migração 20261116150000.
        "apk"
    } else {
        match tauri::utils::platform::bundle_type() {
            Some(BundleType::Nsis) => "nsis",
            Some(BundleType::Msi) => "msi",
            _ => "unknown",
        }
    };
    let meta = telemetry::AppMeta::current(app.package_info().version.to_string(), channel);
    if let Err(e) = core.telemetry.on_launch(&core.db(), meta) {
        log::warn!("telemetria na abertura: {e}");
    }
    core.telemetry.spawn();
}

/// No Android o reqwest confere certificados pela JVM: o verificador precisa do contexto do app antes da
/// primeira conexão HTTPS.
#[cfg(target_os = "android")]
fn init_android_tls() {
    let ctx = ndk_context::android_context();
    // SAFETY: os ponteiros da JVM e da Activity vêm do tao e valem enquanto o processo existir.
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    let result = vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
        let context = unsafe { jni::objects::JObject::from_raw(env, ctx.context().cast()) };
        rustls_platform_verifier::android::init_with_env(env, context)
    });
    if let Err(e) = result {
        log::warn!("verificador de certificados do Android: {e}");
    }
}

/// Fechamento normal: guarda no disco o que a telemetria ainda não enviou e marca a saída limpa. Sem rede.
pub(crate) fn close_session(core: &Core) {
    if let Err(e) = core.telemetry.on_exit(&core.db()) {
        log::warn!("telemetria no fechamento: {e}");
    }
    if let Err(e) = diagnostics::on_exit(&core.db()) {
        log::warn!("marca de sessão no fechamento: {e}");
    }
}

/// Monta e roda o aplicativo com o contexto (tauri.conf.json, ícones e frontend) de quem chama.
pub fn run(context: tauri::Context<tauri::Wry>) {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init()).plugin(android::init_screen()).plugin(android::init_background()).plugin(android::init_vault()).plugin(android::init_updater()).plugin(android::init_mihon()).plugin(android::init_shortcuts());
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(updates::Session::default())
        .manage(commands::OpenedComic::default())
        .manage(commands::ChosenShortcut::default())
        .register_asynchronous_uri_scheme_protocol("prancha", |ctx, request, responder| {
            // A janela de verificação mostra um site de terceiros, que não pode ler nada da biblioteca.
            if ctx.webview_label() != "main" {
                responder.respond(protocol::forbidden());
                return;
            }
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || {
                let core = app.state::<Arc<Core>>();
                responder.respond(protocol::handle(&core, &request));
            });
        })
        .setup(|app| {
            #[cfg(target_os = "android")]
            init_android_tls();
            let data_dir = resolve_data_dir(app)?;
            // O registro começa antes do núcleo: uma falha ao abrir o banco também fica no arquivo.
            diagnostics::init_filter(&data_dir);
            let verbose = diagnostics::verbose_from_db(&data_dir.join("prancha.db"));
            if let Err(e) = app.handle().plugin(diagnostics::plugin(&data_dir, verbose)) {
                eprintln!("registro de diagnóstico indisponível: {e}");
            }
            diagnostics::install_panic_hook(verbose);
            log::info!("Prancha {} iniciando", app.package_info().version);
            // Uma restauração pedida na sessão anterior troca os dados antes de o banco abrir.
            backup::apply_pending(&data_dir);
            backup::clean_staging(&data_dir);
            let handle = app.handle().clone();
            let emit: Emit = Arc::new(move |event: &str, payload| {
                let _ = handle.emit(event, payload);
            });
            match Core::init(data_dir.clone(), emit) {
                Ok(core) => {
                    let core = Arc::new(core);
                    if let Err(e) = updates::forgive_exit(&core.db(), &app.package_info().version) {
                        log::warn!("marca de sessão depois da atualização: {e}");
                    }
                    // No Android quem encerra o app é o sistema, e quase nunca por uma queda: o motivo que ele guardou decide.
                    #[cfg(target_os = "android")]
                    if let Err(e) = exit_reason::settle(&core.db(), |session| android::last_ending(app.handle(), session)) {
                        log::warn!("motivo do encerramento anterior: {e}");
                    }
                    match diagnostics::on_launch(&core.db()) {
                        Ok(true) => log::warn!("a sessão anterior terminou sem fechamento normal"),
                        Ok(false) => {}
                        Err(e) => log::warn!("marca de sessão do diagnóstico: {e}"),
                    }
                    if let Err(e) = updates::reconcile(&core.db(), &app.package_info().version) {
                        updates::log(&core.paths.data_dir, &format!("conciliação: {e}"));
                    }
                    connect_native_notifications(app.handle(), &core);
                    #[cfg(not(target_os = "android"))]
                    start_solver(app.handle(), &core);
                    // No Android, as extensões do Mihon usam o DNS escolhido desde a abertura, como as do Prancha.
                    #[cfg(target_os = "android")]
                    {
                        let dns = library::get_setting(&core.db(), extensions::doh::SETTING).ok().flatten();
                        extensions::mihon::set_dns(dns.as_ref().and_then(|v| v.as_str()));
                        // E a passagem automática da verificação, ligada por padrão como no Windows e no Mihon.
                        let auto = library::get_setting(&core.db(), "sources.autoVerify").ok().flatten();
                        extensions::mihon::set_auto_verify(auto.and_then(|v| v.as_bool()).unwrap_or(true));
                    }
                    start_telemetry(app, &core);
                    core.mal.spawn();
                    sync::Sync::spawn(core.clone());
                    app.manage(core.clone());
                    #[cfg(target_os = "android")]
                    android::watch_opened(app.handle(), core.clone());
                    #[cfg(target_os = "android")]
                    android::watch_shortcuts(app.handle());
                    #[cfg(target_os = "android")]
                    android::app_started(app.handle(), core.clone());
                    let opened = std::time::Instant::now();
                    // Em paralelo ao resto, e só depois de a janela abrir: a primeira tela online não espera as extensões.
                    let warming = core.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(extensions::sources::WARM_UP_DELAY);
                        if let Err(e) = extensions::sources::warm_up(&warming) {
                            log::warn!("extensões não preparadas com antecedência: {e}");
                        }
                    });
                    std::thread::spawn(move || {
                        // Antes dos downloads: nada da obra que não pode aparecer volta a baixar.
                        if let Err(e) = extensions::sources::forget_blocked(&core, &core.db()) {
                            log::warn!("limpeza de obras bloqueadas falhou: {e}");
                        }
                        // Antes da verificação, que pode demorar: com a tela aberta, um download novo já estaria correndo.
                        if let Err(e) = extensions::downloads::on_startup(&core) {
                            log::warn!("downloads não retomados: {e}");
                        }
                        // Antes da verificação: um arquivo movido dentro de uma pasta monitorada é religado, e não dado como ausente.
                        match core.folders.start(&core) {
                            Ok(ready) => {
                                let _ = ready.recv_timeout(std::time::Duration::from_secs(120));
                            }
                            Err(e) => log::warn!("pastas monitoradas não iniciadas: {e}"),
                        }
                        if let Err(e) = core.verify_files() {
                            log::warn!("verificação de arquivos falhou: {e}");
                        }
                        if let Err(e) = extensions::sources::prune_stale(&core, &core.db()) {
                            log::warn!("limpeza de obras antigas falhou: {e}");
                        }
                        let expired = core.page_cache.prune();
                        if expired > 0 {
                            log::info!("cache de páginas online: {expired} capítulos vencidos removidos");
                        }
                        // Por último, e depois de a janela abrir: capítulos novos das obras da biblioteca.
                        std::thread::sleep(extensions::sources::LIBRARY_CHECK_DELAY.saturating_sub(opened.elapsed()));
                        match backup::daily(&core.paths.db, &core.paths.data_dir) {
                            Ok(true) => log::info!("cópia de segurança diária feita"),
                            Ok(false) => {}
                            Err(e) => log::warn!("cópia de segurança diária falhou: {e}"),
                        }
                        match extensions::sources::check_library(&core) {
                            Ok(checked) => log::info!("verificação da biblioteca: {checked} obras consultadas"),
                            Err(e) => log::warn!("verificação da biblioteca falhou: {e}"),
                        }
                        if let Err(e) = extensions::updates::check_on_startup(&core) {
                            log::warn!("verificação de versões novas das extensões falhou: {e}");
                        }
                        // Fica até o app fechar: as fontes são consultadas uma vez por dia, também com ele aberto por dias, e
                        // quem acabou de guardar as primeiras obras não espera a próxima abertura.
                        loop {
                            match extensions::suggestions::refresh(&core) {
                                Ok(true) => log::info!("recomendados: candidatas atualizadas"),
                                Ok(false) => {}
                                Err(e) => log::warn!("recomendados não atualizados: {e}"),
                            }
                            std::thread::sleep(extensions::suggestions::CHECK_EVERY);
                        }
                    });
                    Ok(())
                }
                Err(e) => {
                    log::error!("dados não abriram: {e}");
                    app.dialog()
                        .message(format!(
                            "Não foi possível abrir os dados do Prancha em “{}”.\n\n{e}",
                            data_dir.display()
                        ))
                        .title("Prancha não pôde iniciar")
                        .kind(MessageDialogKind::Error)
                        .blocking_show();
                    Err(Box::new(e))
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::diagnostics_log,
            commands::diagnostics_status,
            commands::diagnostics_report,
            commands::diagnostics_open_logs,
            commands::backup_list,
            commands::backup_export,
            commands::backup_pick,
            commands::backup_inspect,
            commands::backup_restore,
            commands::backup_status,
            commands::get_settings,
            commands::set_setting,
            commands::list_comics,
            commands::get_home,
            commands::get_comic,
            commands::list_tags,
            commands::update_metadata,
            commands::set_favorite,
            commands::set_read_status,
            commands::reset_progress,
            commands::remove_comic,
            commands::relocate_comic,
            commands::reveal_comic,
            commands::open_data_dir,
            commands::pick_import_paths,
            commands::take_opened_comic,
            commands::take_shortcut,
            commands::screen_immersive,
            commands::screen_bars,
            commands::screen_keyboard,
            commands::screen_leave,
            commands::start_import,
            commands::cancel_import,
            commands::open_comic,
            commands::save_progress,
            commands::set_pdf_page_count,
            commands::pending_pdf_covers,
            commands::save_pdf_cover,
            commands::report_pdf_cover_failure,
            commands::guided_page,
            commands::guided_analyze_image,
            commands::guided_save_corrections,
            commands::guided_clear_corrections,
            commands::list_collections,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::set_comic_collections,
            commands::add_to_collection,
            commands::remove_from_collection,
            commands::storage_info,
            commands::clear_cover_cache,
            commands::clear_page_cache,
            commands::clear_online_cache,
            commands::regenerate_covers,
            commands::verify_library,
            commands::library_folders_list,
            commands::library_folder_add,
            commands::library_folder_remove,
            commands::library_folder_rescan,
            commands::updates_snapshot,
            commands::updates_check,
            commands::updates_decline,
            commands::updates_notes_shown,
            commands::updates_install,
            commands::updates_cancel,
            commands::updates_history,
            commands::updates_open_release,
            commands::open_improvement_form,
            commands::open_project_overview,
            commands::repositories_list,
            commands::repositories_recommended,
            commands::repository_preview,
            commands::repository_add,
            commands::repository_accept_key,
            commands::repository_remove,
            commands::repository_set_enabled,
            commands::repository_sync,
            commands::repositories_sync_all,
            commands::extension_catalog,
            commands::extension_catalog_languages,
            commands::extensions_list,
            commands::extension_install,
            commands::extension_update,
            commands::extension_updates,
            commands::extensions_update_all,
            commands::extension_remove,
            commands::extension_set_enabled,
            commands::sources_list,
            commands::source_popular,
            commands::source_latest,
            commands::source_search,
            commands::source_cancel,
            commands::series_stored,
            commands::series_check,
            commands::series_cards,
            commands::series_open,
            commands::series_set_following,
            commands::source_verify,
            commands::sources_clear_cookies,
            commands::series_library,
            commands::series_set_favorite,
            commands::series_set_collections,
            commands::series_add_to_collection,
            commands::series_remove_from_collection,
            commands::series_set_read,
            commands::series_forget,
            commands::series_set_chapter_sort,
            commands::series_set_hidden_groups,
            commands::series_similar,
            commands::series_suggestions,
            commands::series_suggestion_dismiss,
            commands::series_migration_candidates,
            commands::series_migration_preview,
            commands::series_migrate,
            commands::bookmarks_list,
            commands::bookmark_toggle,
            commands::reading_log_record,
            commands::reading_log_clear,
            commands::bookmark_remove,
            commands::series_bookmarks,
            commands::library_batch,
            commands::chapter_feed,
            commands::series_set_reader_mode,
            commands::series_set_reader_direction,
            commands::comic_set_reader_mode,
            commands::comic_set_reader_direction,
            commands::chapter_open,
            commands::chapter_save_progress,
            commands::chapter_focus,
            commands::chapter_reset_progress,
            commands::chapter_acknowledge,
            commands::chapter_reading_start,
            commands::chapter_reading_touch,
            commands::chapter_reading_end,
            commands::chapter_reading_complete,
            commands::chapters_set_read,
            commands::chapters_mark_previous_read,
            commands::series_refresh_following,
            commands::online_stop,
            commands::series_following,
            commands::comic_origin,
            commands::downloads_list,
            commands::downloads_enqueue,
            commands::download_pause,
            commands::download_resume,
            commands::download_cancel,
            commands::download_retry,
            commands::download_now,
            commands::downloads_pause_all,
            commands::downloads_resume_all,
            commands::downloads_cancel_all,
            commands::downloads_clear_finished,
            commands::notifications_list,
            commands::notifications_unread,
            commands::notifications_set_read,
            commands::notifications_mark_all_read,
            commands::notifications_remove,
            commands::notifications_clear_read,
            commands::notification_target,
            commands::notifications_native_status,
            commands::notifications_native_test,
            commands::telemetry_status,
            commands::telemetry_set_consent,
            commands::telemetry_reset_id,
            commands::telemetry_forget,
            commands::telemetry_record,
            commands::telemetry_ready,
            commands::account_status,
            commands::account_sign_in,
            commands::account_cancel,
            commands::account_deliver_redirect,
            commands::account_sign_out,
            commands::account_devices,
            commands::account_remove_device,
            commands::account_export,
            commands::account_delete,
            commands::sync_status,
            commands::sync_now,
            commands::mal_status,
            commands::mal_connect,
            commands::mal_connect_cancel,
            commands::mal_disconnect,
            commands::mal_series,
            commands::mal_search,
            commands::mal_link,
            commands::mal_unlink,
            commands::mal_reset_link,
            commands::mal_retry,
            commands::mal_discard_failed,
            commands::mal_open,
        ])
        .build(context)
        .expect("erro ao executar o Prancha")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(core) = app.try_state::<Arc<Core>>() {
                    close_session(&core);
                    log::info!("Prancha fechado normalmente");
                }
            }
        });
}
