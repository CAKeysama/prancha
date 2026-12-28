//! Estado compartilhado do aplicativo (independente do Tauri, para facilitar testes).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use rusqlite::Connection;
use serde_json::json;

use crate::account::Account;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::extensions::doh::{self, Provider};
use crate::extensions::downloads::Downloads;
use crate::extensions::net::Net;
use crate::extensions::page_cache::PageCache;
use crate::extensions::page_queue::PageQueue;
use crate::extensions::runtime::SourceEngine;
use crate::extensions::sources::{ChapterPages, Foreground, Gate, Requests};
use crate::extensions::suwayomi::Suwayomi;
use crate::folders::Folders;
use crate::import::{EVENT_LIBRARY, Emit, Importer};
use crate::library;
use crate::mal::Mal;
use crate::notifications::{Event, Kind, NewNotification};
use crate::pages::PageService;
use crate::telemetry::Telemetry;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db: PathBuf,
    pub covers: PathBuf,
    pub pages_cache: PathBuf,
    /// Páginas lidas online (M07). Ver extensions/page_cache.rs.
    pub online_cache: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: PathBuf) -> std::io::Result<Self> {
        let p = AppPaths {
            db: data_dir.join("prancha.db"),
            covers: data_dir.join("cache").join("covers"),
            pages_cache: data_dir.join("cache").join("pages"),
            online_cache: data_dir.join("cache").join("online"),
            data_dir,
        };
        std::fs::create_dir_all(&p.covers)?;
        std::fs::create_dir_all(&p.pages_cache)?;
        Ok(p)
    }
}

pub struct Core {
    pub paths: AppPaths,
    db: Mutex<Connection>,
    pub pages: PageService,
    pub importer: Importer,
    pub emit: Emit,
    pub guided_lock: Mutex<()>,
    pub net: Arc<Net>,
    /// Criado no primeiro uso: quem não usa extensões não paga por ele e nada aqui impede o app de abrir.
    engine: OnceLock<Result<SourceEngine, String>>,
    pub downloads: Downloads,
    pub requests: Requests,
    /// Quem a pessoa está esperando passa na frente do segundo plano na mesma fonte.
    pub foreground: Foreground,
    pub cover_gate: Gate,
    /// Separada das capas: a página que a pessoa está lendo não espera uma grade de capas.
    pub page_gate: PageQueue,
    pub chapter_pages: ChapterPages,
    pub page_cache: PageCache,
    /// Também só no primeiro uso: sem repositório do Mihon, nada é baixado nem iniciado.
    pub suwayomi: Suwayomi,
    /// A troca do número antigo das obras do Mihon pelo endereço delas. Ver extensions/identity.rs.
    pub identity: crate::extensions::identity::Identity,
    /// Quem lê ou grava o arquivo das recomendações do Início. Ver extensions/suggestions. Pega-se antes do banco.
    pub suggestions: Mutex<()>,
    /// Notificações do sistema operacional, ligadas pelo app Tauri. Sem ele (testes), só a central.
    pub notifier: OnceLock<crate::notifications::Notifier>,
    /// Desligada até a pessoa aceitar. Ver telemetry.rs.
    pub telemetry: Arc<Telemetry>,
    /// Integração com o MyAnimeList. Sem conta conectada, não faz nada. Ver mal/mod.rs.
    pub mal: Arc<Mal>,
    /// A conta do Prancha (Google ou Discord). Sem conta, nada sai do aparelho. Ver account/mod.rs.
    pub account: Arc<Account>,
    /// A sincronização da leitura online entre aparelhos. Parada sem conta. Ver sync/mod.rs.
    pub sync: crate::sync::Sync,
    /// Pastas monitoradas (M06). Só começam a ser observadas com `Folders::start`. Ver folders.rs.
    pub folders: Folders,
}

impl Core {
    pub fn init(data_dir: PathBuf, emit: Emit) -> AppResult<Self> {
        let paths = AppPaths::new(data_dir)?;
        let conn = db::open(&paths.db)?;
        library::mark_interrupted_jobs(&conn)?;
        // Nenhuma sessão de leitura sobrevive a uma abertura do app: as que uma queda deixou abertas viram "Em andamento".
        crate::extensions::reading::recover_sessions(&conn)?;
        if let Err(e) = crate::notifications::prune(&conn, db::now_ms()) {
            log::warn!("limpeza das notificações falhou: {e}");
        }
        let telemetry = Arc::new(Telemetry::from_env());
        // A telemetria nunca impede o app de abrir: se o estado dela não puder ser lido, fica desligada.
        if let Err(e) = telemetry.load(&conn) {
            log::warn!("estado da telemetria não lido: {e}");
        }
        let mal = Arc::new(Mal::from_env(paths.db.clone(), emit.clone()));
        let account = Arc::new(Account::from_env(paths.db.clone(), emit.clone()));
        let db_path = paths.db.clone();
        let importer = Importer::spawn(move || db::open(&db_path), paths.covers.clone(), emit.clone())?;
        // Capas pendentes ou geradas com parâmetros antigos são refeitas em segundo plano.
        importer.enqueue_covers();
        let page_cache = PageCache::new(paths.online_cache.clone());
        // O DNS das fontes (X02) vale desde a abertura.
        let net = Arc::new(Net::from_env());
        let dns = library::get_setting(&conn, doh::SETTING).ok().flatten();
        net.doh().set_provider(Provider::from_setting(dns.as_ref().and_then(|v| v.as_str())));
        Ok(Core { pages: PageService::new(paths.pages_cache.clone()), paths, db: Mutex::new(conn), importer, emit, guided_lock: Mutex::new(()), net, engine: OnceLock::new(), downloads: Downloads::default(), requests: Requests::default(), foreground: Foreground::default(), cover_gate: Gate::default(), page_gate: PageQueue::default(), chapter_pages: ChapterPages::default(), page_cache, suwayomi: Suwayomi::default(), identity: crate::extensions::identity::Identity::default(), suggestions: Mutex::new(()), notifier: OnceLock::new(), telemetry, mal, account, sync: crate::sync::Sync::default(), folders: Folders::default() })
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn engine(&self) -> AppResult<&SourceEngine> {
        let built = self.engine.get_or_init(|| SourceEngine::new(self.net.clone(), self.paths.db.clone()).map_err(|e| e.to_string()));
        built.as_ref().map_err(|e| AppError::user("extension_load", e.clone()))
    }

    /// Confere se os arquivos ainda existem e atualiza o indicador `missing`.
    /// Usa uma conexão própria para não segurar o banco principal.
    /// As HQs de uma pasta monitorada indisponível (rede, disco externo) ficam como estão.
    pub fn verify_files(&self) -> AppResult<(usize, usize)> {
        let conn = db::open(&self.paths.db)?;
        let offline = crate::folders::unavailable_roots(&conn)?;
        let infos: Vec<_> = library::all_file_infos(&conn)?.into_iter().filter(|i| !offline.iter().any(|root| Path::new(&i.path).starts_with(root))).collect();
        let (mut missing, mut restored) = (0, 0);
        let started = db::now_ms();
        let mut gone = NewNotification::new(Kind::FilesMissing).grouped(crate::notifications::DOWNLOADS_WINDOW_MS);
        for info in infos {
            let exists = crate::location::exists(Path::new(&info.path));
            if !exists && !info.missing {
                library::set_missing(&conn, info.id, true)?;
                missing += 1;
                // A chave é a HQ e o momento em que o arquivo sumiu: se voltar e sumir de novo, é outro aviso.
                gone = gone.event(Event::new(format!("library:missing:{}:{started}", info.id)).item(library::comic_title(&conn, info.id).unwrap_or_default()));
                if missing == 1 {
                    gone = gone.comic(info.id);
                }
            } else if exists && info.missing {
                library::set_missing(&conn, info.id, false)?;
                restored += 1;
            }
        }
        if missing + restored > 0 {
            (self.emit)(EVENT_LIBRARY, json!({}));
        }
        if missing > 0 {
            crate::notifications::publish_with(self, &conn, &gone);
        }
        Ok((missing, restored))
    }
}
