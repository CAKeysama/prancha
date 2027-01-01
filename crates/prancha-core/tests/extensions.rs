//! Testes de integração das extensões. Os componentes são compilados de `extensions/`.

#[path = "common/http.rs"]
#[allow(dead_code)]
mod http;
#[allow(dead_code)]
mod common;
#[path = "common/repo.rs"]
#[allow(dead_code)]
mod repo;
#[path = "common/wasm.rs"]
mod wasm;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use http::{Reply, serve};
use prancha_core::core::Core;
use prancha_core::error::AppError;
use prancha_core::extensions::reading::{self, ReadState};
use prancha_core::extensions::{downloads, identity, install, sources, suggestions, suwayomi, updates};
use prancha_core::library;
use prancha_core::notifications;
use prancha_core::sync;
use prancha_core::extensions::net::{Access, Limits, Net, NetError, Request};
use prancha_core::extensions::repository::{self, CatalogQuery, MIHON_MESSAGE};
use prancha_core::extensions::runtime::{ContentRating, EngineLimits, Grant, Installed, SourceEngine};
use repo::TestRepo;
use serde_json::{Value, json};

#[test]
fn template_compiles_to_a_component_without_wasi_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    let engine = SourceEngine::new(Arc::new(Net::new(false)), dir.path().join("t.db")).unwrap();
    let sources = engine.list_sources(&wasm::component("prancha-extension-template")).unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].id, "exemplo");
    assert!(matches!(sources[0].rating, ContentRating::General));
}

// ---------------------------------------------------------------------------
// Source Engine
// ---------------------------------------------------------------------------

const FIXTURE: &str = "prancha-extension-test-fixture";

struct Sandbox {
    dir: tempfile::TempDir,
    engine: SourceEngine,
    conn: std::sync::Mutex<rusqlite::Connection>,
}

impl Sandbox {
    fn new(limits: EngineLimits) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("t.db");
        let conn = prancha_core::db::open(&db_path).unwrap();
        let engine = SourceEngine::with_limits(Arc::new(Net::new(true)), db_path, limits).unwrap();
        Sandbox { dir, engine, conn: conn.into() }
    }

    /// Registra a extensão de teste com as capacidades indicadas.
    fn install(&self, id: &str, grant: Grant) -> Installed {
        let wasm = wasm::component(FIXTURE);
        let sha256 = prancha_core::extensions::signing::sha256_hex(&wasm);
        let file = self.dir.path().join(format!("{id}.wasm"));
        std::fs::write(&file, &wasm).unwrap();
        self.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO installed_extensions (id, repository_id, repository_name, public_key, key_fingerprint, name, version, entry, file_name, sha256, installed_at, updated_at)
                 VALUES (?1, 'r', 'R', 'k', 'f', 'E', '1.0.0', '{}', 'e.wasm', ?2, 1, 1)",
                [id, sha256.as_str()],
            )
            .unwrap();
        Installed { id: id.to_string(), file, sha256, grant, bridged: false }
    }

    fn command(&self, extension: &Installed, query: &str) -> Result<String, AppError> {
        self.engine.search(extension, None, "livre", query, 1, &[]).map(|page| page.results.first().map(|r| r.title.clone()).unwrap_or_default())
    }
}

fn free() -> Grant {
    Grant::default()
}

fn network(hosts: &[&str]) -> Grant {
    Grant { network: true, storage: false, allowed_hosts: hosts.iter().map(|h| h.to_string()).collect() }
}

fn storage() -> Grant {
    Grant { network: false, storage: true, allowed_hosts: vec![] }
}

#[test]
fn a_valid_call_returns_data() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let extension = sandbox.install("e", free());
    assert_eq!(sandbox.command(&extension, "Aurora").unwrap(), "Aurora 1");
    let details = sandbox.engine.details(&extension, None, "livre", "obra").unwrap();
    assert_eq!(details.title, "Obra obra");
    assert_eq!(sandbox.engine.chapters(&extension, None, "livre", "obra").unwrap().len(), 3);
    assert_eq!(sandbox.engine.pages(&extension, None, "livre", "obra-1").unwrap().len(), 2);
}

#[test]
fn the_compiled_extension_is_kept_on_disk_and_reused() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let cache = sandbox.dir.path().join("compilados");
    let extension = sandbox.install("e", free());
    let first = SourceEngine::with_limits(Arc::new(Net::new(true)), sandbox.dir.path().join("t.db"), EngineLimits::default()).unwrap().with_compiled_cache(Some(cache.clone()));
    assert_eq!(first.search(&extension, None, "livre", "Aurora", 1, &[]).unwrap().results[0].title, "Aurora 1");
    let saved: Vec<_> = std::fs::read_dir(&cache).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(saved.len(), 1);
    assert!(saved[0].starts_with(&format!("{}-", extension.sha256)) && saved[0].ends_with(".cwasm"));

    // Outra abertura do app lê o compilado; um arquivo estragado só faz compilar de novo.
    let second = SourceEngine::with_limits(Arc::new(Net::new(true)), sandbox.dir.path().join("t.db"), EngineLimits::default()).unwrap().with_compiled_cache(Some(cache.clone()));
    assert_eq!(second.search(&extension, None, "livre", "Aurora", 1, &[]).unwrap().results[0].title, "Aurora 1");
    std::fs::write(cache.join(&saved[0]), b"estragado").unwrap();
    let third = SourceEngine::with_limits(Arc::new(Net::new(true)), sandbox.dir.path().join("t.db"), EngineLimits::default()).unwrap().with_compiled_cache(Some(cache.clone()));
    assert_eq!(third.search(&extension, None, "livre", "Aurora", 1, &[]).unwrap().results[0].title, "Aurora 1");

    third.forget(&extension.sha256);
    assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
}

#[test]
fn an_endless_loop_hits_the_time_limit() {
    let sandbox = Sandbox::new(EngineLimits { fuel: u64::MAX / 2, call_timeout: Duration::from_millis(300), ..Default::default() });
    let extension = sandbox.install("e", free());
    // A primeira chamada compila, o que em um build de teste leva segundos e não conta como execução.
    assert_eq!(sandbox.command(&extension, "ok").unwrap(), "ok 1");
    let started = Instant::now();
    assert_eq!(code(sandbox.command(&extension, "laco")), "extension_timeout");
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

#[test]
fn an_endless_loop_can_be_cancelled() {
    let sandbox = Sandbox::new(EngineLimits { fuel: u64::MAX / 2, call_timeout: Duration::from_secs(60), ..Default::default() });
    let extension = sandbox.install("e", free());
    // Sem isto, a compilação gasta o tempo e o cancelamento chega antes de o laço começar.
    assert_eq!(sandbox.command(&extension, "ok").unwrap(), "ok 1");
    let cancel: Arc<AtomicBool> = Arc::default();
    let flag = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let outcome = sandbox.engine.search(&extension, Some(&cancel), "livre", "laco", 1, &[]);
    assert_eq!(code(outcome.map(|_| ())), "extension_cancelled");
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

#[test]
fn too_much_processing_runs_out_of_fuel() {
    let sandbox = Sandbox::new(EngineLimits { fuel: 50_000_000, ..Default::default() });
    let extension = sandbox.install("e", free());
    assert_eq!(code(sandbox.command(&extension, "laco")), "extension_fuel");
}

#[test]
fn too_much_memory_is_refused() {
    let sandbox = Sandbox::new(EngineLimits { memory_bytes: 8 * 1024 * 1024, ..Default::default() });
    let extension = sandbox.install("e", free());
    assert_eq!(code(sandbox.command(&extension, "memoria")), "extension_memory");
}

#[test]
fn a_stack_overflow_and_a_panic_become_errors_and_the_engine_keeps_working() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let bad = sandbox.install("ruim", free());
    let good = sandbox.install("boa", free());
    assert_eq!(code(sandbox.command(&bad, "pilha")), "extension_crashed");
    assert_eq!(code(sandbox.command(&bad, "panico")), "extension_crashed");
    assert_eq!(sandbox.command(&good, "ok").unwrap(), "ok 1");
    assert_eq!(sandbox.command(&bad, "ok").unwrap(), "ok 1", "cada chamada usa uma instância nova");
}

#[test]
fn files_and_environment_do_not_exist_for_an_extension() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let secret = sandbox.dir.path().join("segredo.txt");
    std::fs::write(&secret, "segredo").unwrap();
    let extension = sandbox.install("e", free());
    assert_eq!(sandbox.command(&extension, &format!("arquivo:{}", secret.display())).unwrap(), "sem acesso");
    assert_eq!(sandbox.command(&extension, "arquivo:t.db").unwrap(), "sem acesso");
    assert_eq!(sandbox.command(&extension, "ambiente").unwrap(), "sem acesso");
}

#[test]
fn a_component_that_imports_wasi_does_not_load() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let component = wat::parse_str(r#"(component (import "wasi:filesystem/types@0.2.0" (instance)))"#).unwrap();
    assert_eq!(code(sandbox.engine.list_sources(&component)), "extension_load");
    assert_eq!(code(sandbox.engine.list_sources(b"nao e wasm")), "extension_load");
}

#[test]
fn the_network_requires_the_capability_and_an_authorized_host() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let server = serve(|_| Reply::ok("corpo"));
    let url = server.url("/a");

    let no_capability = sandbox.install("sem", free());
    let refused = sandbox.command(&no_capability, &format!("rede:{url}")).unwrap_err();
    assert_eq!(refused.code(), "source_network");
    assert!(refused.to_string().contains("Blocked"), "{refused}");

    let other_host = sandbox.install("outro", network(&["exemplo.com"]));
    assert!(sandbox.command(&other_host, &format!("rede:{url}")).unwrap_err().to_string().contains("Blocked"));
    assert!(server.seen().is_empty(), "nada chegou ao servidor");

    let authorized = sandbox.install("autorizada", network(&["127.0.0.1"]));
    assert_eq!(sandbox.command(&authorized, &format!("rede:{url}")).unwrap(), "200 5 bytes");
    assert_eq!(server.seen().len(), 1);
}

#[test]
fn a_redirect_cannot_leave_the_authorized_hosts() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let extension = sandbox.install("e", network(&["127.0.0.1"]));
    for target in ["http://169.254.169.254/latest/meta-data/", "http://10.0.0.1/", "https://exemplo.com/"] {
        let server = serve(move |_| Reply::redirect(target));
        let refused = sandbox.command(&extension, &format!("rede:{}", server.url("/a"))).unwrap_err();
        assert!(refused.to_string().contains("Blocked"), "{target}: {refused}");
    }
}

#[test]
fn an_extension_cannot_set_private_headers() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let server = serve(|_| Reply::ok("corpo"));
    let extension = sandbox.install("e", network(&["127.0.0.1"]));
    assert!(sandbox.command(&extension, &format!("cabecalho:{}", server.url("/a"))).unwrap_err().to_string().contains("Blocked"));
    assert!(server.seen().is_empty());
}

#[test]
fn a_response_that_is_too_large_does_not_reach_the_extension() {
    let sandbox = Sandbox::new(EngineLimits { response_bytes: 1024, ..Default::default() });
    let server = serve(|_| Reply::ok(vec![b'x'; 4096]).without_length());
    let extension = sandbox.install("e", network(&["127.0.0.1"]));
    assert!(sandbox.command(&extension, &format!("rede:{}", server.url("/a"))).unwrap_err().to_string().contains("TooLarge"));
}

#[test]
fn the_number_of_requests_per_call_is_limited() {
    let sandbox = Sandbox::new(EngineLimits { requests_per_call: 3, ..Default::default() });
    let server = serve(|_| Reply::ok("corpo"));
    let extension = sandbox.install("e", network(&["127.0.0.1"]));
    assert_eq!(sandbox.command(&extension, &format!("muitas:{}", server.url("/a"))).unwrap(), "3 e depois HttpError::TooManyRequests");
    assert_eq!(server.seen().len(), 3);
}

#[test]
fn storage_is_isolated_per_extension_and_limited() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let one = sandbox.install("um", storage());
    let two = sandbox.install("dois", storage());
    let none = sandbox.install("nenhum", free());

    assert_eq!(sandbox.command(&one, "guardar:chave=valor um").unwrap(), "guardou");
    assert_eq!(sandbox.command(&one, "ler:chave").unwrap(), "valor um", "sobrevive entre instâncias");
    assert_eq!(sandbox.command(&two, "ler:chave").unwrap(), "nada", "outra extensão não enxerga");
    assert_eq!(sandbox.command(&two, "guardar:chave=valor dois").unwrap(), "guardou");
    assert_eq!(sandbox.command(&one, "ler:chave").unwrap(), "valor um");

    assert_eq!(code(sandbox.command(&none, "guardar:chave=x")), "source_data", "sem a capacidade não grava");
    assert_eq!(sandbox.command(&none, "ler:chave").unwrap(), "nada");

    assert_eq!(sandbox.command(&one, "encher").unwrap(), "5 blocos", "o limite é de 1 MB");
    assert_eq!(sandbox.command(&two, "ler:chave").unwrap(), "valor dois");
    assert_eq!(sandbox.command(&two, "apagar:chave").unwrap(), "apagou");
    assert_eq!(sandbox.command(&two, "ler:chave").unwrap(), "nada");
    assert_eq!(sandbox.command(&one, "ler:chave").unwrap(), "valor um");
}

#[test]
fn a_slow_extension_does_not_block_another() {
    let sandbox = Arc::new(Sandbox::new(EngineLimits { fuel: u64::MAX / 2, call_timeout: Duration::from_secs(2), concurrent_calls: 3, concurrent_per_extension: 1, ..Default::default() }));
    let slow = sandbox.install("lenta", free());
    let quick = sandbox.install("rapida", free());
    // A primeira chamada compila, o que em um build de teste leva segundos.
    assert_eq!(sandbox.command(&quick, "ok").unwrap(), "ok 1");
    let running = {
        let (sandbox, slow) = (sandbox.clone(), slow.clone());
        std::thread::spawn(move || sandbox.command(&slow, "laco").map(|_| ()))
    };
    std::thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    assert_eq!(sandbox.command(&quick, "ok").unwrap(), "ok 1");
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    assert_eq!(code(running.join().unwrap()), "extension_timeout");
}

#[test]
fn calls_above_the_limit_wait_for_a_free_slot_and_can_give_up() {
    let sandbox = Arc::new(Sandbox::new(EngineLimits { fuel: u64::MAX / 2, call_timeout: Duration::from_millis(600), concurrent_calls: 1, concurrent_per_extension: 1, ..Default::default() }));
    let extension = sandbox.install("e", free());
    let running = {
        let (sandbox, extension) = (sandbox.clone(), extension.clone());
        std::thread::spawn(move || sandbox.command(&extension, "laco").map(|_| ()))
    };
    std::thread::sleep(Duration::from_millis(100));
    let cancel: Arc<AtomicBool> = Arc::new(AtomicBool::new(true));
    let outcome = sandbox.engine.search(&extension, Some(&cancel), "livre", "ok", 1, &[]);
    assert_eq!(code(outcome.map(|_| ())), "extension_cancelled", "cancelado enquanto espera");
    assert_eq!(sandbox.command(&extension, "ok").unwrap_or_else(|e| e.code().to_string()), "ok 1", "a vaga é liberada ao fim do prazo da outra");
    assert_eq!(code(running.join().unwrap()), "extension_timeout");
}

#[test]
fn source_errors_stay_separated_and_understandable() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let extension = sandbox.install("e", free());
    assert_eq!(code(sandbox.command(&extension, "erro-rede")), "source_network");
    assert_eq!(code(sandbox.command(&extension, "erro-fonte")), "source_failed");
    assert_eq!(code(sandbox.command(&extension, "erro-login")), "source_authentication");
    assert_eq!(code(sandbox.command(&extension, "erro-dados")), "source_data");
    assert_eq!(code(sandbox.command(&extension, "erro-nao-suportado")), "source_unsupported");
    assert_eq!(sandbox.command(&extension, "erro-fonte").unwrap_err().to_string(), "A fonte está em manutenção.");
    for text in ["erro-rede", "erro-login", "erro-dados", "erro-nao-suportado", "panico"] {
        let message = sandbox.command(&extension, text).unwrap_err().to_string();
        assert!(!message.contains("wasm") && !message.contains("backtrace") && !message.is_empty(), "{text}: {message}");
    }
}

#[test]
fn oversized_input_never_reaches_the_extension() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let extension = sandbox.install("e", free());
    assert_eq!(code(sandbox.command(&extension, &"x".repeat(600))), "extension_input");
    assert_eq!(code(sandbox.engine.details(&extension, None, "livre", &"x".repeat(2000)).map(|_| ())), "extension_input");
}

#[test]
fn a_changed_file_is_not_loaded() {
    let sandbox = Sandbox::new(EngineLimits::default());
    let extension = sandbox.install("e", free());
    std::fs::write(&extension.file, b"alterado").unwrap();
    assert_eq!(code(sandbox.command(&extension, "ok")), "extension_load");
}

// ---------------------------------------------------------------------------
// Rede
// ---------------------------------------------------------------------------

const LIMITS: Limits = Limits { max_bytes: 1024, timeout: Duration::from_secs(10) };

fn fetch(url: &str, access: Access) -> Result<prancha_core::extensions::net::Response, NetError> {
    Net::new(true).get(url, access, LIMITS, Request::default())
}

#[test]
fn a_public_request_returns_the_body_and_identifies_the_app() {
    let server = serve(|_| Reply::ok("olá").header("Content-Type", "text/plain").header("ETag", "\"v1\""));
    let response = fetch(&server.url("/a"), Access::Public).unwrap();
    assert_eq!((response.status, response.body.as_slice()), (200, "olá".as_bytes()));
    assert_eq!(response.etag.as_deref(), Some("\"v1\""));
    assert_eq!(response.content_type.as_deref(), Some("text/plain"));
    assert!(server.seen()[0].header("user-agent").unwrap().starts_with("Prancha/"));
}

#[test]
fn without_the_test_exception_the_local_server_is_not_contacted() {
    let server = serve(|_| Reply::ok("não deveria"));
    let outcome = Net::new(false).get(&server.url("/a"), Access::Public, LIMITS, Request::default());
    assert!(matches!(outcome, Err(NetError::Blocked(_))), "{outcome:?}");
    assert!(server.seen().is_empty());
}

#[test]
fn a_host_outside_the_list_is_refused_without_connecting() {
    let server = serve(|_| Reply::ok("não deveria"));
    let allowed = vec!["exemplo.com".to_string()];
    let outcome = fetch(&server.url("/a"), Access::Hosts(&allowed));
    assert!(matches!(outcome, Err(NetError::Blocked(_))), "{outcome:?}");
    assert!(server.seen().is_empty());
}

#[test]
fn redirects_to_blocked_addresses_are_not_followed() {
    for target in ["http://169.254.169.254/latest/meta-data/", "http://10.0.0.1/", "https://192.168.0.1/", "http://localhost:9/", "http://[::1]/", "file:///C:/Windows/win.ini", "http://exemplo.com/"] {
        let server = serve(move |_| Reply::redirect(target));
        let outcome = fetch(&server.url("/a"), Access::Public);
        assert!(matches!(outcome, Err(NetError::Blocked(_))), "{target}: {outcome:?}");
        assert_eq!(server.seen().len(), 1);
    }
}

#[test]
fn a_redirect_is_checked_against_the_extension_hosts() {
    let allowed = vec!["127.0.0.1".to_string()];
    let server = serve(|_| Reply::redirect("https://cdn.exemplo.com/a"));
    let outcome = fetch(&server.url("/a"), Access::Hosts(&allowed));
    assert!(matches!(outcome, Err(NetError::Blocked(why)) if why.contains("cdn.exemplo.com")));
}

#[test]
fn a_valid_redirect_is_followed_up_to_the_limit() {
    let server = serve(|seen| match seen.path.as_str() {
        "/fim" => Reply::ok("chegou"),
        "/1" => Reply::redirect("/2"),
        "/2" => Reply::redirect("/3"),
        "/3" => Reply::redirect("/fim"),
        _ => Reply::redirect("/sem-fim"),
    });
    let response = fetch(&server.url("/1"), Access::Public).unwrap();
    assert_eq!(response.body, b"chegou");
    assert!(response.url.ends_with("/fim"), "{}", response.url);

    let endless = fetch(&server.url("/sem-fim"), Access::Public);
    assert!(matches!(endless, Err(NetError::Blocked(_))), "{endless:?}");
}

#[test]
fn a_response_over_the_limit_is_refused_even_when_the_size_is_not_declared() {
    let big = vec![b'x'; LIMITS.max_bytes as usize + 1];
    let exact = vec![b'x'; LIMITS.max_bytes as usize];
    let server = serve(move |seen| match seen.path.as_str() {
        "/declarado" => Reply::ok(big.clone()),
        "/sem-tamanho" => Reply::ok(big.clone()).without_length(),
        _ => Reply::ok(exact.clone()).without_length(),
    });
    assert_eq!(fetch(&server.url("/declarado"), Access::Public).unwrap_err(), NetError::TooLarge);
    assert_eq!(fetch(&server.url("/sem-tamanho"), Access::Public).unwrap_err(), NetError::TooLarge);
    assert_eq!(fetch(&server.url("/no-limite"), Access::Public).unwrap().body.len(), LIMITS.max_bytes as usize);
}

#[test]
fn a_slow_server_hits_the_time_limit() {
    let server = serve(|_| Reply::ok("tarde").after(Duration::from_secs(5)));
    let started = Instant::now();
    let outcome = Net::new(true).get(&server.url("/a"), Access::Public, Limits { max_bytes: 1024, timeout: Duration::from_millis(200) }, Request::default());
    assert_eq!(outcome.unwrap_err(), NetError::Timeout);
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
}

#[test]
fn a_request_can_be_cancelled_while_it_waits() {
    let server = serve(|_| Reply::ok("tarde").after(Duration::from_secs(5)));
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        flag.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let outcome = Net::new(true).get(&server.url("/a"), Access::Public, LIMITS, Request { cancel: Some(&cancel), ..Default::default() });
    assert_eq!(outcome.unwrap_err(), NetError::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
}

#[test]
fn unexpected_content_types_are_refused_when_asked() {
    let server = serve(|_| Reply::ok("MZ").header("Content-Type", "application/x-msdownload"));
    let checked = Net::new(true).get(&server.url("/a"), Access::Public, LIMITS, Request { check_content_type: true, ..Default::default() });
    assert!(matches!(checked, Err(NetError::Blocked(_))), "{checked:?}");
    assert!(fetch(&server.url("/a"), Access::Public).is_ok());
}

#[test]
fn an_etag_turns_into_a_conditional_request() {
    let server = serve(|seen| if seen.header("if-none-match") == Some("\"v1\"") { Reply::status(304) } else { Reply::ok("corpo") });
    let response = Net::new(true).get(&server.url("/a"), Access::Public, LIMITS, Request { etag: Some("\"v1\""), ..Default::default() }).unwrap();
    assert_eq!(response.status, 304);
    assert!(response.body.is_empty());
}

#[test]
fn an_extension_can_only_set_the_allowed_headers() {
    let server = serve(|_| Reply::ok("ok"));
    let good = vec![("Referer".to_string(), "https://exemplo.com/".to_string()), ("accept".to_string(), "image/*".to_string())];
    Net::new(true).get(&server.url("/a"), Access::Public, LIMITS, Request { headers: &good, ..Default::default() }).unwrap();
    assert_eq!(server.seen()[0].header("referer"), Some("https://exemplo.com/"));

    for name in ["Cookie", "Authorization", "Host", "User-Agent", "Forwarded"] {
        let bad = vec![(name.to_string(), "x".to_string())];
        let outcome = Net::new(true).get(&server.url("/b"), Access::Public, LIMITS, Request { headers: &bad, ..Default::default() });
        assert!(matches!(outcome, Err(NetError::Blocked(_))), "{name}: {outcome:?}");
    }
    assert_eq!(server.seen().len(), 1);
}

// ---------------------------------------------------------------------------
// Repositórios
// ---------------------------------------------------------------------------

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

fn core() -> (tempfile::TempDir, Core) {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    core.net = Arc::new(Net::new(true));
    (dir, core)
}

fn code<T: std::fmt::Debug>(outcome: Result<T, AppError>) -> &'static str {
    outcome.unwrap_err().code()
}

fn catalog_ids(core: &Core) -> Vec<String> {
    repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap().into_iter().map(|item| item.entry.id).collect()
}

/// Repositório com uma extensão, já na lista do Prancha.
fn added_repo(core: &Core, id: &str, seed: u8) -> TestRepo {
    let repo = TestRepo::new(id, seed);
    repo.publish(&[repo.entry(&format!("{id}.fonte"), "1.0.0", b"pacote")]);
    repository::add(core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    repo
}

#[test]
fn a_preview_shows_what_the_person_reviews_and_saves_nothing() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish(&[repo.entry("com.exemplo.a", "1.0.0", b"a"), repo.entry("com.exemplo.b", "1.0.0", b"b")]);
    let preview = repository::preview(&core, &repo.manifest_url()).unwrap();
    assert_eq!(preview.id, "com.exemplo.repo");
    assert_eq!(preview.fingerprint, repo.fingerprint());
    assert_eq!(preview.extension_count, 2);
    assert_eq!(preview.website.as_deref(), Some("https://exemplo.com"));
    assert!(!preview.already_added);
    assert!(repository::list(&core.db()).unwrap().is_empty());
}

#[test]
fn a_base_address_resolves_to_the_manifest() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish(&[]);
    assert_eq!(repository::preview(&core, &repo.server.base).unwrap().url, repo.manifest_url());
    assert_eq!(repository::preview(&core, &format!("{}/", repo.server.base)).unwrap().url, repo.manifest_url());
}

#[test]
fn adding_pins_the_reviewed_key_and_stores_the_catalog() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish(&[repo.entry("com.exemplo.a", "1.0.0", b"a")]);
    let info = repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    assert_eq!((info.status.as_str(), info.extension_count, info.enabled), ("ok", 1, true));
    assert_eq!(info.fingerprint, repo.fingerprint());
    assert!(info.last_success_at.is_some());
    assert_eq!(catalog_ids(&core), ["com.exemplo.a"]);
    assert_eq!(code(repository::add(&core, &repo.manifest_url(), &repo.fingerprint())), "repo_exists");
    assert!(repository::preview(&core, &repo.manifest_url()).unwrap().already_added);
}

#[test]
fn a_key_other_than_the_reviewed_one_is_not_pinned() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish(&[]);
    assert_eq!(code(repository::add(&core, &repo.manifest_url(), &"0".repeat(64))), "repo_fingerprint");
    assert!(repository::list(&core.db()).unwrap().is_empty());
}

#[test]
fn invalid_addresses_are_refused() {
    let (_dir, core) = core();
    for address in ["", "não é um endereço", "https://"] {
        assert_eq!(code(repository::preview(&core, address)), "repo_address", "{address}");
    }
    for address in ["http://exemplo.com/prancha-repo.json", "https://192.168.0.1/prancha-repo.json", "https://localhost/prancha-repo.json", "ftp://exemplo.com/a.json"] {
        assert_eq!(code(repository::preview(&core, address)), "repo_blocked", "{address}");
    }
}

#[test]
fn a_missing_or_malformed_manifest_is_explained() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_missing");
    assert_eq!(code(repository::preview(&core, &repo.server.base)), "repo_missing");

    repo.put("/prancha-repo.json", "<html>não é JSON</html>");
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_invalid");

    for broken in [json!({ "name": "sem versão" }), json!({ "schemaVersion": 1, "name": "incompleto" })] {
        repo.put("/prancha-repo.json", broken.to_string());
        assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_invalid", "{broken}");
    }
    let mut bad_key = repo.manifest();
    bad_key["publicKey"] = json!("AAAA");
    repo.put("/prancha-repo.json", bad_key.to_string());
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_invalid");
    let mut local_index = repo.manifest();
    local_index["indexUrl"] = json!("https://10.0.0.1/prancha-index.json");
    repo.put("/prancha-repo.json", local_index.to_string());
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_invalid");
}

#[test]
fn a_newer_format_is_reported_as_incompatible() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish(&[]);
    let mut manifest = repo.manifest();
    manifest["schemaVersion"] = json!(2);
    repo.put("/prancha-repo.json", manifest.to_string());
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_incompatible");

    repo.put("/prancha-repo.json", repo.manifest().to_string());
    repo.put_index(json!({ "schemaVersion": 2, "repositoryId": repo.id, "generatedAt": "2026-01-01T00:00:00Z", "extensions": [] }).to_string().into_bytes());
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_incompatible");
}

// Com a internet de verdade: prova TLS, DNS e o formato atual do Keiyoushi. Rode com `cargo test --test extensions -- --ignored`.
#[test]
#[ignore = "depende da internet"]
fn a_public_https_address_is_really_fetched() {
    let (_dir, core) = core();
    let preview = repository::preview(&core, "https://raw.githubusercontent.com/keiyoushi/extensions/repo").unwrap();
    assert_eq!(preview.name, "Keiyoushi");
    assert!(preview.external);
    assert!(preview.extension_count > 100, "{}", preview.extension_count);
}

// O caminho inteiro com o link de verdade: baixa o Suwayomi (uns 340 MB na primeira vez, depois fica na pasta) e fala com o site da fonte.
#[test]
#[ignore = "depende da internet e baixa o Suwayomi"]
fn a_real_keiyoushi_extension_goes_from_the_link_to_an_image() {
    let dir = std::env::temp_dir().join("prancha-suwayomi-real");
    std::fs::create_dir_all(&dir).unwrap();
    for file in ["prancha.db", "prancha.db-wal", "prancha.db-shm"] {
        let _ = std::fs::remove_file(dir.join(file));
    }
    let core = Core::init(dir, Arc::new(|_, _| {})).unwrap();

    let preview = repository::preview(&core, "https://raw.githubusercontent.com/keiyoushi/extensions/repo").unwrap();
    let added = repository::add(&core, &preview.url, &preview.fingerprint).unwrap();
    let extension = install::install(&core, &added.id, "eu.kanade.tachiyomi.extension.all.webtoons").unwrap();
    let source = extension.sources.iter().find(|s| s.language == "en").unwrap();

    let popular = sources::popular(&core, &extension.id, &source.id, 1, None, None).unwrap();
    assert!(!popular.results.is_empty());
    assert!(sources::cover(&core, popular.results[0].id).unwrap().is_some());
    assert!(!sources::search(&core, &extension.id, &source.id, "love", 1, None, None).unwrap().results.is_empty());

    let series = sources::open_series(&core, popular.results[0].id, None).unwrap();
    assert_eq!(series.source_error, None);
    let pages = suwayomi::pages(&core, &series.series.remote_id, &series.chapters[0].remote_id, None).unwrap();
    let image = suwayomi::image(&core, &pages[0].url, Limits { max_bytes: 32 * 1024 * 1024, timeout: Duration::from_secs(60) }, None).unwrap();
    assert!(image.is_success());
    assert!(image.body.len() > 1000, "{}", image.body.len());

    install::remove(&core, &extension.id).unwrap();
    assert!(install::list(&core.db()).unwrap().is_empty());
}

const MIHON_KEY: &str = "9add655a78e96c4ec7a53ef89dccb557cb5d767489fac5e785d671a5a75d4da2";

fn mihon_extension(id: &str, warning: &str) -> Value {
    json!({
        "name": id,
        "packageName": format!("eu.kanade.tachiyomi.extension.all.{id}"),
        "resources": { "apkUrl": "https://exemplo.com/x.apk", "iconUrl": "https://exemplo.com/x.png", "jarUrl": "https://exemplo.com/x.jar" },
        "extensionLib": "1.6",
        "versionCode": "106003",
        "versionName": "1.6.3",
        "contentWarning": warning,
        "sources": [{ "id": "2522335540328470744", "name": id, "language": "pt-BR", "homeUrl": "https://exemplo.com" }],
    })
}

/// Publica a loja com esta chave nos três arquivos que o Keiyoushi mantinha até 16/12/2026: o `repo.json` legado (que aponta,
/// em `index_v2`, para o `index.pb` da mesma pasta), o `index.pb` e o `index.json`. Aqui o `index.pb` é o JSON da loja em gzip,
/// que o Mihon também aceita: ele decide o formato pelo primeiro byte depois de descomprimir.
fn put_mihon_key(repo: &TestRepo, fingerprint: &str) {
    repo.put("/repo.json", json!({ "index_v2": repo.server.url("/index.pb"), "meta": { "name": "Keiyoushi", "website": "https://keiyoushi.github.io", "signingKeyFingerprint": fingerprint } }).to_string());
    let extensions = [mihon_extension("segura", "CONTENT_WARNING_SAFE"), mihon_extension("mista", "CONTENT_WARNING_MIXED"), mihon_extension("adulta", "CONTENT_WARNING_NSFW"), json!({ "name": "quebrada" })];
    let store = json!({ "name": "Keiyoushi", "signingKey": fingerprint, "contact": { "website": "https://keiyoushi.github.io" }, "extensionList": { "extensions": extensions } }).to_string();
    repo.put("/index.pb", mihon_store::gzip(store.as_bytes()));
    repo.put("/index.json", store);
}

/// No formato do Keiyoushi: a loja e o `repo.json` legado, com uma extensão de cada classificação.
fn mihon_repo() -> TestRepo {
    let repo = TestRepo::new("mihon", 1);
    put_mihon_key(&repo, MIHON_KEY);
    repo
}

#[test]
fn a_mihon_repository_lists_every_valid_extension() {
    let (_dir, core) = core();
    let repo = mihon_repo();
    let preview = repository::preview(&core, &repo.server.base).unwrap();
    assert!(preview.external);
    assert_eq!((preview.name.as_str(), preview.fingerprint.as_str(), preview.extension_count), ("Keiyoushi", MIHON_KEY, 3));
    assert_eq!(preview.website.as_deref(), Some("https://keiyoushi.github.io"));

    // Os endereços que aparecem por aí levam à mesma loja, o `index.pb` (o `repo.json` legado aponta para ela).
    for path in ["/repo.json", "/index.pb", "/index.min.json", "/"] {
        let same = repository::preview(&core, &repo.server.url(path)).unwrap();
        assert_eq!((same.url.as_str(), same.id.as_str()), (repo.server.url("/index.pb").as_str(), preview.id.as_str()), "{path}");
    }

    let added = repository::add(&core, &preview.url, MIHON_KEY).unwrap();
    assert_eq!((added.status.as_str(), added.extension_count, added.fingerprint.as_str()), ("ok", 3, MIHON_KEY));
    let items = repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap();
    let ids: Vec<_> = items.iter().map(|i| i.entry.id.as_str()).collect();
    assert_eq!(ids, ["eu.kanade.tachiyomi.extension.all.adulta", "eu.kanade.tachiyomi.extension.all.mista", "eu.kanade.tachiyomi.extension.all.segura"], "a quebrada fica de fora");
    assert!(items.iter().all(|i| i.entry.runtime == suwayomi::RUNTIME && i.incompatible.is_none()));
    assert_eq!(repository::catalog_languages(&core.db()).unwrap(), ["pt-BR"]);

    assert_eq!(repository::sync(&core, &added.id).unwrap().status, "ok");
    assert_eq!(code(repository::add(&core, &preview.url, MIHON_KEY)), "repo_exists");
}

#[test]
fn a_mihon_key_change_stops_everything_until_the_person_confirms() {
    let (_dir, core) = core();
    let repo = mihon_repo();
    let added = repository::add(&core, &repo.server.base, MIHON_KEY).unwrap();

    let other = "b".repeat(64);
    put_mihon_key(&repo, &other);
    assert_eq!(code(repository::sync(&core, &added.id)), "repo_key_changed");
    let info = repository::get(&core.db(), &added.id).unwrap();
    assert_eq!((info.status.as_str(), info.fingerprint.as_str()), ("key_changed", MIHON_KEY));
    assert_eq!(info.pending_fingerprint.as_deref(), Some(other.as_str()));

    // Recusada antes de baixar o componente: `core` nem tem o Suwayomi.
    assert_eq!(code(install::install(&core, &added.id, "eu.kanade.tachiyomi.extension.all.segura")), "extension_provenance");

    let accepted = repository::accept_key(&core, &added.id, &other).unwrap();
    assert_eq!((accepted.status.as_str(), accepted.fingerprint.as_str()), ("ok", other.as_str()));
}

#[test]
fn a_component_only_counts_with_the_expected_content() {
    let server = serve(|seen| if seen.path == "/falta" { Reply::status(404) } else { Reply::ok(vec![7u8; 100]) });
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pacote");
    let right = prancha_core::extensions::signing::sha256_hex(&[7u8; 100]);
    let fetch = |path: &str, sha256: &str, size: u64| suwayomi::fetch_package(&server.url(path), &file, sha256, size, |_| {});

    fetch("/p", &right, 100).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), vec![7u8; 100]);
    assert_eq!(code(fetch("/p", &"0".repeat(64), 100)), "component_hash");
    assert_eq!(code(fetch("/p", &right, 99)), "component_download");
    assert_eq!(code(fetch("/falta", &right, 100)), "component_download");
}

/// O provedor de TLS é global, então só um processo novo mostra o caso de quem abre o app com o componente já baixado.
#[test]
fn starting_the_component_does_not_depend_on_earlier_network_use() {
    const FRESH: &str = "PRANCHA_TEST_FRESH_PROCESS";
    if std::env::var_os(FRESH).is_none() {
        let name = "starting_the_component_does_not_depend_on_earlier_network_use";
        let run = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--nocapture"]).env(FRESH, "1").output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stdout));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let core = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    let component = dir.path().join("suwayomi").join(suwayomi::VERSION);
    for file in [suwayomi::JAVA, "bin/Suwayomi-Server.jar"] {
        std::fs::create_dir_all(component.join(file).parent().unwrap()).unwrap();
        std::fs::write(component.join(file), b"falso").unwrap();
    }
    // O arquivo falso não é um programa: o que importa é virar um erro, e não um pânico.
    assert!(suwayomi::browse(&core, "1", suwayomi::Browse::Popular, 1, None).is_err());
}

#[test]
fn mihon_repositories_get_the_exact_message() {
    let (_dir, core) = core();
    // `repo.json` antigo, sem loja v2 (`index_v2`) e sem chave válida.
    let mihon_repo = json!({ "meta": { "name": "Exemplo", "website": "https://exemplo.com", "signingKeyFingerprint": "abc" } });
    let mihon_index = json!([{ "name": "X", "pkg": "eu.kanade.tachiyomi.extension.all.x", "apk": "x.apk", "lang": "all", "code": 1, "version": "1.4.1", "nsfw": 0, "sources": [] }]);

    // Quem não tem o formato do Keiyoushi, com chave e `index.json`, continua sem suporte.
    let check = |address: &str| {
        let error = repository::preview(&core, address).unwrap_err();
        assert_eq!((error.code(), error.to_string().as_str()), ("repo_mihon", MIHON_MESSAGE), "{address}");
    };
    // Pelo nome do arquivo, sem consultar a rede.
    check("https://exemplo.com/apk/tachiyomi-all.x-v1.4.1.apk");

    let repo = TestRepo::new("mihon", 1);
    repo.put("/repo.json", mihon_repo.to_string());
    check(&repo.server.url("/repo.json"));
    check(&repo.server.url("/index.min.json"));
    check(&repo.server.base);

    let only_index = TestRepo::new("mihon", 1);
    only_index.put("/index.min.json", mihon_index.to_string());
    only_index.put("/outro.json", mihon_index.to_string());
    check(&only_index.server.url("/outro.json"));
    check(&only_index.server.base);

    // Uma loja v2 sem chave válida também não serve.
    let bad_store = TestRepo::new("mihon", 1);
    bad_store.put("/index.pb", json!({ "name": "Exemplo", "signingKey": "abc", "extensionList": { "extensions": [] } }).to_string());
    bad_store.put("/repo.json", json!({ "index_v2": bad_store.server.url("/index.pb"), "meta": { "name": "Exemplo", "signingKeyFingerprint": "abc" } }).to_string());
    check(&bad_store.server.url("/index.pb"));
    check(&bad_store.server.url("/repo.json"));
    check(&bad_store.server.base);
}

#[test]
fn a_wrong_index_signature_is_refused_and_keeps_the_catalog() {
    let (_dir, core) = core();
    let repo = added_repo(&core, "com.exemplo.repo", 1);

    repo.publish(&[repo.entry("com.exemplo.novo", "1.0.0", b"novo")]);
    repo.put("/prancha-index.json.sig", "AAAA");
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_signature");
    let info = repository::get(&core.db(), &repo.id).unwrap();
    assert_eq!(info.status, "error");
    assert!(info.last_error.is_some());
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);

    repo.remove("/prancha-index.json.sig");
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_signature");
    assert_eq!(code(repository::preview(&core, &repo.manifest_url())), "repo_signature");
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);
}

#[test]
fn an_index_signed_with_another_key_is_refused() {
    let (_dir, core) = core();
    let repo = added_repo(&core, "com.exemplo.repo", 1);
    let manifest = repo.manifest();
    repo.change_key(2);
    repo.publish(&[]);
    // O manifesto continua anunciando a chave antiga, mas o índice foi assinado com outra.
    repo.put("/prancha-repo.json", manifest.to_string());
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_signature");
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);
}

#[test]
fn a_key_change_stops_the_sync_until_the_person_confirms() {
    let (_dir, core) = core();
    let repo = added_repo(&core, "com.exemplo.repo", 1);
    let old = repo.fingerprint();
    repo.change_key(2);
    repo.publish(&[repo.entry("com.exemplo.novo", "1.0.0", b"novo")]);

    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_key_changed");
    let info = repository::get(&core.db(), &repo.id).unwrap();
    assert_eq!(info.status, "key_changed");
    assert_eq!(info.fingerprint, old, "a chave fixada não muda sozinha");
    assert_eq!(info.pending_fingerprint.as_deref(), Some(repo.fingerprint().as_str()));
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"], "o último catálogo é mantido");

    assert_eq!(code(repository::accept_key(&core, &repo.id, &old)), "repo_fingerprint");
    assert_eq!(repository::get(&core.db(), &repo.id).unwrap().fingerprint, old);

    let accepted = repository::accept_key(&core, &repo.id, &repo.fingerprint()).unwrap();
    assert_eq!(accepted.status, "ok");
    assert_eq!(accepted.fingerprint, repo.fingerprint());
    assert_eq!(accepted.pending_fingerprint, None);
    assert_eq!(catalog_ids(&core), ["com.exemplo.novo"]);
}

#[test]
fn an_older_index_is_refused() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish_dated(&[repo.entry("com.exemplo.atual", "2.0.0", b"novo")], "2026-06-01T00:00:00Z");
    repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();

    repo.publish_dated(&[repo.entry("com.exemplo.antigo", "1.0.0", b"velho")], "2026-05-01T00:00:00Z");
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_stale");
    assert_eq!(catalog_ids(&core), ["com.exemplo.atual"]);

    repo.publish_dated(&[repo.entry("com.exemplo.depois", "1.0.0", b"depois")], "2026-07-01T00:00:00Z");
    repository::sync(&core, &repo.id).unwrap();
    assert_eq!(catalog_ids(&core), ["com.exemplo.depois"]);
}

#[test]
fn a_signed_index_with_a_bad_entry_is_refused_whole() {
    let (_dir, core) = core();
    let repo = added_repo(&core, "com.exemplo.repo", 1);
    let good = repo.entry("com.exemplo.boa", "1.0.0", b"boa");
    let with = |field: &str, value: Value| {
        let mut entry = good.clone();
        entry[field] = value;
        entry
    };
    let bad_capabilities = json!({ "network": true, "storage": false, "authentication": false, "allowedHosts": ["*"] });
    let no_hosts = json!({ "network": true, "storage": false, "authentication": false, "allowedHosts": [] });
    let hosts_without_network = json!({ "network": false, "storage": false, "authentication": false, "allowedHosts": ["exemplo.com"] });
    for bad in [
        with("capabilities", hosts_without_network),
        with("runtime", json!("x".repeat(41))),
        with("apiVersion", json!("1".repeat(21))),
        with("supportedKinds", json!(["x".repeat(41)])),
        with("id", json!("Identificador Ruim")),
        with("version", json!("um")),
        with("sha256", json!("abc")),
        with("artifactUrl", json!("http://10.0.0.1/a.wasm")),
        with("signatureUrl", json!("https://169.254.169.254/a.sig")),
        with("size", json!(0)),
        with("size", json!(1u64 << 40)),
        with("contentRating", json!("liberado")),
        with("icon", json!("data:image/svg+xml;base64,AAAA")),
        with("sources", json!([])),
        with("capabilities", bad_capabilities),
        with("capabilities", no_hosts),
    ] {
        repo.publish(&[good.clone(), bad.clone()]);
        assert_eq!(code(repository::sync(&core, &repo.id)), "repo_invalid", "{bad}");
        assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);
    }
    repo.publish(&[good.clone(), good.clone()]);
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_invalid");

    repo.put_index(b"isto nao e json".to_vec());
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_invalid");
    repo.put_index(json!({ "schemaVersion": 1, "repositoryId": "outro.repo", "generatedAt": "2027-01-01T00:00:00Z", "extensions": [] }).to_string().into_bytes());
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_invalid");
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);

    repo.publish(&[good]);
    assert_eq!(repository::sync(&core, &repo.id).unwrap().status, "ok");
}

#[test]
fn a_network_failure_is_recorded_and_keeps_the_catalog() {
    let (_dir, core) = core();
    let repo = added_repo(&core, "com.exemplo.repo", 1);
    // Um endereço que ninguém escuta: a porta foi liberada logo depois de reservada.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    core.db().execute("UPDATE source_repositories SET url = ?1 WHERE id = ?2", [format!("http://{free}/prancha-repo.json"), repo.id.clone()]).unwrap();
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_network");
    let info = repository::get(&core.db(), &repo.id).unwrap();
    assert_eq!(info.status, "error");
    assert!(info.last_success_at.is_some());
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);
}

#[test]
fn one_failing_repository_does_not_stop_the_others() {
    let (_dir, core) = core();
    let good = added_repo(&core, "com.exemplo.bom", 1);
    let bad = added_repo(&core, "com.exemplo.ruim", 2);
    let off = added_repo(&core, "com.exemplo.desligado", 3);
    repository::set_enabled(&core.db(), &off.id, false).unwrap();
    let off_requests = off.server.seen().len();

    good.publish(&[good.entry("com.exemplo.bom.nova", "1.0.0", b"nova")]);
    bad.put("/prancha-repo.json", "quebrado");

    let result = repository::sync_all(&core).unwrap();
    let status = |id: &str| result.iter().find(|r| r.id == id).unwrap().status.clone();
    assert_eq!(status(&good.id), "ok");
    assert_eq!(status(&bad.id), "error");
    assert_eq!(catalog_ids(&core), ["com.exemplo.bom.nova", "com.exemplo.ruim.fonte"], "o desligado não aparece");
    assert_eq!(off.server.seen().len(), off_requests, "o desligado não é consultado");
}

#[test]
fn an_unchanged_index_is_not_downloaded_again() {
    let (_dir, core) = core();
    let repo = added_repo(&core, "com.exemplo.repo", 1);
    let requests = repo.server.seen().len();
    let before = repository::get(&core.db(), &repo.id).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let after = repository::sync(&core, &repo.id).unwrap();
    assert!(after.last_sync_at > before.last_sync_at);
    let seen = repo.server.seen();
    let index = seen[requests..].iter().find(|s| s.path == "/prancha-index.json").unwrap();
    assert!(index.header("if-none-match").is_some());
    assert!(!seen[requests..].iter().any(|s| s.path == "/prancha-index.json.sig"), "304 não pede a assinatura");
    assert_eq!(catalog_ids(&core), ["com.exemplo.repo.fonte"]);
}

#[test]
fn the_catalog_lists_adult_extensions_and_marks_incompatible_ones() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    let mut adult = repo.entry("com.exemplo.adulta", "1.0.0", b"a");
    adult["contentRating"] = json!("adult");
    let mut newer_api = repo.entry("com.exemplo.api", "1.0.0", b"b");
    newer_api["apiVersion"] = json!("2");
    let mut apk = repo.entry("com.exemplo.apk", "1.0.0", b"c");
    apk["runtime"] = json!("apk");
    let mut future = repo.entry("com.exemplo.futura", "1.0.0", b"d");
    future["minAppVersion"] = json!("99.0.0");
    let mut english = repo.entry("com.exemplo.ingles", "1.0.0", b"e");
    english["languages"] = json!(["en"]);
    english["name"] = json!("Aurora");
    repo.publish(&[adult, newer_api, apk, future, english]);
    let preview = repository::preview(&core, &repo.manifest_url()).unwrap();
    assert_eq!(preview.extension_count, 5, "a adulta conta como as outras");
    repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();

    let items = repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap();
    let ids: Vec<_> = items.iter().map(|i| i.entry.id.as_str()).collect();
    assert_eq!(ids, ["com.exemplo.ingles", "com.exemplo.adulta", "com.exemplo.api", "com.exemplo.apk", "com.exemplo.futura"]);
    assert!(items.iter().find(|i| i.entry.id == "com.exemplo.adulta").unwrap().incompatible.is_none());
    let reason = |id: &str| items.iter().find(|i| i.entry.id == id).unwrap().incompatible.clone();
    assert!(reason("com.exemplo.ingles").is_none());
    assert!(reason("com.exemplo.api").is_some());
    assert!(reason("com.exemplo.apk").is_some());
    assert!(reason("com.exemplo.futura").is_some());

    let search = |query: CatalogQuery| repository::catalog(&core.db(), &query, APP_VERSION).unwrap().len();
    assert_eq!(search(CatalogQuery { text: Some("auro".into()), ..Default::default() }), 1);
    assert_eq!(search(CatalogQuery { text: Some("%".into()), ..Default::default() }), 0, "curinga é texto comum");
    assert_eq!(search(CatalogQuery { language: Some("en".into()), ..Default::default() }), 1);
    assert_eq!(search(CatalogQuery { language: Some("pt-BR".into()), ..Default::default() }), 4);
    assert_eq!(search(CatalogQuery { limit: Some(2), ..Default::default() }), 2);
    assert_eq!(search(CatalogQuery { limit: Some(2), offset: Some(4), ..Default::default() }), 1);
    assert_eq!(repository::catalog_languages(&core.db()).unwrap(), ["en", "pt-BR"]);
}

// ---------------------------------------------------------------------------
// Instalação
// ---------------------------------------------------------------------------

const EXT: &str = "com.exemplo.ext";

/// As fontes que a extensão de teste declara, como o índice precisa prometer.
fn fixture_sources() -> Value {
    json!([
        { "id": "livre", "name": "Fonte livre", "language": "pt-BR", "contentRating": "general" },
        { "id": "sem-classificacao", "name": "Fonte sem-classificacao", "language": "pt-BR", "contentRating": "unknown" },
        { "id": "adulta", "name": "Fonte adulta", "language": "pt-BR", "contentRating": "adult" }
    ])
}

fn fixture_entry(repo: &TestRepo, version: &str) -> Value {
    let mut entry = repo.entry(EXT, version, &wasm::component(FIXTURE));
    entry["sources"] = fixture_sources();
    entry
}

fn repo_with_fixture(core: &Core) -> TestRepo {
    let repo = TestRepo::new("com.exemplo.repo", 1);
    repo.publish(&[fixture_entry(&repo, "1.0.0")]);
    repository::add(core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    repo
}

fn packages(core: &Core) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(core.paths.data_dir.join("extensions")) else { return vec![] };
    entries.map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect()
}

#[test]
fn a_valid_extension_installs_and_runs() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    let installed = install::install(&core, &repo.id, EXT).unwrap();
    assert_eq!(installed.version, "1.0.0");
    assert_eq!(installed.repository_id, repo.id);
    assert_eq!(installed.fingerprint, repo.fingerprint());
    assert!(installed.enabled);
    let ids: Vec<_> = installed.sources.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["adulta", "livre", "sem-classificacao"]);
    assert_eq!(packages(&core).len(), 1);

    let runnable = install::runnable(&core, EXT).unwrap();
    let page = core.engine().unwrap().search(&runnable, None, "livre", "oi", 1, &[]).unwrap();
    assert_eq!(page.results[0].title, "oi 1");

    assert_eq!(code(install::install(&core, &repo.id, EXT)), "extension_installed");
    let items = repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap();
    assert_eq!((items[0].installed_version.as_deref(), items[0].installed_here, items[0].update_available), (Some("1.0.0"), true, false));
}

#[test]
fn a_package_that_fails_any_check_is_not_installed() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    let good = fixture_entry(&repo, "1.0.0");
    repo.publish(&[]);
    repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();

    let attempt = |entry: Value| {
        repo.publish(&[entry]);
        repository::sync(&core, &repo.id).unwrap();
        let outcome = code(install::install(&core, &repo.id, EXT));
        assert!(install::list(&core.db()).unwrap().is_empty());
        assert!(packages(&core).is_empty(), "nada fica em disco");
        outcome
    };

    let mut wrong_hash = good.clone();
    wrong_hash["sha256"] = json!("0".repeat(64));
    assert_eq!(attempt(wrong_hash), "extension_hash");

    let mut wrong_size = good.clone();
    wrong_size["size"] = json!(good["size"].as_u64().unwrap() - 1);
    assert_eq!(attempt(wrong_size), "extension_size");
    let mut wrong_size = good.clone();
    wrong_size["size"] = json!(good["size"].as_u64().unwrap() + 1);
    assert_eq!(attempt(wrong_size), "extension_size");

    let mut newer_app = good.clone();
    newer_app["minAppVersion"] = json!("99.0.0");
    assert_eq!(attempt(newer_app), "extension_incompatible");

    let mut older_app = good.clone();
    older_app["maxAppVersion"] = json!("0.1.0");
    assert_eq!(attempt(older_app), "extension_incompatible");

    let mut runtime = good.clone();
    runtime["runtime"] = json!("apk");
    assert_eq!(attempt(runtime), "extension_incompatible");

    let mut api = good.clone();
    api["apiVersion"] = json!("2");
    assert_eq!(attempt(api), "extension_incompatible");

    let mut login = good.clone();
    login["capabilities"]["authentication"] = json!(true);
    assert_eq!(attempt(login), "extension_incompatible");

    let mut other_sources = good.clone();
    other_sources["sources"] = json!([{ "id": "livre", "name": "Só uma", "language": "pt-BR", "contentRating": "general" }]);
    assert_eq!(attempt(other_sources), "extension_mismatch");

    let mut softened = good.clone();
    softened["sources"][2]["contentRating"] = json!("general");
    assert_eq!(attempt(softened), "extension_mismatch", "o índice não pode esconder uma fonte adulta");

    // Assinatura de outro pacote, depois sem assinatura.
    let signature_path = format!("/{EXT}-1.0.0.wasm.sig");
    repo.put(&signature_path, "AAAA");
    assert_eq!(attempt(good.clone()), "extension_signature");
    repo.remove(&signature_path);
    assert_eq!(attempt(good.clone()), "extension_network");
    let other = TestRepo::new("com.exemplo.outro", 9);
    let foreign = other.entry(EXT, "1.0.0", &wasm::component(FIXTURE));
    assert_ne!(foreign["signatureUrl"], good["signatureUrl"]);
    repo.put(&signature_path, signature_from(&other, &format!("/{EXT}-1.0.0.wasm.sig")));
    assert_eq!(attempt(good.clone()), "extension_signature", "chave de outro repositório");
}

fn signature_from(repo: &TestRepo, path: &str) -> Vec<u8> {
    let url = repo.server.url(path);
    fetch(&url, Access::Public).unwrap().body
}

#[test]
fn a_package_that_does_not_load_is_not_installed() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    let entry = repo.entry(EXT, "1.0.0", b"isto nao e um componente");
    repo.publish(&[entry]);
    repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    assert_eq!(code(install::install(&core, &repo.id, EXT)), "extension_load");
    assert!(install::list(&core.db()).unwrap().is_empty());
    assert!(packages(&core).is_empty());
}

#[test]
fn an_update_replaces_the_package_and_keeps_private_data() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    install::install(&core, &repo.id, EXT).unwrap();
    core.db().execute("INSERT INTO extension_storage (extension_id, key, value) VALUES (?1, 'k', x'01')", [EXT]).unwrap();
    assert_eq!(code(install::update(&core, EXT)), "extension_current");

    // O mesmo código com uma seção de metadados a mais: outro SHA-256, as mesmas fontes.
    let mut wasm = wasm::component(FIXTURE);
    wasm.extend([0, 4, 3, b'a', b'b', b'c']);
    let mut newer = repo.entry(EXT, "1.1.0", &wasm);
    newer["sources"] = fixture_sources();
    newer["name"] = json!("Nome novo");
    repo.publish(&[newer]);
    repository::sync(&core, &repo.id).unwrap();

    let listed = install::list(&core.db()).unwrap();
    assert_eq!((listed[0].version.as_str(), listed[0].available_version.as_deref()), ("1.0.0", Some("1.1.0")), "nada é atualizado em silêncio");
    let items = repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap();
    assert!(items[0].update_available);

    let updated = install::update(&core, EXT).unwrap();
    assert_eq!((updated.version.as_str(), updated.name.as_str(), updated.available_version), ("1.1.0", "Nome novo", None));
    assert_eq!(packages(&core).len(), 1);
    let stored: i64 = core.db().query_row("SELECT count(*) FROM extension_storage WHERE extension_id = ?1", [EXT], |r| r.get(0)).unwrap();
    assert_eq!(stored, 1);
}

#[test]
fn a_failed_update_keeps_the_working_version() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    let before = install::install(&core, &repo.id, EXT).unwrap();
    let files = packages(&core);

    let mut broken = repo.entry(EXT, "2.0.0", b"pacote quebrado");
    broken["sources"] = fixture_sources();
    repo.publish(&[broken.clone()]);
    repository::sync(&core, &repo.id).unwrap();
    assert_eq!(code(install::update(&core, EXT)), "extension_load");

    broken["sha256"] = json!("0".repeat(64));
    repo.publish(&[broken]);
    repository::sync(&core, &repo.id).unwrap();
    assert_eq!(code(install::update(&core, EXT)), "extension_hash");

    let after = install::get(&core.db(), EXT).unwrap();
    assert_eq!(after.version, before.version);
    assert_eq!(after.available_version.as_deref(), Some("2.0.0"));
    assert_eq!(packages(&core), files);
    let runnable = install::runnable(&core, EXT).unwrap();
    assert_eq!(core.engine().unwrap().search(&runnable, None, "livre", "oi", 1, &[]).unwrap().results[0].title, "oi 1");
}

const EXT2: &str = "com.exemplo.ext2";

/// Duas extensões instaladas na 1.0.0, do mesmo repositório.
fn two_installed(core: &Core) -> TestRepo {
    let repo = TestRepo::new("com.exemplo.repo", 1);
    let mut second = repo.entry(EXT2, "1.0.0", &wasm::component(FIXTURE));
    second["sources"] = fixture_sources();
    repo.publish(&[fixture_entry(&repo, "1.0.0"), second]);
    repository::add(core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    install::install(core, &repo.id, EXT).unwrap();
    install::install(core, &repo.id, EXT2).unwrap();
    repo
}

/// Uma versão nova das duas, com outro SHA-256 e as mesmas fontes; `change` mexe na segunda.
fn publish_newer(repo: &TestRepo, core: &Core, change: impl Fn(&mut Value)) {
    let mut wasm = wasm::component(FIXTURE);
    wasm.extend([0, 4, 3, b'a', b'b', b'c']);
    let mut first = repo.entry(EXT, "1.1.0", &wasm);
    first["sources"] = fixture_sources();
    let mut second = repo.entry(EXT2, "1.1.0", &wasm);
    second["sources"] = fixture_sources();
    change(&mut second);
    repo.publish(&[first, second]);
    repository::sync(core, &repo.id).unwrap();
}

fn extension_notices(core: &Core) -> Vec<notifications::NotificationView> {
    notifications::list(&core.db(), &Default::default()).unwrap().items.into_iter().filter(|n| n.kind == "extension_updates").collect()
}

#[test]
fn new_extension_versions_become_one_notice_announced_once() {
    let (_dir, core) = core();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    let repo = two_installed(&core);
    updates::notify(&core);
    assert!(extension_notices(&core).is_empty(), "nada para avisar");

    publish_newer(&repo, &core, |_| {});
    let pending = updates::pending(&core.db(), APP_VERSION).unwrap();
    assert_eq!(pending.iter().map(|p| (p.id.as_str(), p.available_version.as_str())).collect::<Vec<_>>(), [(EXT, "1.1.0"), (EXT2, "1.1.0")]);
    updates::notify(&core);
    updates::notify(&core);
    let notices = extension_notices(&core);
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!((notices[0].count, notices[0].title.as_str()), (2, "2 extensões com versão nova"));
    assert_eq!(notices[0].body, format!("Extensão {EXT} 1.1.0, Extensão {EXT2} 1.1.0. Atualize em Extensões."));
    assert_eq!(notices[0].actions, [notifications::Action::OpenExtensions]);
    assert_eq!(notifications::resolve(&core.db(), notices[0].id, None).unwrap(), notifications::Target::Extensions);

    // A mesma versão não volta a ser anunciada depois de lida.
    notifications::set_read(&core.db(), &[notices[0].id], true, prancha_core::db::now_ms()).unwrap();
    updates::notify(&core);
    assert_eq!(extension_notices(&core).len(), 1);

    let report = updates::update_all(&core).unwrap();
    assert_eq!(report.updated.len(), 2);
    assert!(report.failed.is_empty() && report.needs_review.is_empty());
    assert!(updates::pending(&core.db(), APP_VERSION).unwrap().is_empty());
}

#[test]
fn incompatible_versions_and_disabled_notices_stay_quiet() {
    let (_dir, core) = core();
    let repo = two_installed(&core);
    publish_newer(&repo, &core, |entry| entry["minAppVersion"] = json!("99.0.0"));
    let pending = updates::pending(&core.db(), APP_VERSION).unwrap();
    assert_eq!(pending.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), [EXT], "a versão que este app não roda não conta");

    library::set_setting(&core.db(), "notifications.extensions", &json!(false)).unwrap();
    updates::notify(&core);
    assert!(extension_notices(&core).is_empty());
}

#[test]
fn updating_all_skips_new_permissions_and_isolates_a_failure() {
    let (_dir, core) = core();
    let repo = two_installed(&core);
    publish_newer(&repo, &core, |entry| {
        entry["capabilities"] = json!({ "network": true, "storage": false, "authentication": false, "allowedHosts": ["exemplo.com"] });
    });
    let report = updates::update_all(&core).unwrap();
    assert_eq!(report.updated.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(), [EXT]);
    assert_eq!(report.needs_review.len(), 1);
    assert_eq!(report.needs_review[0].new_permissions, ["Acesso à internet", "exemplo.com"]);
    assert_eq!(install::get(&core.db(), EXT2).unwrap().version, "1.0.0", "nada muda sem a revisão");

    // Uma versão com o pacote errado falha sozinha; a outra atualiza.
    let mut wasm = wasm::component(FIXTURE);
    wasm.extend([0, 4, 3, b'x', b'y', b'z']);
    let mut first = repo.entry(EXT, "1.2.0", &wasm);
    first["sources"] = fixture_sources();
    first["sha256"] = json!("0".repeat(64));
    let mut second = repo.entry(EXT2, "1.2.0", &wasm);
    second["sources"] = fixture_sources();
    repo.publish(&[first, second]);
    repository::sync(&core, &repo.id).unwrap();
    let report = updates::update_all(&core).unwrap();
    assert_eq!(report.failed.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), [EXT]);
    assert_eq!(report.updated.iter().map(|u| (u.id.as_str(), u.version.as_str())).collect::<Vec<_>>(), [(EXT2, "1.2.0")]);
    assert_eq!(install::get(&core.db(), EXT).unwrap().version, "1.1.0", "a versão que funcionava continua");
}

#[test]
fn provenance_does_not_change_in_silence() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    install::install(&core, &repo.id, EXT).unwrap();

    // Outro repositório anuncia a mesma extensão com uma versão maior.
    let other = TestRepo::new("com.exemplo.outro", 2);
    let mut impostor = other.entry(EXT, "9.0.0", &wasm::component(FIXTURE));
    impostor["sources"] = fixture_sources();
    other.publish(&[impostor]);
    repository::add(&core, &other.manifest_url(), &other.fingerprint()).unwrap();
    assert_eq!(code(install::install(&core, &other.id, EXT)), "extension_provenance");
    let installed = install::get(&core.db(), EXT).unwrap();
    assert_eq!((installed.repository_id.as_str(), installed.available_version.as_deref()), (repo.id.as_str(), None));
    assert_eq!(code(install::update(&core, EXT)), "extension_current", "o outro repositório não oferece atualização");

    // O próprio repositório troca de chave: aceitar a chave não aceita o pacote em silêncio.
    repo.change_key(3);
    let mut rotated = repo.entry(EXT, "1.2.0", &wasm::component(FIXTURE));
    rotated["sources"] = fixture_sources();
    repo.publish(&[rotated]);
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_key_changed");
    assert_eq!(code(install::update(&core, EXT)), "extension_current", "o catálogo antigo continua valendo");
    repository::accept_key(&core, &repo.id, &repo.fingerprint()).unwrap();
    assert_eq!(code(install::update(&core, EXT)), "extension_provenance");
    assert_eq!(install::get(&core.db(), EXT).unwrap().version, "1.0.0");
}

#[test]
fn a_repository_whose_key_changed_cannot_install() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    repo.change_key(3);
    repo.publish(&[]);
    assert_eq!(code(repository::sync(&core, &repo.id)), "repo_key_changed");
    assert_eq!(code(install::install(&core, &repo.id, EXT)), "extension_provenance");
}

#[test]
fn a_disabled_extension_does_not_run() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    install::install(&core, &repo.id, EXT).unwrap();
    assert!(!install::set_enabled(&core.db(), EXT, false).unwrap().enabled);
    assert_eq!(code(install::runnable(&core, EXT)), "extension_disabled");
    assert!(install::set_enabled(&core.db(), EXT, true).unwrap().enabled);
    assert!(install::runnable(&core, EXT).is_ok());
}

#[test]
fn uninstalling_removes_the_package_and_private_data_only() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    install::install(&core, &repo.id, EXT).unwrap();
    core.db()
        .execute_batch(
            "INSERT INTO extension_storage (extension_id, key, value) VALUES ('com.exemplo.ext', 'k', x'01');
             INSERT INTO online_series (id, extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (1, 'com.exemplo.ext', 'livre', 'obra', 'Obra', 1, 1);",
        )
        .unwrap();
    install::remove(&core, EXT).unwrap();
    assert!(install::list(&core.db()).unwrap().is_empty());
    assert!(packages(&core).is_empty());
    let count = |table: &str| -> i64 { core.db().query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap() };
    assert_eq!(count("extension_storage"), 0);
    assert_eq!(count("extension_sources"), 0);
    assert_eq!(count("online_series"), 1, "a obra continua registrada");
    assert_eq!(code(install::runnable(&core, EXT)), "extension_not_found");
    assert_eq!(catalog_ids(&core), [EXT], "pode ser instalada de novo");
    install::install(&core, &repo.id, EXT).unwrap();
}

#[test]
fn removing_a_repository_keeps_installed_extensions_running() {
    let (_dir, core) = core();
    let repo = repo_with_fixture(&core);
    install::install(&core, &repo.id, EXT).unwrap();
    repository::remove(&core.db(), &repo.id).unwrap();
    let installed = install::get(&core.db(), EXT).unwrap();
    assert_eq!((installed.repository_name.as_str(), installed.available_version), ("Repositório com.exemplo.repo", None));
    let runnable = install::runnable(&core, EXT).unwrap();
    assert_eq!(core.engine().unwrap().search(&runnable, None, "livre", "oi", 1, &[]).unwrap().results[0].title, "oi 1");
    assert_eq!(code(install::update(&core, EXT)), "extension_not_found");
}

// ---------------------------------------------------------------------------
// Fontes
// ---------------------------------------------------------------------------

fn core_with_fixture(hosts: &[&str]) -> (tempfile::TempDir, Arc<Core>, TestRepo) {
    let (dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    let mut entry = fixture_entry(&repo, "1.0.0");
    entry["capabilities"] = json!({ "network": !hosts.is_empty(), "storage": false, "authentication": false, "allowedHosts": hosts });
    repo.publish(&[entry]);
    repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    install::install(&core, &repo.id, EXT).unwrap();
    // As esperas entre tentativas de uma página (2, 4 e 8 s no app) ficam curtas nos testes.
    downloads::simulate_retry_unit(&core, Duration::from_millis(5));
    (dir, Arc::new(core), repo)
}

fn titles(page: &sources::BrowsePage) -> Vec<&str> {
    page.results.iter().map(|r| r.title.as_str()).collect()
}

#[test]
fn explore_lists_every_source_of_enabled_extensions() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let listed = sources::available_sources(&core.db()).unwrap();
    let ids: Vec<_> = listed.iter().map(|s| s.source_id.as_str()).collect();
    assert_eq!(ids, ["adulta", "livre", "sem-classificacao"], "a classificação da fonte não esconde nenhuma");
    assert!(listed.iter().all(|s| s.extension_id == EXT));

    sources::popular(&core, EXT, "sem-classificacao", 1, None, None).unwrap();
    sources::search(&core, EXT, "adulta", "x", 1, None, None).unwrap();
    assert_eq!(code(sources::popular(&core, EXT, "inexistente", 1, None, None)), "source_not_found");

    install::set_enabled(&core.db(), EXT, false).unwrap();
    assert!(sources::available_sources(&core.db()).unwrap().is_empty());
    assert_eq!(code(sources::popular(&core, EXT, "livre", 1, None, None)), "extension_disabled");
}

#[test]
fn popular_latest_and_search_return_stored_pages() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let popular = sources::popular(&core, EXT, "livre", 1, None, None).unwrap();
    assert_eq!(titles(&popular), ["Popular 1.0", "Popular 1.1", "Popular 1.2"]);
    assert!(popular.has_more);
    let second = sources::popular(&core, EXT, "livre", 2, None, None).unwrap();
    assert_eq!(second.results.len(), 3);
    assert!(!second.has_more);
    assert_ne!(popular.results[0].id, second.results[0].id);
    let past_the_end = sources::popular(&core, EXT, "livre", 3, None, None).unwrap();
    assert!(past_the_end.results.is_empty() && !past_the_end.has_more);

    assert_eq!(titles(&sources::latest(&core, EXT, "livre", 1, None, None).unwrap())[0], "Recente 1.0");
    assert_eq!(titles(&sources::search(&core, EXT, "livre", " Aurora ", 1, None, None).unwrap()), ["Aurora 1"]);

    let again = sources::popular(&core, EXT, "livre", 1, None, None).unwrap();
    assert_eq!(again.results[0].id, popular.results[0].id, "a mesma obra mantém o identificador");
    assert_eq!(popular.results[0].language.as_deref(), Some("pt-BR"));
    assert_eq!(popular.results[0].source_name.as_deref(), Some("Fonte livre"));

    assert_eq!(titles(&sources::search(&core, EXT, "livre", "filtros", 1, Some("manga"), None).unwrap()), ["kind=manga"]);
}

#[test]
fn a_source_without_results_is_not_an_error() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let page = sources::search(&core, EXT, "livre", "vazio", 1, None, None).unwrap();
    assert!(page.results.is_empty() && !page.has_more);
}

#[test]
fn a_source_that_fails_reports_the_kind_of_failure() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    assert_eq!(code(sources::search(&core, EXT, "livre", "erro-rede", 1, None, None)), "source_network");
    assert_eq!(code(sources::search(&core, EXT, "livre", "erro-login", 1, None, None)), "source_authentication");
    assert_eq!(code(sources::search(&core, EXT, "livre", "panico", 1, None, None)), "extension_crashed");
    assert_eq!(titles(&sources::search(&core, EXT, "livre", "ok", 1, None, None).unwrap()), ["ok 1"]);
}

#[test]
fn results_are_filtered_and_cleaned() {
    let (_dir, core, _repo) = core_with_fixture(&["exemplo.com"]);
    let page = sources::search(&core, EXT, "livre", "classificados", 1, None, None).unwrap();
    assert_eq!(titles(&page), ["Adulta", "Juvenil", "Capa insegura"], "sem título em branco");
    assert_eq!(page.results[1].status.as_deref(), Some("ongoing"));
    assert!(!page.results[2].has_cover, "capa por HTTP é descartada");
}

#[test]
fn a_cancelled_search_stops_and_reports_it() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let cancel = core.requests.begin("consulta");
    let flag = core.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.requests.cancel("consulta");
    });
    assert_eq!(code(sources::search(&core, EXT, "livre", "laco", 1, None, Some(&cancel))), "extension_cancelled");
    core.requests.end("consulta");
}

fn found_series(core: &Core, query: &str) -> i64 {
    sources::search(core, EXT, "livre", query, 1, None, None).unwrap().results[0].id
}

#[test]
fn opening_a_series_stores_details_and_chapters() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let id = found_series(&core, "obra");
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!(view.series.title, "Obra obra 1");
    assert_eq!(view.series.summary.as_deref(), Some("Sinopse"));
    assert_eq!(view.series.author.as_deref(), Some("Autoria"));
    assert_eq!(view.series.genres, ["Aventura"]);
    assert_eq!(view.series.status.as_deref(), Some("completed"));
    assert_eq!(view.series.last_update_at, Some(1_700_000_000_003));
    assert!(view.series.last_checked_at.is_some());
    assert_eq!(view.source_error, None);
    let chapters: Vec<_> = view.chapters.iter().map(|c| (c.title.as_str(), c.number.as_deref(), c.state.as_str())).collect();
    assert_eq!(chapters, [("Capítulo 1", Some("1"), "available"), ("Capítulo 2", Some("2"), "available"), ("Capítulo 3", Some("3"), "available")]);
}

#[test]
fn a_series_marked_adult_in_the_details_opens_and_stays_in_the_lists() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let id = found_series(&core, "obra");
    let remote: String = core.db().query_row("SELECT remote_id FROM online_series WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    core.db().execute("UPDATE online_series SET remote_id = 'adulta' WHERE id = ?1", [id]).unwrap();
    assert!(sources::open_series(&core, id, None).unwrap().source_error.is_none());

    core.db().execute("UPDATE online_series SET remote_id = ?1 WHERE id = ?2", (&remote, id)).unwrap();
    assert!(sources::search(&core, EXT, "livre", "obra", 1, None, None).unwrap().results.iter().any(|series| series.id == id));
}

#[test]
fn an_unavailable_source_still_shows_what_is_known() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let id = found_series(&core, "obra");
    sources::open_series(&core, id, None).unwrap();
    install::set_enabled(&core.db(), EXT, false).unwrap();
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!(view.chapters.len(), 3);
    assert!(view.source_error.is_some());
}

#[test]
fn following_and_sorting_are_remembered() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let id = found_series(&core, "obra");
    assert!(sources::list_following(&core.db()).unwrap().is_empty());
    assert!(sources::set_following(&core.db(), id, true).unwrap().following);
    assert_eq!(sources::list_following(&core.db()).unwrap()[0].id, id);
    assert_eq!(sources::set_chapter_sort(&core.db(), id, "asc").unwrap().chapter_sort, "asc");
    assert_eq!(code(sources::set_chapter_sort(&core.db(), id, "lado")), "bad_request");
    assert!(!sources::set_following(&core.db(), id, false).unwrap().following);
}

#[test]
fn opening_the_app_checks_the_online_series_in_the_library() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let saved = found_series(&core, "guardada");
    let followed = found_series(&core, "acompanhada");
    let passing = found_series(&core, "de passagem");
    sources::set_favorite(&core.db(), saved, true).unwrap();
    sources::set_following(&core.db(), followed, true).unwrap();
    let checked = |id| sources::card(&core.db(), id).unwrap().last_checked_at;

    assert_eq!(sources::check_library(&core).unwrap(), 0, "com a leitura online desligada, nenhuma fonte é consultada");
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    assert_eq!(sources::check_library(&core).unwrap(), 2);
    assert!(checked(saved).is_some() && checked(followed).is_some());
    assert_eq!(sources::chapters_of(&core.db(), saved).unwrap().len(), 3);
    assert_eq!(checked(passing), None, "o que só apareceu numa busca não é da biblioteca");
    assert_eq!(sources::check_library(&core).unwrap(), 0, "o que foi consultado há pouco fica como está");
}

#[test]
fn old_passing_results_are_pruned_but_followed_series_stay() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let old = found_series(&core, "velha");
    let followed = found_series(&core, "seguida");
    let recent = found_series(&core, "recente");
    sources::set_following(&core.db(), followed, true).unwrap();
    core.db().execute("UPDATE online_series SET updated_at = 1 WHERE id IN (?1, ?2)", [old, followed]).unwrap();
    assert_eq!(sources::prune_stale(&core, &core.db()).unwrap(), 1);
    assert_eq!(code(sources::card(&core.db(), old)), "series_not_found");
    assert!(sources::card(&core.db(), followed).is_ok());
    assert!(sources::card(&core.db(), recent).is_ok());
}

#[test]
fn a_saved_series_shows_where_the_reading_stopped_and_is_never_pruned() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let id = found_series(&core, "obra");
    let chapters = sources::open_series(&core, id, None).unwrap().chapters;
    assert!(sources::library_series(&core.db()).unwrap().is_empty(), "só vista em uma busca não está na biblioteca");

    sources::set_favorite(&core.db(), id, true).unwrap();
    let saved = || sources::library_series(&core.db()).unwrap().remove(0);
    assert!(saved().favorite);
    assert_eq!((saved().reading.read_status, saved().reading.chapter_count, saved().reading.chapters_read), ("unread", 3, 0));
    assert_eq!(saved().reading.resume.unwrap().chapter_id, chapters[0].id);

    // Só gravar a posição (abrir o capítulo) não é começar a ler.
    sources::save_chapter_progress(&core.db(), chapters[1].id, 0, 3, 0.0).unwrap();
    assert_eq!(saved().reading.read_status, "unread");

    reading::start(&mut core.db(), chapters[1].id).unwrap();
    sources::save_chapter_progress(&core.db(), chapters[1].id, 1, 3, 0.0).unwrap();
    reading::end(&core.db(), chapters[1].id).unwrap();
    let state = saved().reading;
    assert_eq!((state.read_status, state.chapters_read), ("reading", 0));
    let resume = state.resume.unwrap();
    assert_eq!((resume.chapter_id, resume.progress.unwrap().page_index, resume.state), (chapters[1].id, 1, ReadState::InProgress));
    assert!(saved().last_opened_at.is_some());

    reading::complete(&mut core.db(), chapters[1].id).unwrap();
    let state = saved().reading;
    assert_eq!((state.read_status, state.chapters_read), ("reading", 1));
    let resume = state.resume.unwrap();
    assert_eq!(resume.chapter_id, chapters[2].id, "terminado, continua no seguinte");
    assert!(resume.progress.is_none());

    reading::set_read(&mut core.db(), &[chapters[0].id, chapters[2].id], true).unwrap();
    let state = saved().reading;
    assert_eq!((state.read_status, state.chapters_read), ("completed", 3));
    assert_eq!(state.resume.unwrap().chapter_id, chapters[0].id, "terminada, ler de novo começa do primeiro");

    sources::set_series_read(&mut core.db(), id, false).unwrap();
    assert_eq!(saved().reading.read_status, "unread");
    sources::set_series_read(&mut core.db(), id, true).unwrap();
    assert_eq!(saved().reading.read_status, "completed");
    assert_eq!(sources::open_chapter(&core, chapters[0].id, None).unwrap().start.page_index, 0, "marcado como lido recomeça do início");

    // Favorita, ela fica mesmo sem progresso e sem nada baixado.
    sources::set_series_read(&mut core.db(), id, false).unwrap();
    core.db().execute("UPDATE online_series SET updated_at = 1", []).unwrap();
    assert_eq!(sources::prune_stale(&core, &core.db()).unwrap(), 0);
    sources::forget_series(&core, id).unwrap();
    assert_eq!(code(sources::card(&core.db(), id)), "series_not_found");
    assert!(sources::library_series(&core.db()).unwrap().is_empty());
}

#[test]
fn a_series_in_a_collection_counts_while_the_plugin_is_installed() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let id = found_series(&core, "obra");
    let other = found_series(&core, "outra");
    let folder = prancha_core::library::create_collection(&core.db(), "Mangás").unwrap();
    let info = || prancha_core::library::list_collections(&core.db()).unwrap().remove(0);

    sources::set_series_collections(&mut core.db(), id, &[folder]).unwrap();
    sources::add_series_to_collection(&mut core.db(), folder, &[other]).unwrap();
    assert_eq!(info().comic_count, 0, "sem o plugin, as obras não aparecem");

    prancha_core::library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    assert_eq!(info().comic_count, 2);
    assert_eq!(info().preview.len(), 2);
    assert!(info().preview.iter().all(|cover| cover.online));
    assert_eq!(sources::stored_series(&core.db(), id).unwrap().reading.collections, [folder]);

    // Numa coleção, ela fica mesmo sem favorito e sem progresso.
    core.db().execute("UPDATE online_series SET updated_at = 1", []).unwrap();
    assert_eq!(sources::prune_stale(&core, &core.db()).unwrap(), 0);

    sources::remove_series_from_collection(&core.db(), folder, other).unwrap();
    assert_eq!(info().comic_count, 1);
    sources::set_series_collections(&mut core.db(), id, &[]).unwrap();
    assert_eq!(info().comic_count, 0);

    // Excluir a coleção não leva a obra junto.
    sources::set_series_collections(&mut core.db(), id, &[folder]).unwrap();
    prancha_core::library::delete_collection(&core.db(), folder).unwrap();
    assert!(sources::stored_series(&core.db(), id).unwrap().reading.collections.is_empty());
}

#[test]
fn adult_sources_and_series_appear_everywhere() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let found = sources::search(&core, EXT, "adulta", "x", 1, None, None).unwrap();
    let adult_source = found.results[0].id;
    let marked = found_series(&core, "marcada");
    core.db().execute("UPDATE online_series SET remote_id = 'adulta' WHERE id = ?1", [marked]).unwrap();
    sources::open_series(&core, marked, None).unwrap();

    let folder = prancha_core::library::create_collection(&core.db(), "Pasta").unwrap();
    prancha_core::library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    for id in [adult_source, marked] {
        sources::set_favorite(&core.db(), id, true).unwrap();
        sources::set_following(&core.db(), id, true).unwrap();
        sources::set_series_collections(&mut core.db(), id, &[folder]).unwrap();
    }
    assert_eq!(sources::library_series(&core.db()).unwrap().len(), 2);
    assert_eq!(sources::list_following(&core.db()).unwrap().len(), 2);
    assert_eq!(prancha_core::library::list_collections(&core.db()).unwrap()[0].comic_count, 2);
    assert!(sources::stored_series(&core.db(), marked).is_ok());
}

#[test]
fn adult_extensions_install_like_any_other() {
    let (_dir, core) = core();
    let repo = TestRepo::new("com.exemplo.repo", 1);
    let mut adult = repo.entry("com.exemplo.adulta", "1.0.0", b"a");
    adult["contentRating"] = json!("adult");
    adult["languages"] = json!(["ja"]);
    repo.publish(&[adult, repo.entry("com.exemplo.livre", "1.0.0", b"b")]);
    repository::add(&core, &repo.manifest_url(), &repo.fingerprint()).unwrap();
    let ids = repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap().into_iter().map(|i| i.entry.id).collect::<Vec<_>>();
    assert_eq!(ids, ["com.exemplo.adulta", "com.exemplo.livre"]);
    assert_eq!(repository::list(&core.db()).unwrap()[0].extension_count, 2);
    assert_eq!(repository::catalog_languages(&core.db()).unwrap(), ["ja", "pt-BR"]);
    assert_eq!(repository::preview(&core, &repo.manifest_url()).unwrap().extension_count, 2);
    assert_ne!(code(install::install(&core, &repo.id, "com.exemplo.adulta")), "extension_rating");
}

#[test]
fn covers_are_fetched_by_the_backend_and_cached() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let image = common::png(200, 300, 7);
    let body = image.clone();
    let server = serve(move |seen| if seen.path == "/capa.png" { Reply::ok(body.clone()).header("Content-Type", "image/png") } else { Reply::status(404) });
    let id = found_series(&core, "obra");
    let set_cover = |path: &str| core.db().execute("UPDATE online_series SET cover_url = ?2 WHERE id = ?1", rusqlite::params![id, server.url(path)]).unwrap();

    assert_eq!(sources::cover(&core, id).unwrap(), None, "sem capa informada");
    set_cover("/nao-existe.png");
    assert_eq!(sources::cover(&core, id).unwrap(), None);
    set_cover("/capa.png");
    let thumbnail = sources::cover(&core, id).unwrap().unwrap();
    assert_eq!(&thumbnail[..2], [0xff, 0xd8], "miniatura em JPEG");
    let requests = server.seen().len();
    assert_eq!(sources::cover(&core, id).unwrap().unwrap(), thumbnail);
    assert_eq!(server.seen().len(), requests, "a segunda vez vem do cache");

    // Sem a extensão, o que está em cache continua aparecendo.
    install::remove(&core, EXT).unwrap();
    assert!(sources::cover(&core, id).unwrap().is_some());
    std::fs::remove_file(core.paths.covers.join(format!("online-{id}.jpg"))).unwrap();
    assert_eq!(sources::cover(&core, id).unwrap(), None);
}

#[test]
fn a_cover_outside_the_extension_hosts_is_not_fetched() {
    let (_dir, core, _repo) = core_with_fixture(&["exemplo.com"]);
    let server = serve(|_| Reply::ok("x"));
    let id = found_series(&core, "obra");
    core.db().execute("UPDATE online_series SET cover_url = ?2 WHERE id = ?1", rusqlite::params![id, server.url("/capa.png")]).unwrap();
    assert_eq!(sources::cover(&core, id).unwrap(), None);
    assert!(server.seen().is_empty());
}

// ---------------------------------------------------------------------------
// Fontes do Mihon, com um Suwayomi de mentira e obras de teste
// ---------------------------------------------------------------------------

const BRIDGED: &str = "eu.kanade.tachiyomi.extension.all.teste";
const BRIDGED_SOURCE: &str = "123";

#[derive(Clone, Default)]
struct FakeWork {
    title: String,
    /// O que a lista traz. Em boa parte das fontes, nada.
    listed: Vec<String>,
    /// O que a consulta da obra traz.
    details: Vec<String>,
    /// A consulta da obra falha com esta mensagem.
    failure: Option<String>,
    /// Os números dos capítulos na fonte. Vazio: só o capítulo 1.
    chapters: Vec<u32>,
    /// O endereço na fonte. Vazio: o título.
    path: String,
}

impl FakeWork {
    fn url(&self) -> String {
        format!("/obra/{}", if self.path.is_empty() { &self.title } else { &self.path })
    }

    fn remote_id(&self) -> String {
        format!("{BRIDGED_SOURCE}:{}", self.url())
    }
}

fn work_with_chapters(title: &str, chapters: impl IntoIterator<Item = u32>) -> FakeWork {
    FakeWork { chapters: chapters.into_iter().collect(), ..fake_work(title, &["Ação"], &["Ação"]) }
}

fn fake_work(title: &str, listed: &[&str], details: &[&str]) -> FakeWork {
    let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
    FakeWork { title: title.to_string(), listed: names(listed), details: names(details), ..Default::default() }
}

struct FakeSuwayomi {
    server: http::Server,
    works: Arc<std::sync::Mutex<Vec<FakeWork>>>,
    /// O banco dele: o número e o endereço de cada obra que já viu. Outro PC tem outros números.
    numbers: Arc<std::sync::Mutex<Vec<(u64, String)>>>,
    first: u64,
}

/// O número de um capítulo no banco do componente de mentira.
fn fake_chapter_number(manga: u64, index: usize) -> u64 {
    manga * 1000 + index as u64
}

fn asks_about_a_work(query: &str) -> bool {
    query.contains("fetchManga(") || query.contains("fetchMangaAndChapters(")
}

impl FakeSuwayomi {
    fn new(works: Vec<FakeWork>, check_delay: Duration) -> Self {
        Self::numbered_from(1, works, check_delay)
    }

    /// Com o banco começando neste número, como o de outro PC.
    fn numbered_from(first: u64, works: Vec<FakeWork>, check_delay: Duration) -> Self {
        let works = Arc::new(std::sync::Mutex::new(works));
        let shared = works.clone();
        let numbers: Arc<std::sync::Mutex<Vec<(u64, String)>>> = Arc::default();
        let known = numbers.clone();
        let image = common::png(20, 30, 7);
        let server = serve(move |seen| {
            if seen.path.ends_with("/thumbnail") {
                return Reply::ok(image.clone()).header("Content-Type", "image/png");
            }
            let works = shared.lock().unwrap();
            let mut known = known.lock().unwrap();
            let mut number_of = |url: &str| match known.iter().find(|(_, known)| known == url) {
                Some((number, _)) => *number,
                None => {
                    let number = first + known.len() as u64;
                    known.push((number, url.to_string()));
                    number
                }
            };
            // O registro de uma obra pelo endereço: um backup do Mihon, enviado como arquivo.
            if let Some(at) = seen.body.windows(2).position(|bytes| bytes == [0x1f, 0x8b]) {
                let mut backup = Vec::new();
                let _ = std::io::Read::read_to_end(&mut flate2::bufread::GzDecoder::new(&seen.body[at..]), &mut backup);
                for work in works.iter().filter(|work| backup.windows(work.url().len()).any(|part| part == work.url().as_bytes())) {
                    number_of(&work.url());
                }
                return Reply::ok(json!({ "data": { "restoreBackup": { "id": "1" } } }).to_string());
            }
            let call: Value = serde_json::from_slice(&seen.body).unwrap();
            let variables = &call["variables"];
            let query = call["query"].as_str().unwrap();
            let data = |field: &str, value: Value| Reply::ok(json!({ "data": { field: value } }).to_string());
            if query.contains("fetchSourceManga") {
                let query = variables["q"].as_str().unwrap_or_default().to_lowercase();
                let listed = works.iter().filter(|work| work.title.to_lowercase().contains(&query));
                let mangas: Vec<Value> = listed.map(|work| json!({ "url": work.url(), "title": work.title, "thumbnailUrl": format!("/api/v1/manga/{}/thumbnail", number_of(&work.url())), "genre": work.listed })).collect();
                return data("fetchSourceManga", json!({ "hasNextPage": false, "mangas": mangas }));
            }
            if query.contains("{mangas(") {
                let wanted: Vec<u64> = match variables["u"].as_str() {
                    Some(url) => known.iter().filter(|(_, known)| known == url).map(|(number, _)| *number).collect(),
                    None => variables["n"].as_array().unwrap().iter().filter_map(Value::as_u64).collect(),
                };
                let nodes: Vec<Value> = known
                    .iter()
                    .filter(|(number, _)| wanted.contains(number))
                    .filter_map(|(number, url)| works.iter().find(|work| work.url() == *url).map(|work| json!({ "id": number, "url": url, "title": work.title, "sourceId": BRIDGED_SOURCE })))
                    .collect();
                return data("mangas", json!({ "nodes": nodes }));
            }
            let id = variables["i"].as_u64().or(variables["m"].as_u64()).unwrap();
            if query.contains("fetchChapterPages") {
                return data("fetchChapterPages", json!({ "pages": [format!("/api/v1/chapter/{id}/page/0")] }));
            }
            let Some(work) = known.iter().find(|(number, _)| *number == id).and_then(|(_, url)| works.iter().find(|work| work.url() == *url)) else {
                return Reply::ok(json!({ "errors": [{ "message": "obra desconhecida" }], "data": null }).to_string());
            };
            let chapters: Vec<Value> = if work.chapters.is_empty() { &[1][..] } else { &work.chapters }
                .iter()
                .enumerate()
                .map(|(at, chapter)| json!({ "id": fake_chapter_number(id, at), "url": format!("{}/{chapter}", work.url()), "name": format!("Capítulo {chapter}"), "chapterNumber": chapter, "sourceOrder": at, "uploadDate": "1620684028000" }))
                .collect();
            if query.contains("fetchManga") {
                if let Some(message) = &work.failure {
                    return Reply::ok(json!({ "errors": [{ "message": message }], "data": null }).to_string()).after(check_delay);
                }
                let manga = json!({ "id": id, "title": work.title, "author": "Autoria", "artist": null, "description": "Sinopse", "status": "ONGOING", "genre": work.details, "thumbnailUrl": format!("/api/v1/manga/{id}/thumbnail") });
                if query.contains("fetchMangaAndChapters") {
                    return data("fetchMangaAndChapters", json!({ "manga": manga, "chapters": chapters })).after(check_delay);
                }
                return data("fetchManga", json!({ "manga": manga })).after(check_delay);
            }
            if query.contains("fetchChapters") {
                return data("fetchChapters", json!({ "chapters": chapters }));
            }
            if query.contains("{chapters(") {
                let nodes: Vec<Value> = chapters.into_iter().filter(|chapter| variables["u"].is_null() || chapter["url"] == variables["u"]).collect();
                return data("chapters", json!({ "nodes": nodes }));
            }
            Reply::status(404)
        });
        FakeSuwayomi { server, works, numbers, first }
    }

    /// Quantas vezes a fonte foi consultada sobre uma obra, com ou sem os capítulos junto.
    fn checks(&self) -> usize {
        self.server.seen().iter().filter(|seen| asks_about_a_work(&String::from_utf8_lossy(&seen.body))).count()
    }

    /// O número que uma obra tem (ou ganha agora) no banco deste componente.
    fn number(&self, work: &FakeWork) -> u64 {
        let mut numbers = self.numbers.lock().unwrap();
        if let Some((number, _)) = numbers.iter().find(|(_, url)| *url == work.url()) {
            return *number;
        }
        let number = self.first + numbers.len() as u64;
        numbers.push((number, work.url()));
        number
    }

    fn checks_of(&self, remote_id: &str) -> usize {
        let number = self.numbers.lock().unwrap().iter().find(|(_, url)| remote_id.ends_with(url.as_str())).unwrap().0.to_string();
        self.server.seen().iter().filter_map(|seen| serde_json::from_slice::<Value>(&seen.body).ok()).filter(|call| call["query"].as_str().is_some_and(asks_about_a_work) && call["variables"]["i"].to_string() == number).count()
    }
}

fn core_with_bridge(fake: &FakeSuwayomi) -> (tempfile::TempDir, Arc<Core>) {
    let (dir, core) = core();
    suwayomi::attach(&core, &fake.server.base).unwrap();
    let mut entry = TestRepo::new("com.exemplo.repo", 1).entry(BRIDGED, "1.0.0", b"x");
    entry["runtime"] = json!(suwayomi::RUNTIME);
    entry["capabilities"]["network"] = json!(true);
    core.db()
        .execute(
            "INSERT INTO installed_extensions (id, repository_id, repository_name, public_key, key_fingerprint, name, version, entry, file_name, sha256, installed_at, updated_at)
             VALUES (?1, 'r', 'R', 'k', 'f', 'E', '1.0.0', ?2, 'e', 'h', 1, 1)",
            [BRIDGED, entry.to_string().as_str()],
        )
        .unwrap();
    // A fonte se declara segura, como a do caso real: a marca não diz nada sobre cada obra.
    core.db()
        .execute("INSERT INTO extension_sources (extension_id, source_id, name, language, rating, direction, supports_latest, supports_search) VALUES (?1, ?2, 'Fonte', 'pt-BR', 'general', 'ltr', 1, 1)", [BRIDGED, BRIDGED_SOURCE])
        .unwrap();
    (dir, Arc::new(core))
}

fn bridged_list(core: &Core) -> sources::BrowsePage {
    sources::popular(core, BRIDGED, BRIDGED_SOURCE, 1, None, None).unwrap()
}

fn stored_id(core: &Core, title: &str) -> Option<i64> {
    core.db().query_row("SELECT id FROM online_series WHERE title = ?1", [title], |r| r.get(0)).ok()
}

#[test]
fn a_synced_series_without_a_cover_gets_it_from_the_source() {
    let work = work_with_chapters("Farol", [1, 2]);
    let broken = FakeWork { failure: Some("HTTP error 500".into()), ..work_with_chapters("Quebrada", [1]) };
    let fake = FakeSuwayomi::new(vec![work.clone(), broken.clone()], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    for work in [&work, &broken] {
        core.db()
            .execute(
                "INSERT INTO online_series (extension_id, source_id, remote_id, title, favorite, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 1, 1, 1)",
                [BRIDGED, BRIDGED_SOURCE, &work.remote_id(), &work.title],
            )
            .unwrap();
    }
    assert_eq!(sync::complete(&core).unwrap().works, 2);
    let listed = sources::library_series(&core.db()).unwrap();
    let has_cover = |title: &str| listed.iter().find(|series| series.title == title).unwrap().has_cover;
    assert!(has_cover("Farol") && !has_cover("Quebrada"));
    assert!(sources::cover(&core, stored_id(&core, "Farol").unwrap()).unwrap().is_some());
    assert_eq!(sync::complete(&core).unwrap().works, 0, "a que falhou espera antes de incomodar a fonte de novo");
}

#[test]
fn a_list_without_genres_shows_every_series_after_the_details() {
    let fake = FakeSuwayomi::new(vec![fake_work("Segura", &[], &["Ação"]), fake_work("Marcada", &[], &["Ecchi"]), fake_work("Sem gêneros", &[], &[])], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);

    let page = bridged_list(&core);
    assert_eq!(titles(&page), ["Segura", "Marcada", "Sem gêneros"]);
    assert_eq!(page.unverified, 0);
    assert_eq!(page.results[0].genres, ["Ação"], "a consulta já guarda os detalhes");
    for series in &page.results {
        assert!(sources::cover(&core, series.id).unwrap().is_some(), "{}", series.title);
    }
}

fn quick_list(core: &Core) -> sources::BrowsePage {
    sources::browse(core, BRIDGED, BRIDGED_SOURCE, sources::Listing::Popular, 1, None, None).unwrap()
}

#[test]
fn the_quick_list_keeps_the_place_of_each_series_and_shows_it_only_after_the_check() {
    let works = vec![fake_work("Com gêneros", &["Ação"], &["Ação"]), fake_work("Segura", &[], &["Ação"]), fake_work("Bloqueada", &[], &["Loli"])];
    let fake = FakeSuwayomi::new(works, Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);

    let page = quick_list(&core);
    assert_eq!((titles(&page), page.order.len(), page.unverified), (vec!["Com gêneros"], 3, 0));
    assert_eq!(page.pending, page.order[1..], "na ordem da fonte");
    assert_eq!(fake.checks(), 0, "a lista não espera obra nenhuma");
    assert!(!serde_json::to_string(&page).unwrap().contains("Segura"), "o título de uma obra ainda não conferida nem sai do núcleo");
    assert_eq!(sources::known_cards(&core.db(), &page.order).unwrap().len(), 1);

    let shown = sources::check_one(&core, page.pending[0], None).unwrap().unwrap();
    assert_eq!((shown.title.as_str(), shown.genres.as_slice()), ("Segura", &["Ação".to_string()][..]));
    assert!(sources::check_one(&core, page.pending[1], None).unwrap().is_none(), "sexualização de menores nunca aparece");
    assert!(sources::check_one(&core, page.pending[1], None).unwrap().is_none(), "e já saiu do banco");
    assert_eq!(fake.checks(), 2);

    let again = quick_list(&core);
    assert_eq!((titles(&again), again.pending.len()), (vec!["Com gêneros", "Segura"], 0));
    assert_eq!(sources::known_cards(&core.db(), &page.order).unwrap().len(), 2, "a lista guardada volta sem consultar a fonte");
    assert_eq!(fake.checks(), 2);
}

#[test]
fn opening_a_series_asks_the_source_once_and_goes_ahead_of_the_background() {
    let works: Vec<FakeWork> = (0..3).map(|at| fake_work(&format!("Obra {at}"), &[], &["Ação"])).collect();
    let fake = FakeSuwayomi::new(works, Duration::from_millis(400));
    let (_dir, core) = core_with_bridge(&fake);
    let page = quick_list(&core);

    let opened = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let view = sources::open_series_now(&core, page.order[0], None).unwrap();
            assert_eq!((view.source_error, view.chapters.len()), (None, 1));
            opened.store(true, Ordering::SeqCst);
        });
        while fake.checks() == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        sources::check_one(&core, page.order[1], None).unwrap();
        assert!(opened.load(Ordering::SeqCst), "a obra que a pessoa abriu respondeu antes de a lista seguir");
    });
    assert_eq!(fake.checks(), 2, "detalhes e capítulos num pedido só");
}

#[test]
fn a_passing_failure_is_tried_again_only_for_the_person() {
    let mut shaky = fake_work("Instável", &[], &["Ação"]);
    shaky.failure = Some("HTTP error 503".into());
    let fake = FakeSuwayomi::new(vec![shaky], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let id = quick_list(&core).order[0];

    let background = sources::open_series(&core, id, None).unwrap();
    assert_eq!((background.failure, fake.checks()), (Some(("source_error", 503)), 1));

    let works = fake.works.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        works.lock().unwrap()[0].failure = None;
    });
    let view = sources::open_series_now(&core, id, None).unwrap();
    assert_eq!((view.source_error, view.chapters.len()), (None, 1));
    assert_eq!(fake.checks(), 3);
}

/// Obras acompanhadas de uma fonte do Mihon, com a leitura online ligada.
fn core_following(fake: &FakeSuwayomi) -> (tempfile::TempDir, Arc<Core>) {
    let (dir, core) = core_with_bridge(fake);
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    for id in quick_list(&core).order {
        sources::set_following(&core.db(), id, true).unwrap();
    }
    (dir, core)
}

/// Os avisos de obras que não puderam ser verificadas, do mais antigo para o mais novo.
fn sync_notices(core: &Core) -> Vec<String> {
    let conn = core.db();
    let mut statement = conn.prepare("SELECT body FROM notifications WHERE kind = 'sync_failed' ORDER BY id").unwrap();
    statement.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
}

fn was_checked(core: &Core, title: &str) -> bool {
    core.db().query_row("SELECT last_checked_at IS NOT NULL FROM online_series WHERE title = ?1", [title], |r| r.get(0)).unwrap()
}

fn failing(title: &str, message: &str) -> FakeWork {
    FakeWork { failure: Some(message.into()), ..fake_work(title, &["Ação"], &["Ação"]) }
}

#[test]
fn a_followed_series_that_fails_says_why() {
    let fake = FakeSuwayomi::new(vec![failing("Farol", "HTTP error 403"), fake_work("Maré", &["Ação"], &["Ação"])], Duration::ZERO);
    let (_dir, core) = core_following(&fake);
    assert_eq!(sources::refresh_following(&core, None).unwrap().len(), 2);
    assert_eq!(sync_notices(&core), ["Farol não pôde ser verificada. O site recusou o acesso (erro 403)."]);
    assert!(was_checked(&core, "Maré"), "a falha de uma não impede a outra");

    sources::refresh_following(&core, None).unwrap();
    assert_eq!(sync_notices(&core).len(), 1, "uma vez por obra e por dia");
}

#[test]
fn a_source_that_keeps_failing_is_left_alone_and_every_series_of_it_is_reported() {
    let works: Vec<FakeWork> = (0..5).map(|at| failing(&format!("Obra {at}"), "HTTP error 403")).collect();
    let fake = FakeSuwayomi::new(works, Duration::ZERO);
    let (_dir, core) = core_following(&fake);
    sources::refresh_following(&core, None).unwrap();
    assert_eq!(fake.checks(), 3);
    assert_eq!(sync_notices(&core), ["5 obras acompanhadas não puderam ser verificadas. O site recusou o acesso (erro 403)."]);
}

#[test]
fn series_that_left_the_site_do_not_stop_the_others_of_the_source() {
    let mut works: Vec<FakeWork> = (0..3).map(|at| failing(&format!("Obra {at}"), "HTTP error 404")).collect();
    works.push(fake_work("Viva", &["Ação"], &["Ação"]));
    let fake = FakeSuwayomi::new(works, Duration::ZERO);
    let (_dir, core) = core_following(&fake);
    sources::refresh_following(&core, None).unwrap();
    assert!(was_checked(&core, "Viva"));
    assert!(sync_notices(&core)[0].starts_with("3 obras"));
}

#[test]
fn the_background_check_warns_about_a_passing_failure_only_when_it_does_not_pass() {
    let fake = FakeSuwayomi::new(vec![failing("Instável", "HTTP error 503"), fake_work("Firme", &["Ação"], &["Ação"])], Duration::ZERO);
    let (_dir, core) = core_following(&fake);
    let go = Arc::new(std::sync::atomic::AtomicBool::new(false));

    assert_eq!(sources::check_following(&core, &go, false).unwrap(), sources::FollowCheck::TryAgain);
    assert!(sync_notices(&core).is_empty());
    let firm = fake.works.lock().unwrap()[1].remote_id();
    assert_eq!(fake.checks_of(&firm), 1);

    fake.works.lock().unwrap()[0].failure = None;
    assert_eq!(sources::check_following(&core, &go, false).unwrap(), sources::FollowCheck::Done);
    assert!(sync_notices(&core).is_empty(), "a segunda tentativa respondeu");
    assert_eq!(fake.checks_of(&firm), 1, "a que já tinha respondido não é perguntada de novo");

    core.db().execute("UPDATE online_series SET last_checked_at = 1 WHERE title = 'Instável'", []).unwrap();
    fake.works.lock().unwrap()[0].failure = Some("HTTP error 503".into());
    assert_eq!(sources::check_following(&core, &go, true).unwrap(), sources::FollowCheck::Done);
    assert_eq!(sync_notices(&core), ["Instável não pôde ser verificada. O site está com problema agora (erro 503)."]);
}

#[test]
fn an_interrupted_background_check_is_not_a_failure_of_the_source() {
    let works: Vec<FakeWork> = (0..3).map(|at| fake_work(&format!("Obra {at}"), &["Ação"], &["Ação"])).collect();
    let fake = FakeSuwayomi::new(works, Duration::from_millis(400));
    let (_dir, core) = core_following(&fake);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    std::thread::scope(|scope| {
        let check = scope.spawn(|| sources::check_following(&core, &stop, true).unwrap());
        while fake.checks() == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.store(true, Ordering::SeqCst);
        assert_eq!(check.join().unwrap(), sources::FollowCheck::TryAgain);
    });
    assert!(sync_notices(&core).is_empty());
    assert!(fake.checks() < 3, "o que faltava ficou para a próxima vez");
}

#[test]
fn a_classified_series_is_not_asked_about_again() {
    let fake = FakeSuwayomi::new(vec![fake_work("Segura", &[], &["Ação"]), fake_work("Sem gêneros", &[], &[])], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    bridged_list(&core);
    assert_eq!(fake.checks(), 2);
    assert_eq!(titles(&bridged_list(&core)), ["Segura", "Sem gêneros"]);
    assert_eq!(fake.checks(), 2, "nem a que a fonte não classifica volta a ser consultada");
}

#[test]
fn a_list_that_brings_genres_needs_no_extra_call() {
    let fake = FakeSuwayomi::new(vec![fake_work("Com gêneros", &["Ação"], &["Ação"]), fake_work("Adulta", &["Hentai"], &["Hentai"])], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let page = bridged_list(&core);
    assert_eq!(titles(&page), ["Com gêneros", "Adulta"]);
    assert_eq!(fake.checks(), 0);
    assert_eq!(page.results[0].genres, ["Ação"]);
}

#[test]
fn a_series_that_could_not_be_checked_waits_and_is_tried_again() {
    let mut failing = fake_work("Falhou", &[], &["Ação"]);
    failing.failure = Some("HTTP error 500".into());
    let fake = FakeSuwayomi::new(vec![fake_work("Boa", &[], &["Ação"]), failing], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);

    let page = bridged_list(&core);
    assert_eq!(titles(&page), ["Boa"], "sem saber os gêneros, ainda não dá para descartar sexualização de menores");
    assert_eq!(page.unverified, 1);
    fake.works.lock().unwrap()[1].failure = None;
    assert_eq!(titles(&bridged_list(&core)), ["Boa", "Falhou"]);
}

#[test]
fn a_source_whose_checks_all_fail_says_so_and_stops_trying() {
    let failing = |message: &str, count: usize| (0..count).map(|at| FakeWork { title: format!("Obra {at}"), failure: Some(message.to_string()), ..Default::default() }).collect::<Vec<_>>();

    let fake = FakeSuwayomi::new(failing("HTTP error 503", 30), Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    assert_eq!(code(sources::popular(&core, BRIDGED, BRIDGED_SOURCE, 1, None, None)), "source_error");
    assert!(fake.checks() < 10, "um site fora do ar não recebe uma consulta por obra: {}", fake.checks());

    let fake = FakeSuwayomi::new(failing("Cloudflare bypass currently disabled", 30), Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    assert_eq!(code(sources::popular(&core, BRIDGED, BRIDGED_SOURCE, 1, None, None)), "source_protected");
    assert!(fake.checks() < 10, "{}", fake.checks());
}

#[test]
fn a_few_failures_along_the_way_do_not_hide_the_rest_of_the_list() {
    let works: Vec<FakeWork> = (1..=40)
        .map(|at| {
            let mut work = fake_work(&format!("Obra {at}"), &[], &["Ação"]);
            work.failure = (at % 8 == 0).then(|| "HTTP error 500".to_string());
            work
        })
        .collect();
    let fake = FakeSuwayomi::new(works, Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let page = bridged_list(&core);
    assert_eq!(page.results.len(), 35);
    assert_eq!(page.unverified, 5);
    assert_eq!(fake.checks(), 40, "só falhas seguidas param as consultas");
}

#[test]
fn leaving_the_screen_stops_the_checks_and_keeps_what_was_answered() {
    let works = (0..24).map(|at| fake_work(&format!("Obra {at}"), &[], &["Ação"])).collect();
    let fake = FakeSuwayomi::new(works, Duration::from_millis(150));
    let (_dir, core) = core_with_bridge(&fake);
    let cancel = core.requests.begin("lista");
    let flag = core.clone();
    // Sai da tela assim que a primeira resposta estiver guardada.
    std::thread::spawn(move || {
        while flag.db().query_row("SELECT count(*) FROM online_series WHERE classification = 'known'", [], |r| r.get::<_, i64>(0)).unwrap() == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        flag.requests.cancel("lista");
    });
    assert_eq!(code(sources::popular(&core, BRIDGED, BRIDGED_SOURCE, 1, None, Some(&cancel))), "extension_cancelled");
    core.requests.end("lista");
    let asked = fake.checks();
    assert!(asked < 24, "{asked}");
    let answered: Vec<String> = {
        let conn = core.db();
        let mut known = conn.prepare("SELECT remote_id FROM online_series WHERE classification = 'known'").unwrap();
        known.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert!(!answered.is_empty());

    assert_eq!(bridged_list(&core).results.len(), 24);
    for remote_id in answered {
        assert_eq!(fake.checks_of(&remote_id), 1, "só pergunta o que faltou: {remote_id}");
    }
}

// Rode com `--nocapture` para ver os tempos. A demora é simulada: num site de verdade depende dele e dos limites da extensão.
#[test]
fn checking_a_list_costs_time_only_on_the_first_visit() {
    const WORKS: u32 = 30;
    let delay = Duration::from_millis(150);
    let works = (0..WORKS).map(|at| fake_work(&format!("Obra {at}"), &[], &["Ação"])).collect();
    let fake = FakeSuwayomi::new(works, delay);
    let (_dir, core) = core_with_bridge(&fake);

    let started = Instant::now();
    assert_eq!(bridged_list(&core).results.len(), WORKS as usize);
    let first = started.elapsed();
    let started = Instant::now();
    assert_eq!(bridged_list(&core).results.len(), WORKS as usize);
    let second = started.elapsed();
    println!("{WORKS} obras, {delay:?} por consulta: primeira visita {first:?}, segunda {second:?}");

    assert_eq!(fake.checks(), WORKS as usize, "a segunda visita não consulta nada");
    assert!(first >= delay * (WORKS / 4), "no máximo 4 consultas ao mesmo tempo: {first:?}");
    assert!(first < delay * WORKS * 3 / 4, "as consultas correm em paralelo: {first:?}");
}

#[test]
fn a_series_that_sexualizes_minors_never_appears() {
    let works = vec![fake_work("Comum", &[], &["Ação"]), fake_work("Obra Lolicon", &[], &["Ação"]), fake_work("Pelo gênero nos detalhes", &[], &["Loli"]), fake_work("Pelo gênero na lista", &["Shota"], &["Ação"])];
    let blocked = ["Obra Lolicon", "Pelo gênero nos detalhes", "Pelo gênero na lista"];
    let fake = FakeSuwayomi::new(works, Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);

    for _ in 0..2 {
        let page = bridged_list(&core);
        assert_eq!(titles(&page), ["Comum"]);
        for title in blocked {
            assert_eq!(stored_id(&core, title), None, "{title} não fica no banco");
        }
    }
    let kept: i64 = core.db().query_row("SELECT count(*) FROM blocked_series", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 3);
    assert_eq!(fake.checks(), 2, "só a comum e a do gênero nos detalhes, e uma vez cada");
}

#[test]
fn a_native_source_is_checked_by_title_too() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let page = sources::search(&core, EXT, "livre", "Lolicon", 1, None, None).unwrap();
    assert!(page.results.is_empty());
    assert_eq!(stored_id(&core, "Lolicon 1"), None);
}

#[test]
fn opening_a_series_that_turned_out_to_sexualize_minors_removes_it() {
    let fake = FakeSuwayomi::new(vec![fake_work("Obra", &[], &["Ação"])], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let id = bridged_list(&core).results[0].id;
    sources::set_favorite(&core.db(), id, true).unwrap();
    assert!(sources::cover(&core, id).unwrap().is_some());
    let cover = core.paths.covers.join(format!("online-{id}.jpg"));
    assert!(cover.exists());

    fake.works.lock().unwrap()[0].details = vec!["Loli".into()];
    assert_eq!(code(sources::open_series(&core, id, None)), "series_blocked");
    assert_eq!(code(sources::card(&core.db(), id)), "series_not_found");
    assert!(!cover.exists());
    assert_eq!(sources::cover(&core, id).unwrap(), None);
    assert!(bridged_list(&core).results.is_empty(), "e não volta pela lista");
}

#[test]
fn what_was_stored_before_is_removed_at_startup_without_touching_the_rest() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let conn = core.db();
    conn.execute_batch(
        "INSERT INTO online_series (id, extension_id, source_id, remote_id, title, genres, favorite, classification, created_at, updated_at) VALUES
            (1, 'e', 's', 'titulo', 'Obra Lolicon', '[]', 1, 'known', 1, 1),
            (2, 'e', 's', 'genero', 'Obra', '[\"Shota\"]', 1, 'known', 1, 1),
            (3, 'e', 's', 'comum', 'Comum', '[\"Ação\"]', 1, 'known', 1, 1);
         INSERT INTO online_chapters (id, series_id, remote_id, title, sort_order, file_path) VALUES (1, 1, 'cap', 'Cap', 0, 'capitulo.cbz');
         INSERT INTO chapter_downloads (id, chapter_id, status, created_at, updated_at) VALUES (1, 1, 'paused', 1, 1);",
    )
    .unwrap();
    let cover = core.paths.covers.join("online-1.jpg");
    std::fs::write(&cover, b"capa").unwrap();
    let partial = core.paths.data_dir.join("downloads/tmp/1");
    std::fs::create_dir_all(&partial).unwrap();
    std::fs::write(partial.join("0001.png"), b"pagina").unwrap();

    assert_eq!(sources::forget_blocked(&core, &conn).unwrap(), 2);
    let left: Vec<String> = sources::library_series(&conn).unwrap().into_iter().map(|series| series.title).collect();
    assert_eq!(left, ["Comum"]);
    assert!(!cover.exists() && !partial.exists(), "nem capa nem páginas soltas ficam no disco");
    let downloads: i64 = conn.query_row("SELECT count(*) FROM chapter_downloads", [], |r| r.get(0)).unwrap();
    assert_eq!(downloads, 0);
    assert_eq!(sources::forget_blocked(&core, &conn).unwrap(), 0);
}

#[test]
fn a_series_without_genres_appears_on_every_screen() {
    let fake = FakeSuwayomi::new(vec![fake_work("Sem gêneros", &[], &[])], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let folder = library::create_collection(&core.db(), "Pasta").unwrap();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();

    let id = bridged_list(&core).results[0].id;
    assert!(sources::open_series(&core, id, None).is_ok());
    assert!(sources::cover(&core, id).unwrap().is_some());
    sources::set_favorite(&core.db(), id, true).unwrap();
    sources::set_following(&core.db(), id, true).unwrap();
    sources::set_series_collections(&mut core.db(), id, &[folder]).unwrap();

    assert_eq!(sources::library_series(&core.db()).unwrap().len(), 1);
    assert_eq!(sources::list_following(&core.db()).unwrap().len(), 1);
    assert_eq!(library::list_collections(&core.db()).unwrap()[0].comic_count, 1);
}

#[test]
fn details_that_stop_bringing_genres_do_not_take_away_a_classification() {
    let fake = FakeSuwayomi::new(vec![fake_work("Obra", &[], &["Ação"])], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let id = bridged_list(&core).results[0].id;
    fake.works.lock().unwrap()[0].details.clear();
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!(view.series.genres, ["Ação"]);
    assert_eq!(titles(&bridged_list(&core)), ["Obra"]);
}

// ---------------------------------------------------------------------------
// Do número antigo do Mihon ao endereço
// ---------------------------------------------------------------------------

/// Uma obra como o PC registrava até a 0.15: com os números do banco do componente, os três primeiros capítulos lidos,
/// o quarto no meio, um marcador nele e o quinto baixado.
fn numbered_series(core: &Core, number: u64, title: &str, chapters: &[u32]) -> i64 {
    let mut conn = core.db();
    conn.execute(
        "INSERT INTO online_series (extension_id, source_id, remote_id, title, cover_url, classification, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'known', 1, 1)",
        rusqlite::params![BRIDGED, BRIDGED_SOURCE, number.to_string(), title, format!("/api/v1/manga/{number}/thumbnail")],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    let mut ids = Vec::new();
    for (at, chapter) in chapters.iter().enumerate() {
        conn.execute(
            "INSERT INTO online_chapters (series_id, remote_id, title, number, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![id, fake_chapter_number(number, at).to_string(), format!("Capítulo {chapter}"), chapter.to_string(), at as i64],
        )
        .unwrap();
        ids.push(conn.last_insert_rowid());
    }
    sources::set_favorite(&conn, id, true).unwrap();
    let folder = library::create_collection(&conn, &format!("Pasta de {title}")).unwrap();
    sources::add_series_to_collection(&mut conn, folder, &[id]).unwrap();
    reading::set_read(&mut conn, &ids[..3], true).unwrap();
    sources::save_chapter_progress(&conn, ids[3], 7, 20, 0.5).unwrap();
    conn.execute("INSERT INTO bookmarks (chapter_id, page_index, created_at) VALUES (?1, 7, 1)", [ids[3]]).unwrap();
    conn.execute("UPDATE online_chapters SET file_path = 'cinco.cbz' WHERE id = ?1", [ids[4]]).unwrap();
    id
}

/// Tudo o que a pessoa tem numa obra, sem os identificadores da fonte.
fn kept(core: &Core, id: i64) -> Value {
    let conn = core.db();
    let mut rows = conn
        .prepare(
            "SELECT c.id, c.title, c.completed_at, c.file_path, q.page_index, q.page_count, (SELECT count(*) FROM bookmarks b WHERE b.chapter_id = c.id)
               FROM online_chapters c LEFT JOIN chapter_progress q ON q.chapter_id = c.id WHERE c.series_id = ?1 ORDER BY c.id",
        )
        .unwrap();
    let chapters: Vec<Value> = rows
        .query_map([id], |r| Ok(json!([r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<i64>>(4)?, r.get::<_, Option<i64>>(5)?, r.get::<_, i64>(6)?])))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let folders: i64 = conn.query_row("SELECT count(*) FROM series_collections WHERE series_id = ?1", [id], |r| r.get(0)).unwrap();
    let favorite: bool = conn.query_row("SELECT favorite FROM online_series WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    json!({ "chapters": chapters, "folders": folders, "favorite": favorite })
}

fn remote_ids(core: &Core, id: i64) -> (String, Vec<String>) {
    let conn = core.db();
    let series = conn.query_row("SELECT remote_id FROM online_series WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    let mut statement = conn.prepare("SELECT remote_id FROM online_chapters WHERE series_id = ?1 ORDER BY sort_order, id").unwrap();
    let chapters = statement.query_map([id], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    (series, chapters)
}

fn notice_count(core: &Core) -> i64 {
    core.db().query_row("SELECT count(*) FROM notifications", [], |r| r.get(0)).unwrap()
}

#[test]
fn the_library_of_this_pc_gets_addresses_and_keeps_everything() {
    let farol = work_with_chapters("Farol", 1..=6);
    let fake = FakeSuwayomi::numbered_from(45, vec![farol.clone()], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let id = numbered_series(&core, fake.number(&farol), "Farol", &[1, 2, 3, 4, 5, 6]);
    sources::set_following(&core.db(), id, true).unwrap();
    core.db()
        .execute("INSERT INTO mal_links (extension_id, source_id, remote_id, mal_id, origin, linked_at) VALUES (?1, ?2, '45', 7, 'manual', 1)", [BRIDGED, BRIDGED_SOURCE])
        .unwrap();
    // Só passou numa lista, e o número não existe mais no componente: não há o que guardar.
    core.db().execute("INSERT INTO online_series (extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (?1, ?2, '999', 'Vista', 1, 1)", [BRIDGED, BRIDGED_SOURCE]).unwrap();
    // Também de número desconhecido e fora da biblioteca, mas com um download na fila.
    core.db()
        .execute_batch(&format!(
            "INSERT INTO online_series (id, extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (900, '{BRIDGED}', '{BRIDGED_SOURCE}', '998', 'Baixando', 1, 1);
             INSERT INTO online_chapters (id, series_id, remote_id, title, sort_order) VALUES (900, 900, '9980', 'Capítulo 1', 0);
             INSERT INTO chapter_downloads (id, chapter_id, status, created_at, updated_at) VALUES (900, 900, 'paused', 1, 1);"
        ))
        .unwrap();
    let before = kept(&core, id);

    identity::settle(&core).unwrap();
    assert!(stored_id(&core, "Baixando").is_some());
    assert_eq!(kept(&core, id), before);
    let (series, chapters) = remote_ids(&core, id);
    assert_eq!(series, farol.remote_id());
    assert_eq!(chapters, (1..=6).map(|n| format!("{}/{n}", farol.remote_id())).collect::<Vec<_>>());
    assert_eq!(stored_id(&core, "Vista"), None);
    let link: String = core.db().query_row("SELECT remote_id FROM mal_links WHERE mal_id = 7", [], |r| r.get(0)).unwrap();
    assert_eq!(link, series);
    assert_eq!(fake.checks(), 0, "a conversão não consulta nenhuma fonte");

    // A obra abre, lê e mostra a capa pelo endereço, sem capítulo novo de mentira nem obra em dobro em Explorar.
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!((view.source_error, view.chapters.len()), (None, 6));
    assert_eq!(kept(&core, id), before);
    assert_eq!(notice_count(&core), 0);
    assert_eq!(sources::open_chapter(&core, view.chapters[5].id, None).unwrap().page_count, 1);
    assert!(sources::cover(&core, id).unwrap().is_some());
    assert_eq!(bridged_list(&core).results.iter().map(|series| series.id).collect::<Vec<_>>(), [id]);
}

#[test]
fn a_number_that_belongs_to_another_series_here_is_not_converted_to_it() {
    // O backup é de outro PC: aqui o número 45 é de "Outra".
    let (other, farol) = (work_with_chapters("Outra", 900..=910), work_with_chapters("Farol", 1..=6));
    let fake = FakeSuwayomi::numbered_from(45, vec![other.clone(), farol.clone()], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let id = numbered_series(&core, fake.number(&other), "Farol", &[1, 2, 3, 4, 5]);
    let before = kept(&core, id);

    assert_eq!(sources::cover(&core, id).unwrap(), None, "a capa do número 45 seria a de Outra");
    identity::settle(&core).unwrap();
    assert_eq!(remote_ids(&core, id).0, "45", "sem conferir, fica como estava");
    assert_eq!(kept(&core, id), before);

    // Ao abrir, ela é procurada na fonte pelo título, e os capítulos casam pelo número. O 6 é novo de verdade.
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!((view.source_error.as_deref(), view.series.title.as_str(), view.chapters.len()), (None, "Farol", 6));
    assert_eq!(remote_ids(&core, id).0, farol.remote_id());
    let after = kept(&core, id);
    assert_eq!(after["chapters"].as_array().unwrap()[..5], before["chapters"].as_array().unwrap()[..]);
    assert_eq!(after["folders"], before["folders"]);
    assert_eq!(stored_id(&core, "Outra"), None);
}

#[test]
fn a_backup_restored_on_another_pc_finds_its_series_again() {
    use prancha_core::backup;
    let farol = work_with_chapters("Farol", 1..=6);
    let old = FakeSuwayomi::numbered_from(45, vec![farol.clone()], Duration::ZERO);
    let (dir, core) = core_with_bridge(&old);
    let id = numbered_series(&core, old.number(&farol), "Farol", &[1, 2, 3, 4, 5, 6]);
    let before = kept(&core, id);
    let file = dir.path().join("meu.prancha-backup");
    backup::export(&core.paths.db, dir.path(), &file, "0.15.0").unwrap();

    let other = tempfile::tempdir().unwrap();
    drop(Core::init(other.path().to_path_buf(), Arc::new(|_, _| {})).unwrap());
    backup::prepare_restore(other.path(), &backup::Source::File { path: file.display().to_string() }).unwrap();
    backup::apply_pending(other.path());
    let core = Arc::new(Core::init(other.path().to_path_buf(), Arc::new(|_, _| {})).unwrap());
    let new = FakeSuwayomi::numbered_from(45, vec![work_with_chapters("Outra", 900..=910), farol.clone()], Duration::ZERO);
    suwayomi::attach(&core, &new.server.base).unwrap();

    // Abrir direto o capítulo que estava no meio também serve: não precisa passar pela página da obra.
    let chapter = before["chapters"][3][0].as_i64().unwrap();
    let session = sources::open_chapter(&core, chapter, None).unwrap();
    assert_eq!(session.series_title, "Farol");
    assert_eq!(remote_ids(&core, id).0, farol.remote_id());
    let after = kept(&core, id);
    for (was, now) in before["chapters"].as_array().unwrap().iter().zip(after["chapters"].as_array().unwrap()) {
        assert_eq!((&was[1], &was[2], &was[4], &was[6]), (&now[1], &now[2], &now[4], &now[6]));
    }
    assert_eq!((&after["folders"], &after["favorite"]), (&before["folders"], &before["favorite"]));
}

#[test]
fn a_series_that_cannot_be_told_apart_waits_as_it_was() {
    let same = |path: &str, chapters| FakeWork { path: path.into(), ..work_with_chapters("Farol", chapters) };
    for works in [vec![same("a", 1..=6), same("b", 1..=6)], vec![same("a", 50..=60)], vec![work_with_chapters("Farol Alto", 1..=6)], vec![]] {
        let count = works.len();
        let fake = FakeSuwayomi::new(works, Duration::ZERO);
        let (_dir, core) = core_with_bridge(&fake);
        let id = numbered_series(&core, 45, "Farol", &[1, 2, 3, 4, 5]);
        let before = kept(&core, id);
        let view = sources::open_series(&core, id, None).unwrap();
        assert!(view.source_error.is_some_and(|error| error.contains("Trocar de fonte")), "{count}");
        assert_eq!((remote_ids(&core, id).0.as_str(), kept(&core, id)), ("45", before));
    }
    // Duas com o mesmo título, e só uma tem os capítulos: é ela.
    let right = same("b", 1..=6);
    let fake = FakeSuwayomi::new(vec![same("a", 50..=60), right.clone(), same("c", 1..=2)], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let id = numbered_series(&core, 45, "Farol", &[1, 2, 3, 4, 5]);
    assert_eq!(sources::open_series(&core, id, None).unwrap().source_error, None);
    assert_eq!(remote_ids(&core, id).0, right.remote_id());
}

#[test]
fn a_series_already_stored_with_its_address_becomes_one_with_the_old_one() {
    let farol = work_with_chapters("Farol", 1..=6);
    let fake = FakeSuwayomi::numbered_from(45, vec![farol.clone()], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    let twin = bridged_list(&core).results[0].id;
    let view = sources::open_series(&core, twin, None).unwrap();
    let chapter = |n: usize| view.chapters.iter().find(|chapter| chapter.title == format!("Capítulo {n}")).unwrap().id;
    // Na outra cópia: o 5 lido, o 4 mais adiante e o 6 baixado.
    reading::set_read(&mut core.db(), &[chapter(5)], true).unwrap();
    sources::set_following(&core.db(), twin, true).unwrap();
    core.db().execute("UPDATE online_chapters SET file_path = 'seis.cbz' WHERE id = ?1", [chapter(6)]).unwrap();

    let id = numbered_series(&core, 45, "Farol", &[1, 2, 3, 4, 5]);
    std::thread::sleep(Duration::from_millis(5));
    sources::save_chapter_progress(&core.db(), chapter(4), 12, 20, 0.1).unwrap();
    // A lista anterior já encerrou a conversão desta abertura do app: abrir a obra pede a dela.
    assert_eq!(sources::open_series(&core, id, None).unwrap().source_error, None);

    assert_eq!(code(sources::card(&core.db(), twin)), "series_not_found");
    let after = kept(&core, id);
    let row = |n: usize| after["chapters"].as_array().unwrap().iter().find(|row| row[1] == json!(format!("Capítulo {n}"))).unwrap().clone();
    assert_eq!(after["chapters"].as_array().unwrap().len(), 6);
    assert!((1..=3).chain([5]).all(|n| row(n)[2].is_i64()), "{after}");
    assert_eq!((row(4)[4].clone(), row(4)[6].clone()), (json!(12), json!(1)), "a posição mais nova, com o marcador daqui");
    assert_eq!((row(5)[3].clone(), row(6)[3].clone()), (json!("cinco.cbz"), json!("seis.cbz")));
    let flags: (bool, bool) = core.db().query_row("SELECT favorite, following FROM online_series WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(flags, (true, true));
}

#[test]
fn a_series_known_only_by_its_address_opens_on_this_pc() {
    // Veio da sincronização: o componente nunca viu a obra.
    let farol = work_with_chapters("Farol", 1..=6);
    let fake = FakeSuwayomi::new(vec![farol.clone()], Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    core.db()
        .execute(
            "INSERT INTO online_series (extension_id, source_id, remote_id, title, cover_url, favorite, created_at, updated_at) VALUES (?1, ?2, ?3, 'Farol', ?4, 1, 1, 1)",
            [BRIDGED, BRIDGED_SOURCE, &farol.remote_id(), &format!("{BRIDGED_SOURCE}:capa https://exemplo.com/c.jpg")],
        )
        .unwrap();
    let id = stored_id(&core, "Farol").unwrap();
    assert!(sources::cover(&core, id).unwrap().is_some(), "a capa que o Android guardou");
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!((view.source_error, view.chapters.len()), (None, 6));
    let chapter = view.chapters[0].id;
    core.db().execute("UPDATE online_chapters SET remote_id = ?2 WHERE id = ?1", rusqlite::params![chapter, format!("{}/sumiu", farol.remote_id())]).unwrap();
    assert_eq!(code(sources::open_chapter(&core, chapter, None)), "chapter_gone");
}

/// Com o Suwayomi de verdade e a fonte Local dele, sem internet: `PRANCHA_SUWAYOMI_URL` é o endereço do servidor no ar, sem
/// senha, e `PRANCHA_SUWAYOMI_LOCAL` a pasta de obras locais dele.
#[test]
#[ignore = "precisa de um Suwayomi no ar"]
fn a_real_suwayomi_converts_registers_and_reads_by_address() {
    let (Ok(url), Ok(folder)) = (std::env::var("PRANCHA_SUWAYOMI_URL"), std::env::var("PRANCHA_SUWAYOMI_LOCAL")) else { return };
    let tag = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    let place = |title: &str| {
        for chapter in 1..=5 {
            let path = std::path::Path::new(&folder).join(title).join(format!("Capitulo {chapter}"));
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("001.png"), common::png(40, 60, chapter)).unwrap();
        }
    };
    let (known, unseen) = (format!("Farol {tag}"), format!("Aurora {tag}"));
    place(&known);
    let fake = FakeSuwayomi::new(Vec::new(), Duration::ZERO);
    let (_dir, core) = core_with_bridge(&fake);
    suwayomi::attach(&core, &url).unwrap();
    core.db().execute("UPDATE extension_sources SET source_id = '0'", []).unwrap();
    let found = sources::search(&core, BRIDGED, "0", &known, 1, None, None).unwrap();
    let id = found.results[0].id;
    let view = sources::open_series(&core, id, None).unwrap();
    assert_eq!((view.source_error, view.chapters.len()), (None, 5));
    let addressed = remote_ids(&core, id);
    assert!(addressed.0.starts_with("0:") && addressed.1.iter().all(|remote| remote.starts_with("0:")), "{addressed:?}");
    let read = view.chapters[1].id;
    reading::set_read(&mut core.db(), &[read], true).unwrap();
    let before = kept(&core, id);

    // De volta aos números deste servidor, como a 0.15 guardava.
    let numbers: Vec<i64> = (1..=500).collect();
    let work = suwayomi::works_by_number(&core, &numbers).unwrap().unwrap().into_iter().find(|work| work.remote_id == addressed.0).unwrap();
    core.db().execute("UPDATE online_series SET remote_id = ?2 WHERE id = ?1", rusqlite::params![id, work.number.to_string()]).unwrap();
    for (number, chapter) in suwayomi::chapters_by_number(&core, &work).unwrap() {
        core.db().execute("UPDATE online_chapters SET remote_id = ?2 WHERE remote_id = ?1", rusqlite::params![chapter.chapter.id, number.to_string()]).unwrap();
    }
    assert!(remote_ids(&core, id).1.iter().all(|remote| !remote.contains(':')));
    // A conversão desta abertura já passou: o app abre de novo.
    let core = {
        let data = core.paths.data_dir.clone();
        drop(core);
        Arc::new(Core::init(data, Arc::new(|_, _| {})).unwrap())
    };
    suwayomi::attach(&core, &url).unwrap();
    identity::settle(&core).unwrap();
    assert_eq!((remote_ids(&core, id), kept(&core, id)), (addressed, before));
    let session = sources::open_chapter(&core, read, None).unwrap();
    assert_eq!(session.page_count, 1);
    assert!(!sources::chapter_page(&core, read, 0).unwrap().0.is_empty());

    // Uma obra que este servidor nunca viu, como a que chega pela sincronização.
    place(&unseen);
    core.db()
        .execute("INSERT INTO online_series (extension_id, source_id, remote_id, title, favorite, created_at, updated_at) VALUES (?1, '0', ?2, ?3, 1, 1, 1)", [BRIDGED, &format!("0:{unseen}"), &unseen])
        .unwrap();
    let view = sources::open_series(&core, stored_id(&core, &unseen).unwrap(), None).unwrap();
    assert_eq!((view.source_error, view.chapters.len()), (None, 5));
    assert!(!sources::chapter_page(&core, view.chapters[0].id, 0).unwrap().0.is_empty());
}

// ---------------------------------------------------------------------------
// Downloads
// ---------------------------------------------------------------------------

/// Servidor de páginas: `/n.png` responde a imagem `n`. Cada página tem conteúdo próprio.
fn pages_server() -> http::Server {
    serve(|seen| {
        let number = seen.path.trim_start_matches('/').trim_end_matches(".png").parse::<u8>().unwrap_or(0);
        Reply::ok(common::png(40, 60, number.wrapping_mul(13))).header("Content-Type", "image/png")
    })
}

/// Registra um capítulo cujo identificador remoto já diz à extensão quais páginas informar.
fn chapter(core: &Core, series: &str, remote: &str) -> i64 {
    let conn = core.db();
    conn.execute(
        "INSERT INTO online_series (extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (?1, 'livre', ?2, ?2, 1, 1) ON CONFLICT DO NOTHING",
        rusqlite::params![EXT, series],
    )
    .unwrap();
    let series_id: i64 = conn.query_row("SELECT id FROM online_series WHERE remote_id = ?1", [series], |r| r.get(0)).unwrap();
    conn.execute("INSERT INTO online_chapters (series_id, remote_id, title, number, sort_order) VALUES (?1, ?2, 'Capítulo 1', '1', 0)", rusqlite::params![series_id, remote]).unwrap();
    conn.last_insert_rowid()
}

fn wait_until(core: &Core, id: i64, statuses: &[&str]) -> downloads::DownloadView {
    let give_up = Instant::now() + Duration::from_secs(30);
    loop {
        let view = downloads::get(&core.db(), id).unwrap();
        if statuses.contains(&view.status.as_str()) {
            return view;
        }
        assert!(Instant::now() < give_up, "download {id} parou em {view:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn entry_names(path: &str) -> Vec<String> {
    let file = std::fs::File::open(path).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    (0..archive.len()).map(|i| archive.by_index(i).unwrap().name().unwrap().to_string()).collect()
}

fn downloaded(core: &Arc<Core>, chapter_id: i64) -> downloads::DownloadView {
    let ids = downloads::enqueue(core, &[chapter_id]).unwrap();
    wait_until(core, ids[0], &["completed", "failed", "cancelled", "paused"])
}

#[test]
fn a_chapter_becomes_a_valid_cbz_in_the_library() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    let view = downloaded(&core, chapter_id);
    assert_eq!((view.status.as_str(), view.pages_done, view.pages_total), ("completed", 3, 3), "{view:?}");
    assert!(view.bytes > 0);

    let comic_id = view.comic_id.expect("entrou na biblioteca");
    let info = library::file_info(&core.db(), comic_id).unwrap();
    assert_eq!(info.format, "cbz");
    assert!(info.path.contains("downloads"));
    assert_eq!(entry_names(&info.path), ["0001.png", "0002.png", "0003.png", "ComicInfo.xml"]);

    let comic = library::summary(&core.db(), comic_id).unwrap();
    assert_eq!(comic.series.as_deref(), Some("obra"));
    assert_eq!(comic.page_count, Some(3));

    let (bytes, mime) = core.pages.read_page(&info, 0).unwrap();
    assert_eq!(mime, "image/png");
    assert_eq!(bytes, common::png(40, 60, 0));

    let origin = sources::comic_origin(&core.db(), comic_id).unwrap().unwrap();
    assert_eq!((origin.series_title.as_str(), origin.chapter_title.as_str()), ("obra", "Capítulo 1"));
    assert!(!core.paths.data_dir.join("downloads/tmp").join(view.id.to_string()).exists(), "o temporário sai");

    let chapters = sources::chapters_of(&core.db(), view.series_id).unwrap();
    assert_eq!((chapters[0].state.as_str(), chapters[0].comic_id), ("offline", Some(comic_id)));
}

// ---------------------------------------------------------------------------
// Leitura online
// ---------------------------------------------------------------------------

#[test]
fn a_chapter_is_read_page_by_page_without_downloading_anything() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));

    let session = sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!((session.page_count, session.start.page_index, session.comic_id), (3, 0, None));
    assert_eq!(session.series_title, "obra");
    assert!(server.seen().is_empty(), "abrir só pede a lista de páginas");

    let (bytes, mime) = sources::chapter_page(&core, chapter_id, 1).unwrap();
    assert_eq!((bytes, mime), (common::png(40, 60, 13), "image/png"));
    assert_eq!(server.seen().iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), ["/1.png"], "só a página pedida");
    assert_eq!(code(sources::chapter_page(&core, chapter_id, 3)), "page_not_found");

    assert!(!core.paths.data_dir.join("downloads").exists(), "ler não baixa nada");
    let comics: i64 = core.db().query_row("SELECT count(*) FROM comics", [], |r| r.get(0)).unwrap();
    assert_eq!(comics, 0, "ler não coloca nada na biblioteca");
}

#[test]
fn next_and_previous_follow_the_reading_order_whatever_the_order_on_screen() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let first = chapter(&core, "obra", &format!("{}|0", server.base));
    let second = chapter(&core, "obra", &format!("{}|0,1", server.base));
    let third = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    let conn = core.db();
    for (id, order) in [(first, 1), (second, 2), (third, 3)] {
        conn.execute("UPDATE online_chapters SET sort_order = ?2 WHERE id = ?1", [id, order]).unwrap();
    }
    conn.execute("UPDATE online_series SET chapter_sort = 'desc'", []).unwrap();
    drop(conn);

    let open = |id| sources::open_chapter(&core, id, None).unwrap();
    assert_eq!((open(first).previous_id, open(first).next_id), (None, Some(second)));
    assert_eq!((open(second).previous_id, open(second).next_id), (Some(first), Some(third)));
    assert_eq!((open(third).previous_id, open(third).next_id), (Some(second), None));
}

#[test]
fn online_reading_continues_where_it_stopped_and_a_finished_chapter_starts_over() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    let series_id: i64 = core.db().query_row("SELECT series_id FROM online_chapters WHERE id = ?1", [chapter_id], |r| r.get(0)).unwrap();

    sources::save_chapter_progress(&core.db(), chapter_id, 1, 3, 0.5).unwrap();
    let session = sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!((session.start.page_index, session.start.scroll_ratio), (1, 0.5));
    let listed = sources::chapters_of(&core.db(), series_id).unwrap();
    let progress = listed[0].progress.as_ref().unwrap();
    assert_eq!((progress.page_index, progress.page_count), (1, 3));

    sources::save_chapter_progress(&core.db(), chapter_id, 2, 3, 0.0).unwrap();
    assert_eq!(sources::open_chapter(&core, chapter_id, None).unwrap().start.page_index, 2, "sem conclusão, a última página aberta não recomeça");
    reading::complete(&mut core.db(), chapter_id).unwrap();
    assert_eq!(sources::open_chapter(&core, chapter_id, None).unwrap().start.page_index, 0, "concluído, reler começa do início");

    sources::reset_chapter_progress(&core.db(), chapter_id).unwrap();
    assert!(sources::chapters_of(&core.db(), series_id).unwrap()[0].progress.is_none());
    assert_eq!(code(sources::save_chapter_progress(&core.db(), chapter_id, 0, 0, 0.0)), "invalid");
}

#[test]
fn a_series_with_online_progress_is_not_forgotten() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let chapter_id = chapter(&core, "obra", "x|0");
    sources::save_chapter_progress(&core.db(), chapter_id, 0, 3, 0.0).unwrap();
    core.db().execute("UPDATE online_series SET updated_at = 1", []).unwrap();
    assert_eq!(sources::prune_stale(&core, &core.db()).unwrap(), 0);
}

const AVIF: &[u8] = include_bytes!("fixtures/pagina.avif");

#[test]
fn avif_pages_are_read_online_downloaded_and_resumed() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = serve(|_| Reply::ok(AVIF.to_vec()).header("Content-Type", "image/avif"));
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!(sources::chapter_page(&core, chapter_id, 0).unwrap(), (AVIF.to_vec(), "image/avif"));

    // Como se uma página já tivesse vindo antes de o app fechar.
    let now = 1i64;
    core.db().execute("INSERT INTO chapter_downloads (chapter_id, status, created_at, updated_at) VALUES (?1, 'running', ?2, ?2)", [chapter_id, now]).unwrap();
    let id = core.db().last_insert_rowid();
    let temp = core.paths.data_dir.join("downloads/tmp").join(id.to_string());
    std::fs::create_dir_all(&temp).unwrap();
    std::fs::write(temp.join("0001.avif"), AVIF).unwrap();
    let before = server.seen().len();
    downloads::on_startup(&core).unwrap();
    let view = wait_until(&core, id, &["completed", "failed"]);
    assert_eq!(view.status, "completed", "{view:?}");
    assert_eq!(server.seen().len() - before, 2, "a página AVIF salva não foi pedida de novo");

    let info = library::file_info(&core.db(), view.comic_id.unwrap()).unwrap();
    let names = entry_names(&info.path);
    assert!(["0001.avif", "0002.avif", "0003.avif"].iter().all(|name| names.contains(&name.to_string())), "{names:?}");
    let (bytes, mime) = core.pages.read_page(&info, 2).unwrap();
    assert_eq!((bytes, mime), (AVIF.to_vec(), "image/avif"));
}

#[test]
fn a_broken_avif_page_is_refused_as_an_invalid_image() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let mut broken = AVIF.to_vec();
    let ispe = broken.windows(4).position(|w| w == b"ispe").unwrap();
    broken[ispe..ispe + 4].copy_from_slice(b"xxxx");
    let server = serve(move |_| Reply::ok(broken.clone()).header("Content-Type", "image/avif"));
    let view = downloaded(&core, chapter(&core, "obra", &format!("{}|0", server.base)));
    assert_eq!(view.status, "failed");
    assert!(view.error.as_deref().unwrap().contains("Página 1: imagem inválida"), "{view:?}");
    assert_eq!(server.seen().len(), 1, "não é falha passageira");
}

#[test]
fn online_pages_follow_the_same_rules_as_downloads() {
    let (_dir, core, _repo) = core_with_fixture(&["exemplo.com"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "fora", &format!("{}|0", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    assert!(sources::chapter_page(&core, chapter_id, 0).is_err(), "host fora da lista");
    assert!(server.seen().is_empty());

    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = serve(|seen| match seen.path.as_str() {
        "/0.png" => Reply::ok("<html>não é imagem</html>").header("Content-Type", "image/png"),
        _ => Reply::status(500),
    });
    let chapter_id = chapter(&core, "ruim", &format!("{}|0,1", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!(code(sources::chapter_page(&core, chapter_id, 0)), "download_page");
    assert_eq!(code(sources::chapter_page(&core, chapter_id, 1)), "download_network");

    install::set_enabled(&core.db(), EXT, false).unwrap();
    assert!(sources::open_chapter(&core, chapter_id, None).is_err(), "extensão desabilitada não lê");
}

#[test]
fn a_page_list_that_expired_is_asked_again_after_a_failure() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let failing = Arc::new(AtomicBool::new(true));
    let flag = failing.clone();
    let server = serve(move |_| if flag.load(Ordering::Relaxed) { Reply::status(403) } else { Reply::ok(common::png(40, 60, 1)).header("Content-Type", "image/png") });
    let chapter_id = chapter(&core, "obra", &format!("{}|0", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    assert!(sources::chapter_page(&core, chapter_id, 0).is_err());
    failing.store(false, Ordering::Relaxed);
    assert!(sources::chapter_page(&core, chapter_id, 0).is_ok());
}

/// Os arquivos do cache em disco das páginas online.
fn cached_files(core: &Core) -> Vec<std::path::PathBuf> {
    walkdir::WalkDir::new(core.paths.data_dir.join("cache/online")).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| e.into_path()).collect()
}

/// Só as páginas.
fn cached_pages(core: &Core) -> Vec<std::path::PathBuf> {
    cached_files(core).into_iter().filter(|p| p.extension().is_some_and(|x| x == "png")).collect()
}

fn age_files(paths: &[std::path::PathBuf], by: Duration) {
    for path in paths {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(std::time::SystemTime::now() - by).unwrap();
    }
}

#[test]
fn a_page_read_once_comes_from_the_disk_on_the_second_reading() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    for index in 0..3 {
        sources::chapter_page(&core, chapter_id, index).unwrap();
    }
    assert_eq!(server.seen().len(), 3);
    assert_eq!(cached_pages(&core).len(), 3);

    let session = sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!(session.page_count, 3);
    for index in (0..3).rev() {
        let (bytes, mime) = sources::chapter_page(&core, chapter_id, index).unwrap();
        assert_eq!((bytes, mime), (common::png(40, 60, (index as u8).wrapping_mul(13)), "image/png"));
    }
    assert_eq!(server.seen().len(), 3, "a segunda leitura não pede nada à fonte");
    assert!(!core.paths.data_dir.join("downloads").exists(), "o cache não é download");
}

#[test]
fn downloading_a_chapter_read_online_copies_from_the_disk() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    for index in 0..3 {
        sources::chapter_page(&core, chapter_id, index).unwrap();
    }
    let view = downloaded(&core, chapter_id);
    assert_eq!((view.status.as_str(), view.pages_done, view.pages_total), ("completed", 3, 3), "{view:?}");
    assert_eq!(server.seen().len(), 3, "baixar depois de ler não pede nada à fonte");
    let info = library::file_info(&core.db(), view.comic_id.unwrap()).unwrap();
    assert_eq!(core.pages.read_page(&info, 2).unwrap().0, common::png(40, 60, 26));
}

#[test]
fn half_read_chapters_download_the_rest_from_the_source() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    sources::chapter_page(&core, chapter_id, 0).unwrap();
    let view = downloaded(&core, chapter_id);
    assert_eq!((view.status.as_str(), view.pages_done), ("completed", 3), "{view:?}");
    assert_eq!(requests_to(&server, "/0.png"), 1, "a página lida veio do disco");
    assert_eq!(requests_to(&server, "/1.png"), 1);
    assert_eq!(requests_to(&server, "/2.png"), 1);
}

#[test]
fn an_expired_page_is_asked_again_but_still_serves_when_the_source_fails() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let failing = Arc::new(AtomicBool::new(false));
    let flag = failing.clone();
    let server = serve(move |_| if flag.load(Ordering::Relaxed) { Reply::status(503) } else { Reply::ok(common::png(40, 60, 1)).header("Content-Type", "image/png") });
    let chapter_id = chapter(&core, "obra", &format!("{}|0", server.base));
    sources::open_chapter(&core, chapter_id, None).unwrap();
    sources::chapter_page(&core, chapter_id, 0).unwrap();
    age_files(&cached_pages(&core), Duration::from_secs(25 * 60 * 60));
    sources::chapter_page(&core, chapter_id, 0).unwrap();
    assert_eq!(server.seen().len(), 2, "vencida depois de 24 h");

    // Também a lista: o capítulo inteiro foi lido há mais de um dia.
    age_files(&cached_files(&core), Duration::from_secs(25 * 60 * 60));
    failing.store(true, Ordering::Relaxed);
    assert_eq!(sources::chapter_page(&core, chapter_id, 0).unwrap().0, common::png(40, 60, 1), "sem a fonte, a cópia vencida serve");
    assert_eq!(server.seen().len(), 3);
    assert_eq!(core.page_cache.prune(), 1, "a limpeza tira o capítulo vencido");
    assert!(cached_pages(&core).is_empty());
}

#[test]
fn a_blocked_series_takes_its_cached_pages_along() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let kept = chapter(&core, "Comum", &format!("{}|0", server.base));
    let blocked = chapter(&core, "Outra", &format!("{}|0", server.base));
    for id in [kept, blocked] {
        sources::open_chapter(&core, id, None).unwrap();
        sources::chapter_page(&core, id, 0).unwrap();
    }
    assert_eq!(cached_pages(&core).len(), 2);
    // A obra foi lida antes de os detalhes revelarem o que ela é.
    core.db().execute("UPDATE online_series SET title = 'Obra Lolicon' WHERE remote_id = 'Outra'", []).unwrap();
    assert_eq!(sources::forget_blocked(&core, &core.db()).unwrap(), 1);
    assert_eq!(cached_pages(&core).len(), 1, "só a página da obra comum fica");
    assert!(core.page_cache.size() > 0);
    assert!(core.page_cache.clear() > 0);
    assert!(cached_pages(&core).is_empty());
}

#[test]
fn after_a_jump_the_new_page_goes_ahead_of_the_old_neighbors() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let slow = serve(|seen| {
        let number = seen.path.trim_start_matches('/').trim_end_matches(".png").parse::<u8>().unwrap_or(0);
        Reply::ok(common::png(40, 60, number)).header("Content-Type", "image/png").after(Duration::from_millis(250))
    });
    let list = (0..45).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let chapter_id = chapter(&core, "obra", &format!("{}|{list}", slow.base));
    sources::save_chapter_progress(&core.db(), chapter_id, 3, 45, 0.0).unwrap();
    assert_eq!(sources::open_chapter(&core, chapter_id, None).unwrap().start.page_index, 3);

    // Lendo a 3: o leitor pede a página e as vizinhas, mais do que as 4 vagas.
    let started = Instant::now();
    let old: Vec<_> = (3..13)
        .map(|index| {
            let core = core.clone();
            std::thread::spawn(move || sources::chapter_page(&core, chapter_id, index).map(|_| ()).map_err(|e| e.code()))
        })
        .collect();
    std::thread::sleep(Duration::from_millis(60));
    // Salto para a 40.
    sources::focus_page(&core, chapter_id, 40);
    let jumped = Instant::now();
    sources::chapter_page(&core, chapter_id, 40).unwrap();
    let waited = jumped.elapsed();
    let results: Vec<_> = old.into_iter().map(|t| t.join().unwrap()).collect();
    let skipped = results.iter().filter(|r| r.as_ref().err() == Some(&"page_skipped")).count();
    assert_eq!(skipped, 6, "as que ainda esperavam desistem: {results:?}");
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 4, "as que já estavam na fonte terminam: {results:?}");
    // A 40 espera só uma das 4 em andamento terminar, e não as 6 da fila: só 5 pedidos chegam à fonte.
    assert_eq!(slow.seen().len(), 5, "as distantes nem chegaram à fonte");
    assert_eq!(slow.seen().last().unwrap().path, "/40.png");
    // A ordem acima é o que garante a prioridade. O tempo só acusa uma espera presa: num computador cheio, só abrir as
    // conexões já passou de 1,5 s.
    assert!(waited < Duration::from_secs(5), "a 40 esperou {waited:?}");
    println!("salto atendido em {waited:?}, {:?} desde a abertura", started.elapsed());
}

#[test]
fn a_downloaded_chapter_opens_from_the_file_and_keeps_the_online_progress() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    sources::save_chapter_progress(&core.db(), chapter_id, 1, 3, 0.25).unwrap();
    let comic_id = downloaded(&core, chapter_id).comic_id.unwrap();

    install::remove(&core, EXT).unwrap();
    drop(server);
    let session = sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!((session.comic_id, session.page_count, session.start.page_index), (Some(comic_id), 3, 1));
    assert_eq!(sources::chapter_page(&core, chapter_id, 0).unwrap().1, "image/png");

    sources::save_chapter_progress(&core.db(), chapter_id, 2, 3, 0.0).unwrap();
    let page: i64 = core.db().query_row("SELECT page_index FROM reading_progress WHERE comic_id = ?1", [comic_id], |r| r.get(0)).unwrap();
    assert_eq!(page, 2, "o progresso de um capítulo baixado é o da biblioteca");
}

#[test]
fn the_reading_mode_is_remembered_per_series() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0", server.base));
    let session = sources::open_chapter(&core, chapter_id, None).unwrap();
    assert_eq!(session.reader_mode, None);
    sources::set_reader_mode(&core.db(), session.series_id, "webtoon").unwrap();
    assert_eq!(sources::open_chapter(&core, chapter_id, None).unwrap().reader_mode.as_deref(), Some("webtoon"));
    assert_eq!(code(sources::set_reader_mode(&core.db(), session.series_id, "lado")), "bad_request");

    assert_eq!(session.reader_direction, None);
    sources::set_reader_direction(&core.db(), session.series_id, "rtl").unwrap();
    assert_eq!(sources::open_chapter(&core, chapter_id, None).unwrap().reader_direction.as_deref(), Some("rtl"));
    assert_eq!(code(sources::set_reader_direction(&core.db(), session.series_id, "ttb")), "bad_request");
}

#[test]
fn pages_follow_the_declared_order_whatever_the_list_order() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|2,0,1", server.base));
    let view = downloaded(&core, chapter_id);
    assert_eq!(view.status, "completed", "{view:?}");
    let info = library::file_info(&core.db(), view.comic_id.unwrap()).unwrap();
    for (position, number) in [(0usize, 0u8), (1, 1), (2, 2)] {
        assert_eq!(core.pages.read_page(&info, position).unwrap().0, common::png(40, 60, number.wrapping_mul(13)));
    }
}

#[test]
fn repeated_or_missing_positions_fail_the_chapter() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    for (index, order) in ["0,0,1", "0,2", "1,2", ""].iter().enumerate() {
        let chapter_id = chapter(&core, &format!("obra{index}"), &format!("{}|{order}", server.base));
        let view = downloaded(&core, chapter_id);
        assert_eq!(view.status, "failed", "{order}: {view:?}");
        assert!(view.comic_id.is_none());
    }
    assert!(server.seen().is_empty(), "nada foi baixado");
}

#[test]
fn an_invalid_page_fails_and_keeps_only_its_own_saved_pages() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = serve(|seen| match seen.path.as_str() {
        "/0.png" => Reply::ok(common::png(40, 60, 1)).header("Content-Type", "image/png"),
        "/1.png" => Reply::ok("<html>não é imagem</html>").header("Content-Type", "image/png"),
        _ => Reply::status(404),
    });
    let good_server = pages_server();
    let good = downloaded(&core, chapter(&core, "boa", &format!("{}|0,1", good_server.base)));
    assert_eq!(good.status, "completed");
    let good_file = library::file_info(&core.db(), good.comic_id.unwrap()).unwrap().path;

    let view = downloaded(&core, chapter(&core, "ruim", &format!("{}|0,1", server.base)));
    assert_eq!(view.status, "failed");
    assert!(view.error.as_deref().unwrap().contains("Página 2"), "{view:?}");
    assert!(view.comic_id.is_none());
    let temp = core.paths.data_dir.join("downloads/tmp").join(view.id.to_string());
    assert!(temp.join("0001.png").exists(), "a página que veio fica para a próxima tentativa");
    assert_eq!(server.seen().iter().filter(|s| s.path == "/1.png").count(), 1, "o que não é imagem não é pedido de novo");
    assert!(std::path::Path::new(&good_file).exists(), "o concluído continua lá");
    assert!(!core.paths.data_dir.join("downloads/tmp").join(good.id.to_string()).exists(), "o temporário do concluído sai");
}

/// Servidor de páginas em que `/n.png` falha com `status` enquanto `failures` dela não acabarem.
fn flaky_server(page: &'static str, status: u16, failures: Arc<std::sync::atomic::AtomicUsize>) -> http::Server {
    serve(move |seen| {
        if seen.path == page && failures.load(Ordering::SeqCst) > 0 {
            failures.fetch_sub(1, Ordering::SeqCst);
            return Reply::status(status);
        }
        let number = seen.path.trim_start_matches('/').trim_end_matches(".png").parse::<u8>().unwrap_or(0);
        Reply::ok(common::png(40, 60, number.wrapping_mul(13))).header("Content-Type", "image/png")
    })
}

fn requests_to(server: &http::Server, path: &str) -> usize {
    server.seen().iter().filter(|s| s.path == path).count()
}

#[test]
fn a_page_that_fails_twice_is_asked_again_and_the_chapter_completes() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = flaky_server("/6.png", 503, Arc::new(2.into()));
    let view = downloaded(&core, chapter(&core, "obra", &format!("{}|0,1,2,3,4,5,6,7", server.base)));
    assert_eq!((view.status.as_str(), view.pages_done), ("completed", 8), "{view:?}");
    assert_eq!(requests_to(&server, "/6.png"), 3);
    assert_eq!(requests_to(&server, "/0.png"), 1);
}

#[test]
fn a_page_that_keeps_failing_keeps_the_saved_pages_through_a_restart_and_the_retry_continues() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let failures = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
    let server = flaky_server("/6.png", 500, failures.clone());
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2,3,4,5,6,7", server.base));
    let view = downloaded(&core, chapter_id);
    assert_eq!((view.status.as_str(), view.pages_done, view.pages_total), ("failed", 6, 8), "{view:?}");
    assert!(view.error.as_deref().unwrap().contains("Página 7"), "{view:?}");
    assert_eq!(requests_to(&server, "/6.png"), 4, "a primeira vez e mais 3 tentativas");
    let temp = core.paths.data_dir.join("downloads/tmp").join(view.id.to_string());
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 6);

    downloads::on_startup(&core).unwrap();
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 6, "reabrir o app não apaga as páginas de uma falha");

    failures.store(0, Ordering::SeqCst);
    downloads::retry(&core, view.id).unwrap();
    let view = wait_until(&core, view.id, &["completed", "failed"]);
    assert_eq!((view.status.as_str(), view.pages_done), ("completed", 8), "{view:?}");
    assert_eq!(requests_to(&server, "/0.png"), 1, "as páginas salvas não são pedidas de novo");
    assert_eq!(requests_to(&server, "/7.png"), 1);
    assert!(!temp.exists());
}

#[test]
fn not_found_and_non_images_fail_at_once_and_clearing_the_history_removes_their_pages() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    downloads::simulate_retry_unit(&core, Duration::from_secs(30));
    let server = serve(|seen| match seen.path.as_str() {
        "/0.png" => Reply::ok(common::png(40, 60, 1)).header("Content-Type", "image/png"),
        _ => Reply::status(404),
    });
    let text = serve(|_| Reply::ok("<html>não é imagem</html>").header("Content-Type", "image/png"));
    let started = Instant::now();
    let missing = downloaded(&core, chapter(&core, "falta", &format!("{}|0,1", server.base)));
    let not_image = downloaded(&core, chapter(&core, "texto", &format!("{}|0", text.base)));
    assert_eq!((missing.status.as_str(), not_image.status.as_str()), ("failed", "failed"));
    assert!(started.elapsed() < Duration::from_secs(10), "sem esperar: {:?}", started.elapsed());
    assert_eq!((requests_to(&server, "/1.png"), text.seen().len()), (1, 1));

    let temp = core.paths.data_dir.join("downloads/tmp").join(missing.id.to_string());
    assert!(temp.join("0001.png").exists());
    assert_eq!(downloads::clear_finished(&core).unwrap(), 2);
    assert!(!temp.exists(), "limpar o histórico apaga as páginas que a falha deixou");
}

#[test]
fn a_busy_server_is_asked_again_after_its_retry_after() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let times = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_at = times.clone();
    let busy = Arc::new(AtomicBool::new(true));
    let server = serve(move |_| {
        seen_at.lock().unwrap().push(Instant::now());
        if busy.swap(false, Ordering::SeqCst) {
            return Reply::status(429).header("Retry-After", "1");
        }
        Reply::ok(common::png(40, 60, 1)).header("Content-Type", "image/png")
    });
    let view = downloaded(&core, chapter(&core, "obra", &format!("{}|0", server.base)));
    assert_eq!(view.status, "completed", "{view:?}");
    let times = times.lock().unwrap();
    assert_eq!(times.len(), 2);
    assert!(times[1] - times[0] >= Duration::from_secs(1), "esperou o que o servidor pediu: {:?}", times[1] - times[0]);
}

#[test]
fn retries_still_honor_the_source_interval() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    core.db().execute("UPDATE extension_sources SET min_interval_ms = 200", []).unwrap();
    let times = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_at = times.clone();
    let failures = Arc::new(std::sync::atomic::AtomicUsize::new(2));
    let server = serve(move |seen| {
        seen_at.lock().unwrap().push(Instant::now());
        if seen.path == "/0.png" && failures.load(Ordering::SeqCst) > 0 {
            failures.fetch_sub(1, Ordering::SeqCst);
            return Reply::status(502);
        }
        Reply::ok(common::png(40, 60, 1)).header("Content-Type", "image/png")
    });
    let view = downloaded(&core, chapter(&core, "obra", &format!("{}|0,1", server.base)));
    assert_eq!(view.status, "completed", "{view:?}");
    let times = times.lock().unwrap();
    assert_eq!(times.len(), 4);
    for pair in times.windows(2) {
        // Uma folga para o relógio do servidor, que marca a chegada e não a saída do pedido: numa máquina ocupada, a
        // chegada do anterior atrasa. Sem o intervalo, os pedidos viriam quase juntos.
        assert!(pair[1] - pair[0] >= Duration::from_millis(100), "intervalo entre pedidos: {:?}", pair[1] - pair[0]);
    }
}

#[test]
fn cancelling_during_a_retry_wait_is_immediate() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    downloads::simulate_retry_unit(&core, Duration::from_secs(30));
    let server = serve(|_| Reply::status(503));
    let id = downloads::enqueue(&core, &[chapter(&core, "obra", &format!("{}|0", server.base))]).unwrap()[0];
    let give_up = Instant::now() + Duration::from_secs(20);
    while server.seen().is_empty() {
        assert!(Instant::now() < give_up);
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    let asked = Instant::now();
    downloads::cancel(&core, id).unwrap();
    wait_until(&core, id, &["cancelled"]);
    assert!(asked.elapsed() < Duration::from_secs(1), "cancelou em {:?}", asked.elapsed());
    assert_eq!(server.seen().len(), 1);
}

#[test]
fn a_full_disk_fails_the_chapter_before_fetching_anything() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    downloads::simulate_free_space(&core, Some(100 * 1024 * 1024));
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1", server.base));
    let view = downloaded(&core, chapter_id);
    assert_eq!(view.status, "failed");
    let message = view.error.clone().unwrap();
    assert!(message.starts_with("Espaço em disco insuficiente"), "{message}");
    assert!(!message.contains(&*core.paths.data_dir.to_string_lossy()), "sem o caminho: {message}");
    assert!(server.seen().is_empty());
    let cbz = walkdir::WalkDir::new(core.paths.data_dir.join("downloads")).into_iter().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "cbz" || x == "part")).count();
    assert_eq!(cbz, 0, "nenhum CBZ, nem parcial");

    downloads::simulate_free_space(&core, Some(10 * 1024 * 1024 * 1024));
    downloads::retry(&core, view.id).unwrap();
    assert_eq!(wait_until(&core, view.id, &["completed", "failed"]).status, "completed");
}

#[test]
fn a_page_with_a_bad_status_or_blocked_host_fails_the_download() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = serve(|_| Reply::status(500));
    let view = downloaded(&core, chapter(&core, "erro", &format!("{}|0", server.base)));
    assert_eq!(view.status, "failed");
    assert!(view.error.as_deref().unwrap().contains("500"));
    let view = downloaded(&core, chapter(&core, "local", "http://10.0.0.1|0"));
    assert_eq!(view.status, "failed");
    assert!(view.error.as_deref().unwrap().contains("não permitido"), "{view:?}");
    let redirected = serve(|_| Reply::redirect("http://169.254.169.254/latest"));
    let view = downloaded(&core, chapter(&core, "desvio", &format!("{}|0", redirected.base)));
    assert_eq!(view.status, "failed");
    assert!(view.error.as_deref().unwrap().contains("não permitido"), "{view:?}");
}

fn wait_for_notifications(core: &Core, at_least: usize) -> Vec<notifications::NotificationView> {
    let give_up = Instant::now() + Duration::from_secs(30);
    loop {
        let items = notifications::list(&core.db(), &Default::default()).unwrap().items;
        if items.len() >= at_least {
            return items;
        }
        assert!(Instant::now() < give_up, "notificações: {items:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn finished_downloads_of_a_series_become_one_notification_and_failures_another() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    library::set_setting(&core.db(), "notifications.nativeDownloads", &json!(true)).unwrap();
    let shown = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = shown.clone();
    let _ = core.notifier.set(Arc::new(move |n: &notifications::NativeNotice| {
        seen.lock().unwrap().push(n.title.clone());
        notifications::NativeOutcome::Shown
    }));
    let server = pages_server();
    let first_chapter = chapter(&core, "lote", &format!("{}|0", server.base));
    // Obra já classificada, como toda obra que aparece com o filtro +18 ligado.
    core.db().execute("UPDATE online_series SET classification = 'known' WHERE remote_id = 'lote'", []).unwrap();
    let first = downloaded(&core, first_chapter);
    assert_eq!(first.status, "completed");
    wait_for_notifications(&core, 1);
    let second = downloaded(&core, chapter(&core, "lote", &format!("{}|0,1", server.base)));
    assert_eq!(second.status, "completed");
    let give_up = Instant::now() + Duration::from_secs(30);
    let grouped = loop {
        let items = wait_for_notifications(&core, 1);
        if items[0].count == 2 || Instant::now() > give_up {
            break items;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(grouped.len(), 1, "um lote da mesma obra é uma notificação: {grouped:?}");
    assert_eq!(grouped[0].kind, "download_completed");
    assert_eq!(grouped[0].title, "2 capítulos baixados");
    assert_eq!(grouped[0].series_id, Some(first.series_id));
    assert_eq!(*shown.lock().unwrap(), vec!["Download concluído".to_string()], "somar no grupo não repete a do sistema");

    let broken = serve(|_| Reply::status(500));
    let failed = downloaded(&core, chapter(&core, "lote", &format!("{}|0", broken.base)));
    assert_eq!(failed.status, "failed");
    let items = wait_for_notifications(&core, 2);
    let failure = items.iter().find(|n| n.kind == "download_failed").expect("falha anunciada");
    assert_eq!(failure.actions[0], notifications::Action::OpenDownloads);
    assert!(!failure.body.contains("500"), "o detalhe técnico fica em Downloads: {}", failure.body);
    assert_eq!(notifications::unread_count(&core.db()).unwrap(), 2);
}

#[test]
fn the_queue_says_when_it_starts_and_when_it_empties() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let changes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = changes.clone();
    assert!(core.downloads.on_busy.set(Arc::new(move |busy| seen.lock().unwrap().push(busy))).is_ok());
    let server = pages_server();
    let first = chapter(&core, "obra", &format!("{}|0,1", server.base));
    let second = chapter(&core, "outra", &format!("{}|0", server.base));
    let ids = downloads::enqueue(&core, &[first, second]).unwrap();
    wait_until(&core, ids[0], &["completed"]);
    wait_until(&core, ids[1], &["completed"]);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while changes.lock().unwrap().last() != Some(&false) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Uma volta só para os dois capítulos: começou, esvaziou.
    assert_eq!(*changes.lock().unwrap(), [true, false]);
}

#[test]
fn downloading_again_does_not_duplicate_the_library_entry() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1", server.base));
    let first = downloaded(&core, chapter_id);
    let comic_id = first.comic_id.unwrap();
    assert!(downloads::enqueue(&core, &[chapter_id]).unwrap().is_empty(), "já está na biblioteca");

    // O arquivo foi apagado por fora: baixar de novo recupera a mesma entrada, com o progresso.
    library::save_progress(&core.db(), comic_id, 1, 2, 0.0).unwrap();
    let path = library::file_info(&core.db(), comic_id).unwrap().path;
    std::fs::remove_file(&path).unwrap();
    let second = downloaded(&core, chapter_id);
    assert_eq!((second.status.as_str(), second.comic_id), ("completed", Some(comic_id)), "{second:?}");
    let comics: i64 = core.db().query_row("SELECT count(*) FROM comics", [], |r| r.get(0)).unwrap();
    assert_eq!(comics, 1);
    assert_eq!(library::summary(&core.db(), comic_id).unwrap().progress.unwrap().page_index, 1);

    // O mesmo conteúdo publicado com outro identificador aponta para a entrada existente, sem deixar cópia.
    let twin = chapter(&core, "gemea", &format!("{}|0,1", server.base));
    core.db().execute("UPDATE online_series SET title = 'obra' WHERE remote_id = 'gemea'", []).unwrap();
    let third = downloaded(&core, twin);
    assert_eq!((third.status.as_str(), third.comic_id), ("completed", Some(comic_id)));
    let cbz = walkdir::WalkDir::new(core.paths.data_dir.join("downloads")).into_iter().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "cbz")).count();
    assert_eq!(cbz, 1);
}

#[test]
fn a_download_can_be_cancelled_and_retried() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let slow = serve(|seen| {
        let number = seen.path.trim_start_matches('/').trim_end_matches(".png").parse::<u8>().unwrap_or(0);
        Reply::ok(common::png(40, 60, number)).header("Content-Type", "image/png").after(Duration::from_millis(200))
    });
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2,3,4,5,6,7,8,9", slow.base));
    let id = downloads::enqueue(&core, &[chapter_id]).unwrap()[0];
    wait_until(&core, id, &["running"]);
    std::thread::sleep(Duration::from_millis(300));
    downloads::cancel(&core, id).unwrap();
    let view = wait_until(&core, id, &["cancelled"]);
    assert!(view.comic_id.is_none());
    assert!(view.finished_at.is_some());
    assert!(!core.paths.data_dir.join("downloads/tmp").join(id.to_string()).exists());

    downloads::retry(&core, id).unwrap();
    let view = wait_until(&core, id, &["completed", "failed"]);
    assert_eq!((view.status.as_str(), view.pages_done), ("completed", 10), "{view:?}");
    assert_eq!(downloads::clear_finished(&core).unwrap(), 1);
    assert!(downloads::list(&core.db(), 10).unwrap().is_empty());
    assert!(view.comic_id.is_some_and(|comic| library::file_info(&core.db(), comic).is_ok()), "o histórico sai, o arquivo fica");
}

#[test]
fn a_paused_download_resumes_without_fetching_finished_pages_again() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let slow = serve(|seen| {
        let number = seen.path.trim_start_matches('/').trim_end_matches(".png").parse::<u8>().unwrap_or(0);
        Reply::ok(common::png(40, 60, number)).header("Content-Type", "image/png").after(Duration::from_millis(100))
    });
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2,3,4,5", slow.base));
    let id = downloads::enqueue(&core, &[chapter_id]).unwrap()[0];
    let give_up = Instant::now() + Duration::from_secs(20);
    while downloads::get(&core.db(), id).unwrap().pages_done < 2 {
        assert!(Instant::now() < give_up);
        std::thread::sleep(Duration::from_millis(10));
    }
    downloads::pause(&core, id).unwrap();
    let paused = wait_until(&core, id, &["paused"]);
    assert!(paused.pages_done >= 2 && paused.pages_done < 6, "{paused:?}");
    let requested = slow.seen().iter().filter(|s| s.path == "/0.png").count();
    assert_eq!(requested, 1);

    downloads::resume(&core, id).unwrap();
    let view = wait_until(&core, id, &["completed", "failed"]);
    assert_eq!((view.status.as_str(), view.pages_done), ("completed", 6), "{view:?}");
    assert_eq!(slow.seen().iter().filter(|s| s.path == "/0.png").count(), 1, "a primeira página não foi pedida de novo");
}

/// Quatro capítulos lentos da mesma fonte, que baixa um por vez, com o primeiro já em andamento e com páginas salvas.
fn slow_queue(core: &Arc<Core>) -> (http::Server, Vec<i64>) {
    let slow = serve(|seen| {
        // `/capítulo/página.png`, com uma imagem diferente para cada.
        let number = seen.path.trim_end_matches(".png").replace('/', "").parse::<u8>().unwrap_or(0);
        Reply::ok(common::png(40, 60, number)).header("Content-Type", "image/png").after(Duration::from_millis(60))
    });
    let chapters: Vec<i64> = (0..4).map(|i| chapter(core, &format!("obra-{i}"), &format!("{}/{}|0,1,2,3,4", slow.base, i + 1))).collect();
    let ids = downloads::enqueue(core, &chapters).unwrap();
    let give_up = Instant::now() + Duration::from_secs(20);
    while downloads::get(&core.db(), ids[0]).unwrap().pages_done < 1 {
        assert!(Instant::now() < give_up, "{:?}", downloads::get(&core.db(), ids[0]).unwrap());
        std::thread::sleep(Duration::from_millis(5));
    }
    (slow, ids)
}

fn statuses(core: &Core, ids: &[i64]) -> Vec<String> {
    ids.iter().map(|id| downloads::get(&core.db(), *id).unwrap().status).collect()
}

#[test]
fn all_downloads_can_be_paused_resumed_and_cancelled_at_once() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let (_server, ids) = slow_queue(&core);
    downloads::pause_all(&core).unwrap();
    wait_until(&core, ids[0], &["paused"]);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(statuses(&core, &ids), ["paused"; 4], "nenhum começa depois da pausa");

    downloads::resume_all(&core).unwrap();
    wait_until(&core, ids[0], &["running"]);
    downloads::pause(&core, ids[3]).unwrap();
    downloads::cancel_all(&core).unwrap();
    wait_until(&core, ids[0], &["cancelled"]);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(statuses(&core, &ids), ["cancelled"; 4], "o que baixava, os da fila e o pausado");
    assert!(downloads::get(&core.db(), ids[2]).unwrap().finished_at.is_some());
    for id in &ids {
        assert!(!core.paths.data_dir.join("downloads/tmp").join(id.to_string()).exists());
    }
}

#[test]
fn download_now_goes_ahead_and_the_interrupted_one_continues_later() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let (server, ids) = slow_queue(&core);
    downloads::pause(&core, ids[3]).unwrap();
    downloads::download_now(&core, ids[3]).unwrap();
    wait_until(&core, ids[3], &["running", "completed"]);
    assert_eq!(statuses(&core, &ids[..3]), ["queued"; 3], "a fonte baixa um por vez: o que estava em andamento dá a vez");
    assert_eq!(downloads::list(&core.db(), 10).unwrap()[0].id, ids[3], "e a lista mostra a nova ordem");

    for id in &ids {
        assert_eq!(wait_until(&core, *id, &["completed", "failed"]).status, "completed");
    }
    let finished: Vec<i64> = ids.iter().map(|id| downloads::get(&core.db(), *id).unwrap().finished_at.unwrap()).collect();
    assert!(finished[3] <= finished[0] && finished[0] <= finished[1] && finished[1] <= finished[2], "{finished:?}");
    assert_eq!(server.seen().iter().filter(|s| s.path == "/1/0.png").count(), 1, "o interrompido continua de onde parou");
}

#[test]
fn an_interrupted_download_continues_after_a_restart() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    // Como se o app tivesse fechado no meio: a primeira página já estava salva.
    let now = 1i64;
    core.db().execute("INSERT INTO chapter_downloads (chapter_id, status, pages_done, pages_total, created_at, updated_at) VALUES (?1, 'running', 1, 3, ?2, ?2)", [chapter_id, now]).unwrap();
    let id = core.db().last_insert_rowid();
    let temp = core.paths.data_dir.join("downloads/tmp").join(id.to_string());
    std::fs::create_dir_all(&temp).unwrap();
    std::fs::write(temp.join("0001.png"), common::png(40, 60, 0)).unwrap();
    let leftover = core.paths.data_dir.join("downloads/tmp/999999");
    std::fs::create_dir_all(&leftover).unwrap();

    downloads::on_startup(&core).unwrap();
    let view = wait_until(&core, id, &["completed", "failed"]);
    assert_eq!(view.status, "completed", "{view:?}");
    assert!(!server.seen().iter().any(|s| s.path == "/0.png"), "a página salva não foi pedida");
    assert!(server.seen().iter().any(|s| s.path == "/1.png"));
    assert!(!leftover.exists(), "resto de outra operação sai na abertura");
}

#[test]
fn a_source_only_runs_one_download_at_a_time_and_honors_its_interval() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    core.db().execute("UPDATE extension_sources SET min_interval_ms = 100", []).unwrap();
    let server = pages_server();
    let first = chapter(&core, "a", &format!("{}|0,1,2", server.base));
    let second = chapter(&core, "b", &format!("{}|0,1,2", server.base));
    let started = Instant::now();
    let ids = downloads::enqueue(&core, &[first, second]).unwrap();
    assert_eq!(ids.len(), 2);
    let give_up = Instant::now() + Duration::from_secs(30);
    let mut seen_two_running = false;
    loop {
        let running = downloads::list(&core.db(), 10).unwrap().iter().filter(|d| d.status == "running").count();
        seen_two_running |= running > 1;
        if ids.iter().all(|id| matches!(downloads::get(&core.db(), *id).unwrap().status.as_str(), "completed" | "failed")) {
            break;
        }
        assert!(Instant::now() < give_up);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!seen_two_running);
    assert!(started.elapsed() >= Duration::from_millis(500), "intervalo entre pedidos, mesmo de capítulos diferentes: {:?}", started.elapsed());
}

#[test]
fn a_corrupted_archive_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("0001.png");
    std::fs::write(&page, common::png(20, 30, 1)).unwrap();
    let cbz = dir.path().join("a.cbz.part");
    downloads::write_cbz(&cbz, &[(1, page)], "<ComicInfo/>").unwrap();
    downloads::validate_cbz(&cbz, 1).unwrap();
    assert!(downloads::validate_cbz(&cbz, 2).is_err(), "página faltando");
    let bytes = std::fs::read(&cbz).unwrap();
    std::fs::write(&cbz, &bytes[..bytes.len() / 2]).unwrap();
    assert!(downloads::validate_cbz(&cbz, 1).is_err(), "arquivo cortado");
    std::fs::write(&cbz, b"nada a ver").unwrap();
    assert!(downloads::validate_cbz(&cbz, 1).is_err());
}

#[test]
fn the_same_chapter_generates_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("0001.png");
    std::fs::write(&page, common::png(20, 30, 1)).unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    downloads::write_cbz(&a, &[(1, page.clone())], "<ComicInfo/>").unwrap();
    std::thread::sleep(Duration::from_millis(2100));
    downloads::write_cbz(&b, &[(1, page)], "<ComicInfo/>").unwrap();
    assert_eq!(std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
}

// ---------------------------------------------------------------------------
// Biblioteca
// ---------------------------------------------------------------------------

#[test]
fn a_downloaded_chapter_outlives_the_extension_the_repository_and_the_network() {
    let (_dir, core, repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1", server.base));
    let view = downloaded(&core, chapter_id);
    let comic_id = view.comic_id.unwrap();
    library::save_progress(&core.db(), comic_id, 1, 2, 0.0).unwrap();
    let info = library::file_info(&core.db(), comic_id).unwrap();
    let requests = server.seen().len();

    install::remove(&core, EXT).unwrap();
    repository::remove(&core.db(), &repo.id).unwrap();

    // O servidor nem é consultado: a leitura vem do arquivo local.
    assert_eq!(core.pages.read_page(&info, 1).unwrap().0, common::png(40, 60, 13));
    assert_eq!(server.seen().len(), requests);
    assert!(std::path::Path::new(&info.path).exists());
    assert_eq!(library::summary(&core.db(), comic_id).unwrap().progress.unwrap().page_index, 1);

    let stored = sources::stored_series(&core.db(), view.series_id).unwrap();
    assert_eq!(stored.chapters[0].state, "offline");
    assert_eq!(stored.chapters[0].progress.as_ref().unwrap().page_index, 1);
    assert_eq!(stored.series.source_name, None);
    let reopened = sources::open_series(&core, view.series_id, None).unwrap();
    assert!(reopened.source_error.is_some());
    assert_eq!(reopened.chapters[0].state, "offline");
}

#[test]
fn removing_a_downloaded_comic_only_unlinks_the_chapter() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let view = downloaded(&core, chapter(&core, "obra", &format!("{}|0", server.base)));
    let comic_id = view.comic_id.unwrap();
    core.db().execute("DELETE FROM comics WHERE id = ?1", [comic_id]).unwrap();
    let chapters = sources::chapters_of(&core.db(), view.series_id).unwrap();
    assert_eq!(chapters[0].comic_id, None);
    assert_eq!(chapters[0].state, "downloaded", "o arquivo ainda está em disco");
    assert!(sources::comic_origin(&core.db(), comic_id).unwrap().is_none());
    assert_eq!(downloads::enqueue(&core, &[view.chapter_id]).unwrap().len(), 1, "pode voltar para a biblioteca");
}

#[test]
fn a_bookmark_follows_the_chapter_through_download_and_removal() {
    use prancha_core::bookmarks::{self, Target};
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let chapter_id = chapter(&core, "obra", &format!("{}|0,1,2", server.base));
    let online = Target::Chapter { id: chapter_id };
    assert!(bookmarks::toggle(&core.db(), online, 1).unwrap(), "marcado lendo online");

    // Baixou: pela HQ, o marcador é o do capítulo.
    let view = downloaded(&core, chapter_id);
    let comic_id = view.comic_id.unwrap();
    let comic = Target::Comic { id: comic_id };
    assert_eq!(bookmarks::resolve(&core.db(), comic).unwrap(), online);
    assert_eq!(bookmarks::list(&core.db(), comic).unwrap().iter().map(|b| b.page_index).collect::<Vec<_>>(), [1]);
    assert!(bookmarks::toggle(&core.db(), comic, 2).unwrap(), "marcado lendo o arquivo baixado");
    let in_series = bookmarks::of_series(&core.db(), view.series_id).unwrap();
    assert_eq!(in_series.iter().map(|b| (b.chapter_id, b.page_index)).collect::<Vec<_>>(), [(chapter_id, 1), (chapter_id, 2)]);
    assert_eq!(in_series[0].chapter_title, "Capítulo 1");

    // O arquivo baixado sai da biblioteca: os marcadores ficam no capítulo.
    core.db().execute("DELETE FROM comics WHERE id = ?1", [comic_id]).unwrap();
    assert_eq!(bookmarks::list(&core.db(), online).unwrap().len(), 2);

    // Baixou de novo e a obra saiu da biblioteca, mas o arquivo ficou: os marcadores passam para a HQ.
    let again = downloaded(&core, chapter_id).comic_id.unwrap();
    core.db().execute("DELETE FROM online_series WHERE id = ?1", [view.series_id]).unwrap();
    let kept = bookmarks::list(&core.db(), Target::Comic { id: again }).unwrap();
    assert_eq!(kept.iter().map(|b| b.page_index).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn series_bookmarks_skip_hidden_groups() {
    use prancha_core::bookmarks::{self, Target};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    sync_groups(&core, series, &[("c1", "1", Some("Alfa")), ("c1b", "1", Some("Beta"))]);
    let ids: Vec<i64> = sources::chapters_of(&core.db(), series).unwrap().iter().map(|c| c.id).collect();
    assert_eq!(ids.len(), 2);
    for id in &ids {
        bookmarks::toggle(&core.db(), Target::Chapter { id: *id }, 0).unwrap();
    }
    assert_eq!(bookmarks::of_series(&core.db(), series).unwrap().len(), 2);
    sources::set_hidden_groups(&mut core.db(), series, &["Beta".to_string()]).unwrap();
    let shown = bookmarks::of_series(&core.db(), series).unwrap();
    assert_eq!(shown.iter().map(|b| b.chapter_id).collect::<Vec<_>>(), [ids[0]]);
}

#[test]
fn a_chapter_gone_from_the_source_stays_if_it_is_local() {
    let (_dir, core, _repo) = core_with_fixture(&["127.0.0.1"]);
    let server = pages_server();
    let id = found_series(&core, "obra");
    let remote = format!("{}|0", server.base);
    let (local_chapter, passing_chapter) = {
        let conn = core.db();
        conn.execute("INSERT INTO online_chapters (series_id, remote_id, title, sort_order) VALUES (?1, ?2, 'Antigo', 0)", rusqlite::params![id, remote]).unwrap();
        let local = conn.last_insert_rowid();
        conn.execute("INSERT INTO online_chapters (series_id, remote_id, title, sort_order) VALUES (?1, 'sumiu', 'Passageiro', 1)", [id]).unwrap();
        (local, conn.last_insert_rowid())
    };
    let view = downloaded(&core, local_chapter);
    assert_eq!(view.status, "completed");
    let opened = sources::open_series(&core, id, None).unwrap();
    assert!(opened.chapters.iter().any(|c| c.id == local_chapter), "o baixado continua");
    assert!(!opened.chapters.iter().any(|c| c.id == passing_chapter), "o que só existia na fonte sai");
    assert_eq!(opened.chapters.len(), 4);
}

// ---------------------------------------------------------------------------
// Demonstração
// ---------------------------------------------------------------------------

/// Publica o repositório com o mesmo script usado de verdade, só que em uma pasta descartável e com uma chave descartável.
fn publish_demonstration(out: &std::path::Path, key: &std::path::Path, base_url: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = std::process::Command::new("node")
        .arg(root.join("scripts/build-demo-repo.mjs"))
        .arg("--out")
        .arg(out)
        .args(["--base-url", base_url])
        .arg("--key")
        .arg(key)
        .env("CARGO_TARGET_DIR", wasm::target_dir())
        .status()
        .expect("node não abriu");
    assert!(status.success(), "a publicação da demonstração falhou");
}

#[test]
fn the_demonstration_goes_from_the_repository_to_reading_offline() {
    const DEMO: &str = "prancha.demonstracao.acervo";
    const SOURCE: &str = "acervo";

    let (published, keys) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = published.path().to_path_buf();
    let online = Arc::new(AtomicBool::new(true));
    let switch = online.clone();
    let server = serve(move |seen| {
        if !switch.load(Ordering::Relaxed) {
            return Reply::status(503);
        }
        let file = root.join(seen.path.trim_start_matches('/'));
        let kind = if file.extension().is_some_and(|e| e == "png") { "image/png" } else { "text/plain; charset=utf-8" };
        match std::fs::read(&file) {
            Ok(bytes) => Reply::ok(bytes).header("Content-Type", kind),
            Err(_) => Reply::status(404),
        }
    });
    publish_demonstration(published.path(), &keys.path().join("demo.key"), &server.base);

    let (_dir, core) = core();
    let core = Arc::new(core);

    // Repositório: revisão, confiança e catálogo.
    let manifest = server.url("/prancha-repo.json");
    let preview = repository::preview(&core, &manifest).unwrap();
    assert_eq!((preview.name.as_str(), preview.extension_count), ("Demonstração do Prancha", 1));
    let repository = repository::add(&core, &manifest, &preview.fingerprint).unwrap();
    assert_eq!(repository.status, "ok");
    assert_eq!(catalog_ids(&core), [DEMO]);

    // Extensão: instalação assinada e registro da fonte.
    install::install(&core, &repository.id, DEMO).unwrap();
    let listed = sources::available_sources(&core.db()).unwrap();
    assert_eq!(listed.iter().map(|s| (s.source_id.as_str(), s.name.as_str())).collect::<Vec<_>>(), [(SOURCE, "Acervo de demonstração")]);

    // Pesquisa, listagem, filtro e paginação.
    let found = sources::search(&core, DEMO, SOURCE, "mares", 1, None, None).unwrap();
    assert_eq!(titles(&found), ["O Mapa das Marés"]);
    assert!(found.results[0].has_cover);
    let first = sources::popular(&core, DEMO, SOURCE, 1, None, None).unwrap();
    assert_eq!(titles(&first), ["Farol de Papel", "Quintal Estelar", "O Mapa das Marés", "Jardim de Engrenagens"]);
    assert!(first.has_more);
    let second = sources::popular(&core, DEMO, SOURCE, 2, None, None).unwrap();
    assert_eq!(titles(&second), ["Cidade Sem Relógios", "As Cartas de Lina"]);
    assert!(!second.has_more);
    assert_eq!(titles(&sources::popular(&core, DEMO, SOURCE, 1, Some("manga"), None).unwrap()), ["Quintal Estelar", "Jardim de Engrenagens"]);
    assert_eq!(titles(&sources::latest(&core, DEMO, SOURCE, 1, None, None).unwrap())[0], "Jardim de Engrenagens");
    assert!(sources::search(&core, DEMO, SOURCE, "não existe", 1, None, None).unwrap().results.is_empty());

    // Capa e detalhes.
    let series_id = found.results[0].id;
    assert_eq!(&sources::cover(&core, series_id).unwrap().unwrap()[..2], [0xff, 0xd8]);
    let series = sources::open_series(&core, series_id, None).unwrap();
    assert_eq!(series.source_error, None);
    assert_eq!(series.series.status.as_deref(), Some("completed"));
    assert_eq!(series.series.genres, ["Aventura", "Mistério"]);
    assert!(series.series.summary.as_deref().unwrap().contains("Duas irmãs"));
    let chapters: Vec<_> = series.chapters.iter().map(|c| (c.title.as_str(), c.state.as_str())).collect();
    assert_eq!(chapters, [("Lua nova", "available"), ("Lua cheia", "available")]);

    // Download, CBZ e biblioteca.
    let id = downloads::enqueue(&core, &[series.chapters[0].id]).unwrap()[0];
    let view = wait_until(&core, id, &["completed", "failed"]);
    assert_eq!((view.status.as_str(), view.pages_done, view.pages_total), ("completed", 5, 5), "{view:?}");
    let comic_id = view.comic_id.unwrap();
    let info = library::file_info(&core.db(), comic_id).unwrap();
    assert_eq!(entry_names(&info.path), ["0001.png", "0002.png", "0003.png", "0004.png", "0005.png", "ComicInfo.xml"]);
    let comic = library::summary(&core.db(), comic_id).unwrap();
    assert_eq!((comic.title.as_str(), comic.series.as_deref(), comic.page_count, comic.format.as_str()), ("Lua nova", Some("O Mapa das Marés"), Some(5), "cbz"));

    // Leitura sem rede: o servidor sai do ar e nenhum pedido é feito.
    online.store(false, Ordering::Relaxed);
    let requests = server.seen().len();
    let (bytes, _) = core.pages.read_page(&info, 4).unwrap();
    assert_eq!(bytes, std::fs::read(published.path().join("catalogo/o-mapa-das-mares/cap-01/05.png")).unwrap());
    library::save_progress(&core.db(), comic_id, 4, 5, 0.0).unwrap();
    assert_eq!(server.seen().len(), requests);

    // A fonte fora do ar não tira o que já é local.
    let offline = sources::open_series(&core, series_id, None).unwrap();
    assert!(offline.source_error.is_some());
    assert_eq!((offline.chapters[0].state.as_str(), offline.chapters[0].comic_id), ("offline", Some(comic_id)));
    assert_eq!(offline.chapters[0].progress.as_ref().unwrap().page_index, 4);
    assert_eq!(code(sources::popular(&core, DEMO, SOURCE, 1, None, None)), "source_failed");
}

#[test]
fn removing_a_repository_clears_only_its_catalog() {
    let (_dir, core) = core();
    let keep = added_repo(&core, "com.exemplo.fica", 1);
    let gone = added_repo(&core, "com.exemplo.sai", 2);
    repository::remove(&core.db(), &gone.id).unwrap();
    assert_eq!(catalog_ids(&core), ["com.exemplo.fica.fonte"]);
    assert_eq!(repository::list(&core.db()).unwrap().len(), 1);
    assert_eq!(code(repository::sync(&core, &gone.id)), "repo_not_found");
    assert_eq!(repository::sync(&core, &keep.id).unwrap().status, "ok");
}

// ---------------------------------------------------------------------------
// Estado de leitura por capítulo
// ---------------------------------------------------------------------------

use prancha_core::extensions::runtime::Chapter;

fn remote(title: &str, order: u32) -> Chapter {
    Chapter { id: title.to_string(), title: title.to_string(), number: None, published_at: None, order }
}

/// Uma sincronização com a fonte: os capítulos na ordem em que a lista chegou, com a posição de leitura de cada um.
fn sync(core: &Core, series: i64, chapters: &[(&str, u32)]) -> Vec<i64> {
    let chapters: Vec<sources::SourceChapter> = chapters.iter().map(|(title, order)| remote(title, *order).into()).collect();
    sources::store_chapters(&mut core.db(), series, &chapters).unwrap()
}

fn chapter_id(core: &Core, series: i64, remote: &str) -> i64 {
    core.db().query_row("SELECT id FROM online_chapters WHERE series_id = ?1 AND remote_id = ?2", rusqlite::params![series, remote], |r| r.get(0)).unwrap()
}

/// Obra encontrada na busca e sincronizada uma vez. Devolve a obra e os capítulos na ordem dada.
fn synced_series(core: &Core, query: &str, titles: &[&str]) -> (i64, Vec<i64>) {
    let series = found_series(core, query);
    let chapters: Vec<(&str, u32)> = titles.iter().enumerate().map(|(order, title)| (*title, order as u32)).collect();
    sync(core, series, &chapters);
    (series, titles.iter().map(|title| chapter_id(core, series, title)).collect())
}

fn info(core: &Core, id: i64) -> reading::ChapterReadInfo {
    reading::chapter_info(&core.db(), id).unwrap()
}

fn state(core: &Core, id: i64) -> ReadState {
    info(core, id).read_state
}

fn position(core: &Core, id: i64) -> Option<(i64, i64)> {
    use rusqlite::OptionalExtension;
    core.db().query_row("SELECT page_index, page_count FROM chapter_progress WHERE chapter_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().unwrap()
}

fn column(core: &Core, id: i64, name: &str) -> Option<i64> {
    core.db().query_row(&format!("SELECT {name} FROM online_chapters WHERE id = ?1"), [id], |r| r.get(0)).unwrap()
}

/// (sessões abertas, motivos de encerramento em ordem) do capítulo.
fn sessions(core: &Core, id: i64) -> (i64, Vec<String>) {
    let conn = core.db();
    let open = conn.query_row("SELECT count(*) FROM reading_sessions WHERE chapter_id = ?1 AND ended_at IS NULL", [id], |r| r.get(0)).unwrap();
    let mut statement = conn.prepare("SELECT end_reason FROM reading_sessions WHERE chapter_id = ?1 AND ended_at IS NOT NULL ORDER BY id").unwrap();
    let reasons = statement.query_map([id], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    (open, reasons)
}

fn listed(core: &Core, series: i64, id: i64) -> sources::ChapterView {
    sources::chapters_of(&core.db(), series).unwrap().into_iter().find(|chapter| chapter.id == id).unwrap()
}

fn new_count(core: &Core, series: i64) -> i64 {
    sources::card(&core.db(), series).unwrap().new_count
}

#[test]
fn a_chapter_goes_from_unread_to_reading_to_in_progress_and_keeps_its_position() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2"]);
    let id = ids[0];
    assert_eq!(state(&core, id), ReadState::Unread);
    assert_eq!(reading::acknowledge(&core.db(), id).unwrap().read_state, ReadState::Unread, "abrir não muda o estado");
    sources::save_chapter_progress(&core.db(), id, 0, 10, 0.0).unwrap();
    assert!(!reading::touch(&core.db(), id).unwrap(), "sem início, não há sessão para manter");
    assert_eq!(state(&core, id), ReadState::Unread);

    assert_eq!(reading::start(&mut core.db(), id).unwrap().read_state, ReadState::Reading);
    assert_eq!(listed(&core, series, id).read_state, ReadState::Reading);
    sources::save_chapter_progress(&core.db(), id, 4, 10, 0.2).unwrap();
    assert!(reading::touch(&core.db(), id).unwrap());
    let ended = reading::end(&core.db(), id).unwrap();
    assert_eq!((ended.read_state, ended.completed_at), (ReadState::InProgress, None));
    assert_eq!(listed(&core, series, id).read_state, ReadState::InProgress);
    assert_eq!(position(&core, id), Some((4, 10)));

    assert_eq!(reading::start(&mut core.db(), id).unwrap().read_state, ReadState::Reading, "reaberto, volta a ser lido");
    assert_eq!(position(&core, id), Some((4, 10)));
    assert_eq!(reading::end(&core.db(), id).unwrap().read_state, ReadState::InProgress);
    assert_eq!(position(&core, id), Some((4, 10)), "a posição atravessa as sessões");
    assert_eq!(sessions(&core, id), (0, vec!["left".to_string(), "left".to_string()]));
    assert_eq!(state(&core, ids[1]), ReadState::Unread, "o outro capítulo não muda");
}

#[test]
fn completing_is_idempotent_and_rereading_keeps_the_first_completion() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (_series, ids) = synced_series(&core, "obra", &["Capítulo 1"]);
    let id = ids[0];
    reading::start(&mut core.db(), id).unwrap();
    let done = reading::complete(&mut core.db(), id).unwrap();
    assert_eq!(done.read_state, ReadState::Read);
    let at = done.completed_at.expect("data da conclusão");
    assert_eq!(sessions(&core, id), (0, vec!["completed".to_string()]));
    let last_read = column(&core, id, "last_read_at");

    std::thread::sleep(Duration::from_millis(5));
    let again = reading::complete(&mut core.db(), id).unwrap();
    assert_eq!((again.read_state, again.completed_at), (ReadState::Read, Some(at)));
    assert_eq!(column(&core, id, "last_read_at"), last_read, "repetir não grava nada");

    std::thread::sleep(Duration::from_millis(5));
    let rereading = reading::start(&mut core.db(), id).unwrap();
    assert_eq!((rereading.read_state, rereading.completed_at), (ReadState::Reading, Some(at)), "relendo aparece como lendo");
    let back = reading::end(&core.db(), id).unwrap();
    assert_eq!((back.read_state, back.completed_at), (ReadState::Read, Some(at)), "terminada a sessão, volta a lido");
    reading::start(&mut core.db(), id).unwrap();
    assert_eq!(reading::complete(&mut core.db(), id).unwrap().completed_at, Some(at), "concluir de novo não troca a data");
}

#[test]
fn marking_unread_keeps_the_position_and_does_not_bring_the_novelty_back() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2"]);
    let id = ids[0];
    let acknowledged = column(&core, id, "acknowledged_at");
    assert!(acknowledged.is_some());
    reading::start(&mut core.db(), id).unwrap();
    sources::save_chapter_progress(&core.db(), id, 5, 10, 0.0).unwrap();
    reading::complete(&mut core.db(), id).unwrap();

    let unread = reading::set_read(&mut core.db(), &[id], false).unwrap();
    assert_eq!(unread.len(), 1);
    assert_eq!((unread[0].read_state, unread[0].completed_at, unread[0].is_new), (ReadState::Unread, None, false));
    assert_eq!(column(&core, id, "manual_unread"), Some(1));
    assert_eq!(column(&core, id, "acknowledged_at"), acknowledged, "a novidade não volta");
    assert_eq!(position(&core, id), Some((5, 10)), "a posição fica");
    assert_eq!(listed(&core, series, id).progress.map(|p| p.page_index), Some(5));
    assert_eq!(reading::set_read(&mut core.db(), &[id], false).unwrap()[0].read_state, ReadState::Unread, "repetir não muda nada");

    assert_eq!(reading::start(&mut core.db(), id).unwrap().read_state, ReadState::Reading);
    assert_eq!(column(&core, id, "manual_unread"), Some(0));
    assert_eq!(reading::end(&core.db(), id).unwrap().read_state, ReadState::InProgress);
    assert_eq!(position(&core, id), Some((5, 10)));

    assert_eq!(reading::set_read(&mut core.db(), &[ids[1]], false).unwrap()[0].read_state, ReadState::Unread, "nunca lido continua não lido");
}

#[test]
fn marking_read_acknowledges_the_novelty_and_ends_the_session() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1"]);
    sources::set_following(&core.db(), series, true).unwrap();
    let fresh = sync(&core, series, &[("Capítulo 1", 0), ("Capítulo 2", 1)]);
    assert_eq!(fresh.len(), 1);
    assert!(info(&core, fresh[0]).is_new);
    reading::start(&mut core.db(), ids[0]).unwrap();

    let marked = reading::set_read(&mut core.db(), &[ids[0], fresh[0]], true).unwrap();
    assert!(marked.iter().all(|chapter| chapter.read_state == ReadState::Read && !chapter.is_new && chapter.completed_at.is_some()), "{marked:?}");
    assert_eq!(sessions(&core, ids[0]), (0, vec!["manual".to_string()]));
    assert_eq!(new_count(&core, series), 0);
    assert_eq!(code(reading::set_read(&mut core.db(), &[ids[0], 999_999], true)), "chapter_not_found");
    assert!(info(&core, ids[0]).completed_at.is_some(), "a falha não desfaz o que estava");
}

#[test]
fn a_session_left_open_by_a_crash_becomes_in_progress_and_never_read() {
    let (dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2"]);
    let id = ids[0];
    reading::start(&mut core.db(), id).unwrap();
    sources::save_chapter_progress(&core.db(), id, 9, 10, 0.0).unwrap();
    let last_activity: i64 = core.db().query_row("SELECT last_activity_at FROM reading_sessions WHERE chapter_id = ?1", [id], |r| r.get(0)).unwrap();
    // Queda: a sessão nunca recebe o fim. Na próxima abertura, o app a encerra.
    let reopened = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    let (ended_at, reason): (i64, String) = reopened.db().query_row("SELECT ended_at, end_reason FROM reading_sessions WHERE chapter_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((ended_at, reason.as_str()), (last_activity, "recovered"));
    let recovered = reading::chapter_info(&reopened.db(), id).unwrap();
    assert_eq!((recovered.read_state, recovered.completed_at), (ReadState::InProgress, None), "mesmo na última página, não vira lido");
    assert_eq!(position(&core, id), Some((9, 10)));
    assert_eq!(reading::recover_sessions(&reopened.db()).unwrap(), 0, "nada mais aberto");
    drop(reopened);

    // Sem atividade há mais que o limite, a sessão não vale como "Lendo", mesmo aberta.
    let other = ids[1];
    reading::start(&mut core.db(), other).unwrap();
    core.db()
        .execute("UPDATE reading_sessions SET last_activity_at = ?2 WHERE chapter_id = ?1 AND ended_at IS NULL", [other, prancha_core::db::now_ms() - reading::SESSION_STALE_MS - 1000])
        .unwrap();
    assert_eq!(state(&core, other), ReadState::InProgress);
    assert_eq!(listed(&core, series, other).read_state, ReadState::InProgress);
    assert_eq!(reading::recover_sessions(&core.db()).unwrap(), 1);
    assert_eq!(sessions(&core, other), (0, vec!["recovered".to_string()]));
    assert_eq!(state(&core, other), ReadState::InProgress);
}

#[test]
fn only_one_chapter_is_being_read_at_a_time() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2"]);
    let (a, b) = (ids[0], ids[1]);
    reading::start(&mut core.db(), a).unwrap();
    sources::save_chapter_progress(&core.db(), a, 3, 10, 0.0).unwrap();
    assert_eq!(reading::start(&mut core.db(), b).unwrap().read_state, ReadState::Reading);
    assert_eq!(state(&core, a), ReadState::InProgress);
    assert_eq!(sessions(&core, a), (0, vec!["replaced".to_string()]));
    assert_eq!(sessions(&core, b).0, 1);
    reading::start(&mut core.db(), b).unwrap();
    assert_eq!(sessions(&core, b), (1, vec![]), "repetir o início não abre outra sessão");
    let open: i64 = core.db().query_row("SELECT count(*) FROM reading_sessions WHERE ended_at IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(open, 1);
    assert_eq!(position(&core, a), Some((3, 10)));
    let states: Vec<ReadState> = sources::chapters_of(&core.db(), series).unwrap().iter().map(|c| c.read_state).collect();
    assert_eq!(states, [ReadState::InProgress, ReadState::Reading]);
}

#[test]
fn marking_previous_chapters_follows_the_source_order_and_skips_ties() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    // A lista chega embaralhada, e a ordem da fonte não é a do texto.
    sync(&core, series, &[("Vol. 2 Cap. 3", 50), ("Capítulo 10.5", 30), ("Especial", 25), ("Capítulo 9", 10), ("Capítulo 10 Extra", 30), ("Capítulo 10", 20)]);
    let id = |title: &str| chapter_id(&core, series, title);
    let (nine, ten, half, extra, special, volume) = (id("Capítulo 9"), id("Capítulo 10"), id("Capítulo 10.5"), id("Capítulo 10 Extra"), id("Especial"), id("Vol. 2 Cap. 3"));

    assert_eq!(reading::previous_ids(&core.db(), half).unwrap(), [nine, ten, special]);
    assert_eq!(reading::previous_ids(&core.db(), special).unwrap(), [nine, ten]);
    assert!(reading::previous_ids(&core.db(), nine).unwrap().is_empty());
    assert_eq!(code(reading::previous_ids(&core.db(), 999_999)), "chapter_not_found");

    let marked = reading::mark_previous_read(&mut core.db(), half).unwrap();
    assert_eq!(marked.iter().map(|c| c.id).collect::<Vec<_>>(), [nine, ten, special]);
    let read = |id: i64| state(&core, id) == ReadState::Read;
    assert!(read(nine) && read(ten) && read(special));
    assert!(!read(half), "o escolhido não é marcado");
    assert!(!read(extra), "na mesma posição, não é anterior");
    assert!(!read(volume), "o seguinte não é marcado");

    let dates = || -> Vec<Option<i64>> { [nine, ten, special].iter().map(|id| info(&core, *id).completed_at).collect() };
    let before = dates();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(reading::mark_previous_read(&mut core.db(), half).unwrap().len(), 3);
    assert_eq!(dates(), before, "repetir não muda nada");
    assert!(!read(half) && !read(extra) && !read(volume));

    // Sem ordem informada, ninguém é anterior a ninguém.
    let other = found_series(&core, "outra");
    sync(&core, other, &[("A", 0), ("B", 0), ("C", 0)]);
    let c = chapter_id(&core, other, "C");
    assert!(reading::previous_ids(&core.db(), c).unwrap().is_empty());
    assert!(reading::mark_previous_read(&mut core.db(), c).unwrap().is_empty());
    assert!(sources::chapters_of(&core.db(), other).unwrap().iter().all(|chapter| chapter.read_state == ReadState::Unread));
}

#[test]
fn only_chapters_that_arrive_after_the_first_sync_of_a_followed_series_are_new() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    sources::set_following(&core.db(), series, true).unwrap();
    assert!(sync(&core, series, &[("Capítulo 1", 0), ("Capítulo 2", 1)]).is_empty(), "a primeira sincronização é a referência");
    assert!(sources::chapters_of(&core.db(), series).unwrap().iter().all(|chapter| !chapter.is_new && chapter.first_seen_at.is_some()));
    assert_eq!(new_count(&core, series), 0);

    let fresh = sync(&core, series, &[("Capítulo 1", 0), ("Capítulo 2", 1), ("Capítulo 3", 2)]);
    let third = chapter_id(&core, series, "Capítulo 3");
    assert_eq!(fresh, [third]);
    let flags: Vec<bool> = sources::chapters_of(&core.db(), series).unwrap().iter().map(|chapter| chapter.is_new).collect();
    assert_eq!(flags, [false, false, true]);
    assert_eq!(listed(&core, series, third).read_state, ReadState::Unread, "novo e não lido são coisas diferentes");
    assert_eq!(new_count(&core, series), 1);
    let library = sources::library_series(&core.db()).unwrap();
    assert_eq!(library.iter().map(|s| (s.id, s.new_count, s.following)).collect::<Vec<_>>(), [(series, 1, true)]);

    assert!(sync(&core, series, &[("Capítulo 1", 0), ("Capítulo 2", 1), ("Capítulo 3", 2)]).is_empty(), "o mesmo de novo não é novidade");
    assert_eq!(new_count(&core, series), 1, "a contagem continua");

    assert!(!reading::acknowledge(&core.db(), third).unwrap().is_new);
    assert_eq!(new_count(&core, series), 0);

    let fresh = sync(&core, series, &[("Capítulo 1", 0), ("Capítulo 2", 1), ("Capítulo 3", 2), ("Capítulo 4", 3), ("Capítulo 5", 4)]);
    assert_eq!(fresh.len(), 2);
    assert_eq!(new_count(&core, series), 2);
    reading::complete(&mut core.db(), fresh[0]).unwrap();
    assert_eq!(new_count(&core, series), 1);
    reading::set_read(&mut core.db(), &[fresh[1]], true).unwrap();
    assert_eq!(new_count(&core, series), 0);
    reading::set_read(&mut core.db(), &[third, fresh[0], fresh[1]], false).unwrap();
    assert_eq!(new_count(&core, series), 0, "não lido não traz a novidade de volta");
    assert_eq!(sources::library_series(&core.db()).unwrap()[0].new_count, 0);

    // Sem acompanhar, nada é novidade.
    let other = found_series(&core, "outra");
    assert!(sync(&core, other, &[("A", 0)]).is_empty());
    assert!(sync(&core, other, &[("A", 0), ("B", 1)]).is_empty());
    assert_eq!(new_count(&core, other), 0);
    assert!(sources::chapters_of(&core.db(), other).unwrap().iter().all(|chapter| !chapter.is_new));
}

#[test]
fn syncing_again_keeps_reading_state_and_only_drops_chapters_nobody_read() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Lendo", "Lido", "Marcado", "Intocado", "Fica"]);
    reading::start(&mut core.db(), ids[0]).unwrap();
    reading::end(&core.db(), ids[0]).unwrap();
    reading::complete(&mut core.db(), ids[1]).unwrap();
    reading::set_read(&mut core.db(), &[ids[2]], true).unwrap();
    let snapshot = |core: &Core| -> Vec<(ReadState, Option<i64>, Option<i64>, Option<i64>)> {
        ids[..3].iter().map(|id| (state(core, *id), column(core, *id, "completed_at"), column(core, *id, "acknowledged_at"), column(core, *id, "first_seen_at"))).collect()
    };
    let before = snapshot(&core);
    assert_eq!(before.iter().map(|s| s.0).collect::<Vec<_>>(), [ReadState::InProgress, ReadState::Read, ReadState::Read]);

    std::thread::sleep(Duration::from_millis(5));
    sync(&core, series, &[("Lendo", 0), ("Lido", 1), ("Marcado", 2), ("Intocado", 3), ("Fica", 4)]);
    assert_eq!(snapshot(&core), before, "sincronizar de novo não mexe no estado");

    sync(&core, series, &[("Fica", 4)]);
    let remaining: Vec<String> = sources::chapters_of(&core.db(), series).unwrap().into_iter().map(|c| c.remote_id).collect();
    assert_eq!(remaining, ["Lendo", "Lido", "Marcado", "Fica"], "o que tem histórico fica, o intocado sai");
    assert_eq!(snapshot(&core), before);
}

#[test]
fn uninstalling_the_extension_keeps_chapters_and_their_reading_state() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2", "Capítulo 3"]);
    reading::complete(&mut core.db(), ids[0]).unwrap();
    reading::start(&mut core.db(), ids[1]).unwrap();
    sources::save_chapter_progress(&core.db(), ids[1], 2, 8, 0.0).unwrap();
    reading::end(&core.db(), ids[1]).unwrap();
    let completed = info(&core, ids[0]).completed_at;

    install::remove(&core, EXT).unwrap();
    let stored = sources::stored_series(&core.db(), series).unwrap();
    let states: Vec<ReadState> = stored.chapters.iter().map(|c| c.read_state).collect();
    assert_eq!(states, [ReadState::Read, ReadState::InProgress, ReadState::Unread]);
    assert_eq!(stored.chapters[0].completed_at, completed);
    assert_eq!(stored.chapters[1].progress.as_ref().map(|p| (p.page_index, p.page_count)), Some((2, 8)));
    let reopened = sources::open_series(&core, series, None).unwrap();
    assert!(reopened.source_error.is_some());
    assert_eq!(reopened.chapters.iter().map(|c| c.read_state).collect::<Vec<_>>(), states);
}

#[test]
fn favoriting_twice_keeps_one_series_and_unfollowing_keeps_the_reading() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2"]);
    let total = |core: &Core| -> i64 { core.db().query_row("SELECT count(*) FROM online_series", [], |r| r.get(0)).unwrap() };
    let before = total(&core);
    sources::set_favorite(&core.db(), series, true).unwrap();
    sources::set_favorite(&core.db(), series, true).unwrap();
    assert_eq!(total(&core), before, "favoritar de novo não duplica");
    assert!(sources::card(&core.db(), series).unwrap().favorite);
    let favorite: i64 = core.db().query_row("SELECT favorite FROM online_series WHERE id = ?1", [series], |r| r.get(0)).unwrap();
    assert_eq!(favorite, 1);
    assert_eq!(sources::library_series(&core.db()).unwrap().iter().filter(|s| s.id == series).count(), 1);
    assert_eq!(found_series(&core, "obra"), series, "achar de novo na busca é a mesma obra");

    assert!(sources::set_following(&core.db(), series, true).unwrap().following);
    assert!(sources::card(&core.db(), series).unwrap().following);
    reading::complete(&mut core.db(), ids[0]).unwrap();
    reading::start(&mut core.db(), ids[1]).unwrap();
    reading::end(&core.db(), ids[1]).unwrap();
    assert!(!sources::set_following(&core.db(), series, false).unwrap().following);
    assert!(!sources::card(&core.db(), series).unwrap().following);
    let states: Vec<ReadState> = sources::chapters_of(&core.db(), series).unwrap().iter().map(|c| c.read_state).collect();
    assert_eq!(states, [ReadState::Read, ReadState::InProgress], "deixar de acompanhar não apaga a leitura");
}

#[test]
fn marking_a_whole_series_unread_keeps_every_position() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (series, ids) = synced_series(&core, "obra", &["Capítulo 1", "Capítulo 2"]);
    reading::start(&mut core.db(), ids[0]).unwrap();
    sources::save_chapter_progress(&core.db(), ids[0], 3, 10, 0.4).unwrap();
    reading::end(&core.db(), ids[0]).unwrap();

    sources::set_series_read(&mut core.db(), series, true).unwrap();
    assert!(sources::chapters_of(&core.db(), series).unwrap().iter().all(|c| c.read_state == ReadState::Read));
    assert_eq!(position(&core, ids[0]), Some((3, 10)));
    sources::set_series_read(&mut core.db(), series, false).unwrap();
    assert!(sources::chapters_of(&core.db(), series).unwrap().iter().all(|c| c.read_state == ReadState::Unread && c.completed_at.is_none()));
    assert_eq!(position(&core, ids[0]), Some((3, 10)), "a posição fica");
}

// ---------------------------------------------------------------------------
// Grupos de tradução (M13)
// ---------------------------------------------------------------------------

/// Capítulos com número e grupo, na ordem dada.
fn sync_groups(core: &Core, series: i64, chapters: &[(&str, &str, Option<&str>)]) -> Vec<i64> {
    let list: Vec<sources::SourceChapter> = chapters
        .iter()
        .enumerate()
        .map(|(order, (id, number, group))| sources::SourceChapter {
            chapter: Chapter { id: id.to_string(), title: format!("Capítulo {number}"), number: Some(number.to_string()), published_at: None, order: order as u32 },
            group: group.map(str::to_string),
        })
        .collect();
    sources::store_chapters(&mut core.db(), series, &list).unwrap()
}

#[test]
fn hiding_a_translation_group_keeps_its_progress_and_skips_its_chapters() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    // Dois grupos intercalados, com os mesmos números, e um capítulo sem grupo.
    let first = [("a1", "1", Some("Alfa")), ("b1", "1", Some("Beta")), ("a2", "2", Some("Alfa")), ("b2", "2", Some("Beta")), ("x3", "3", None)];
    sync_groups(&core, series, &first);
    let id = |remote: &str| chapter_id(&core, series, remote);
    let (a1, a2, b1, b2, x3) = (id("a1"), id("a2"), id("b1"), id("b2"), id("x3"));
    let view = sources::stored_series(&core.db(), series).unwrap();
    assert_eq!(view.groups.iter().map(|g| (g.name.as_str(), g.chapters, g.hidden)).collect::<Vec<_>>(), vec![("Alfa", 2, false), ("Beta", 2, false), ("", 1, false)]);
    assert_eq!(listed(&core, series, b1).group.as_deref(), Some("Beta"));
    assert_eq!(view.reading.chapter_count, 5);

    reading::set_read(&mut core.db(), &[b1], true).unwrap();
    sources::save_chapter_progress(&core.db(), b2, 3, 10, 0.0).unwrap();
    sources::set_hidden_groups(&mut core.db(), series, &["Beta".to_string()]).unwrap();

    let view = sources::stored_series(&core.db(), series).unwrap();
    assert!(listed(&core, series, b1).hidden && listed(&core, series, b2).hidden);
    assert!(!listed(&core, series, a1).hidden);
    assert_eq!((view.reading.chapter_count, view.reading.chapters_read), (3, 0), "contagens só com os grupos à vista");
    assert_eq!(view.reading.resume.as_ref().map(|r| r.chapter_id), Some(a1));
    assert_eq!(view.groups.iter().find(|g| g.name == "Beta").map(|g| g.hidden), Some(true));
    // Nada é apagado.
    assert_eq!(state(&core, b1), ReadState::Read);
    assert_eq!(position(&core, b2), Some((3, 10)));
    // O próximo capítulo pula o grupo escondido, mesmo partindo de um capítulo dele.
    assert_eq!(sources::neighbors(&core.db(), series, a1).unwrap(), (None, Some(a2)));
    assert_eq!(sources::neighbors(&core.db(), series, a2).unwrap(), (Some(a1), Some(x3)));
    assert_eq!(sources::neighbors(&core.db(), series, b1).unwrap(), (Some(a1), Some(a2)));

    // Capítulo novo de grupo escondido não conta como novidade nem vira aviso.
    sources::set_following(&core.db(), series, true).unwrap();
    let mut more = first.to_vec();
    more.extend([("a4", "4", Some("Alfa")), ("b4", "4", Some("Beta"))]);
    let fresh = sync_groups(&core, series, &more);
    assert_eq!(fresh.len(), 2);
    assert_eq!(new_count(&core, series), 1);
    let notice = prancha_core::notifications::chapters_discovered(&core.db(), series, &fresh).unwrap().unwrap();
    let recorded = prancha_core::notifications::record(&core.db(), &notice, 1).unwrap().unwrap();
    let body: String = core.db().query_row("SELECT body FROM notifications WHERE id = ?1", [recorded.id], |r| r.get(0)).unwrap();
    assert_eq!(body, "Capítulo 4 está disponível.");

    // Esconder todos não é aceito; mostrar de novo devolve tudo como estava.
    let all = ["Alfa".to_string(), "Beta".to_string(), String::new()];
    assert_eq!(sources::set_hidden_groups(&mut core.db(), series, &all).unwrap_err().code(), "invalid");
    sources::set_hidden_groups(&mut core.db(), series, &[]).unwrap();
    let view = sources::stored_series(&core.db(), series).unwrap();
    assert_eq!((view.reading.chapter_count, view.reading.chapters_read), (7, 1));
    assert!(view.groups.iter().all(|g| !g.hidden));
}

#[test]
fn a_series_with_one_group_shows_no_group_filter() {
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    sync_groups(&core, series, &[("a1", "1", Some("Alfa")), ("a2", "2", Some("Alfa"))]);
    assert!(sources::stored_series(&core.db(), series).unwrap().groups.is_empty());
    sync_groups(&core, series, &[("a1", "1", None), ("a2", "2", None)]);
    assert!(sources::stored_series(&core.db(), series).unwrap().groups.is_empty());
}

// ---------------------------------------------------------------------------
// Obra parecida na biblioteca (M24)
// ---------------------------------------------------------------------------

/// Outra obra da mesma extensão, com outro id remoto e o título dado.
fn other_series(core: &Core, like: i64, remote: &str, title: &str) -> i64 {
    let conn = core.db();
    conn.execute(
        "INSERT INTO online_series (extension_id, source_id, remote_id, title, created_at, updated_at)
         SELECT extension_id, source_id, ?2, ?3, 1, 1 FROM online_series WHERE id = ?1",
        rusqlite::params![like, remote, title],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn link_mal(core: &Core, series: i64, mal_id: i64) {
    core.db()
        .execute(
            "INSERT INTO mal_links (extension_id, source_id, remote_id, mal_id, origin, linked_at) SELECT extension_id, source_id, remote_id, ?2, 'manual', 1 FROM online_series WHERE id = ?1",
            rusqlite::params![series, mal_id],
        )
        .unwrap();
}

#[test]
fn a_series_already_kept_under_another_source_or_as_files_is_pointed_out() {
    use prancha_core::extensions::similar::{Similar, similar_in_library};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let opened = found_series(&core, "obra");
    core.db().execute("UPDATE online_series SET title = 'Torre dos Ventos' WHERE id = ?1", [opened]).unwrap();

    // Mesmo título em outra caixa, sem acento e com pontuação, mas fora da biblioteca: não conta.
    let kept = other_series(&core, opened, "outra", "TORRE DOS VENTOS!");
    let report = similar_in_library(&core.db(), opened).unwrap();
    assert!(!report.in_library);
    assert!(report.items.is_empty(), "obra que só passou por Explorar não é da biblioteca");

    sources::set_favorite(&core.db(), kept, true).unwrap();
    let report = similar_in_library(&core.db(), opened).unwrap();
    assert!(matches!(report.items.as_slice(), [Similar::Series { id, by_mal: false, .. }] if *id == kept));

    // Mesmo id do MyAnimeList com outro título também casa.
    let translated = other_series(&core, opened, "traduzida", "Tower of Winds");
    sources::set_following(&core.db(), translated, true).unwrap();
    assert_eq!(similar_in_library(&core.db(), opened).unwrap().items.len(), 1);
    link_mal(&core, opened, 4242);
    link_mal(&core, translated, 4242);
    let items = similar_in_library(&core.db(), opened).unwrap().items;
    assert!(items.iter().any(|i| matches!(i, Similar::Series { id, by_mal: true, .. } if *id == translated)));

    // HQs locais com a mesma série.
    let comics_dir = tempfile::tempdir().unwrap();
    for n in 1..=2 {
        let path = comics_dir.path().join(format!("v{n}.cbz"));
        let pages = [("01.png", common::png(20, 30, n))];
        common::make_cbz(&path, &pages);
        let item = prancha_core::import::process_one(&core.db(), &core.paths.covers, &path, prancha_core::import::DuplicatePolicy::Allow);
        core.db().execute("UPDATE comics SET series = 'Torre dos ventos' WHERE id = ?1", [item.comic_id.unwrap()]).unwrap();
    }
    let items = similar_in_library(&core.db(), opened).unwrap().items;
    assert!(items.iter().any(|i| matches!(i, Similar::Comics { count: 2, .. })));

    // Guardar a obra aberta muda só o "já está na biblioteca".
    sources::set_favorite(&core.db(), opened, true).unwrap();
    let report = similar_in_library(&core.db(), opened).unwrap();
    assert!(report.in_library);
    assert!(!report.items.iter().any(|i| matches!(i, Similar::Series { id, .. } if *id == opened)), "a própria obra não aparece");
}

#[test]
fn a_title_with_nothing_left_after_cleanup_matches_nothing() {
    use prancha_core::extensions::similar::similar_in_library;
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let opened = found_series(&core, "obra");
    core.db().execute("UPDATE online_series SET title = '?!' WHERE id = ?1", [opened]).unwrap();
    let other = other_series(&core, opened, "outra", "…");
    sources::set_favorite(&core.db(), other, true).unwrap();
    core.db().execute("INSERT INTO comics (path, file_name, format, fingerprint, title, series, added_at, updated_at) VALUES ('x', 'x', 'cbz', 'f', 'x', '!!', 1, 1)", []).unwrap();
    assert!(similar_in_library(&core.db(), opened).unwrap().items.is_empty());
}

// ---------------------------------------------------------------------------
// Ações em lote na biblioteca (M26)
// ---------------------------------------------------------------------------

/// Duas HQs importadas (arquivos de verdade) e uma obra guardada com três capítulos.
fn batch_library(core: &Core) -> (tempfile::TempDir, Vec<i64>, Vec<std::path::PathBuf>, i64) {
    let files = tempfile::tempdir().unwrap();
    let mut comics = Vec::new();
    let mut paths = Vec::new();
    for n in 1..=2 {
        let path = files.path().join(format!("hq{n}.cbz"));
        common::make_cbz(&path, &[("01.png", common::png(20, 30, n))]);
        let item = prancha_core::import::process_one(&core.db(), &core.paths.covers, &path, prancha_core::import::DuplicatePolicy::Allow);
        comics.push(item.comic_id.unwrap());
        paths.push(path);
    }
    let series = found_series(core, "obra");
    sync_groups(core, series, &[("b1", "1", Some("Alfa")), ("b2", "2", Some("Beta")), ("b3", "3", Some("Alfa"))]);
    sources::set_favorite(&core.db(), series, true).unwrap();
    (files, comics, paths, series)
}

#[test]
fn a_batch_action_reaches_every_selected_comic_and_series() {
    use prancha_core::batch::{BatchAction, Selection, apply};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (_files, comics, _paths, series) = batch_library(&core);
    let selection = Selection { comics: comics.clone(), series: vec![series, series] };

    let outcome = apply(&core, &selection, &BatchAction::Favorite { value: true }).unwrap();
    assert_eq!((outcome.comics, outcome.series), (2, 1), "repetidos contam uma vez");
    let favorites: i64 = core.db().query_row("SELECT count(*) FROM comics WHERE favorite = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(favorites, 2);

    let collection = prancha_core::library::create_collection(&core.db(), "Lote").unwrap();
    apply(&core, &selection, &BatchAction::AddToCollection { collection_id: collection }).unwrap();
    let (in_comics, in_series): (i64, i64) = core
        .db()
        .query_row(
            "SELECT (SELECT count(*) FROM comic_collections WHERE collection_id = ?1), (SELECT count(*) FROM series_collections WHERE collection_id = ?1)",
            [collection],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((in_comics, in_series), (2, 1));

    apply(&core, &selection, &BatchAction::Read { value: true }).unwrap();
    let completed: i64 = core.db().query_row("SELECT count(*) FROM comics WHERE status = 'completed'", [], |r| r.get(0)).unwrap();
    assert_eq!(completed, 2);
    let view = sources::stored_series(&core.db(), series).unwrap();
    assert_eq!(view.reading.chapters_read, 3);
    // Marcação manual: nada entra na fila do MyAnimeList.
    let queued: i64 = core.db().query_row("SELECT count(*) FROM mal_sync_queue", [], |r| r.get(0)).unwrap();
    assert_eq!(queued, 0);

    apply(&core, &selection, &BatchAction::Read { value: false }).unwrap();
    let unread: i64 = core.db().query_row("SELECT count(*) FROM comics WHERE status = 'unread'", [], |r| r.get(0)).unwrap();
    assert_eq!(unread, 2);
    assert_eq!(sources::stored_series(&core.db(), series).unwrap().reading.chapters_read, 0);
}

#[test]
fn a_batch_with_one_missing_item_changes_nothing() {
    use prancha_core::batch::{BatchAction, Selection, apply};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (_files, comics, _paths, series) = batch_library(&core);
    let selection = Selection { comics: vec![comics[0], comics[1], 999_999], series: vec![series] };
    assert!(apply(&core, &selection, &BatchAction::Favorite { value: true }).is_err());
    assert!(apply(&core, &selection, &BatchAction::Remove).is_err());
    let favorites: i64 = core.db().query_row("SELECT count(*) FROM comics WHERE favorite = 1", [], |r| r.get(0)).unwrap();
    let left: i64 = core.db().query_row("SELECT count(*) FROM comics", [], |r| r.get(0)).unwrap();
    assert_eq!((favorites, left), (0, 2));

    // Uma coleção apagada no meio do caminho também não deixa nada pela metade.
    let collection = prancha_core::library::create_collection(&core.db(), "Some").unwrap();
    prancha_core::library::delete_collection(&core.db(), collection).unwrap();
    let valid = Selection { comics: comics.clone(), series: vec![series] };
    assert!(apply(&core, &valid, &BatchAction::AddToCollection { collection_id: collection }).is_err());
    let linked: i64 = core.db().query_row("SELECT count(*) FROM comic_collections", [], |r| r.get(0)).unwrap();
    assert_eq!(linked, 0);
}

#[test]
fn removing_in_batch_keeps_the_files_on_disk() {
    use prancha_core::batch::{BatchAction, Selection, apply};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (_files, comics, paths, series) = batch_library(&core);
    let outcome = apply(&core, &Selection { comics: comics.clone(), series: vec![series] }, &BatchAction::Remove).unwrap();
    assert_eq!((outcome.comics, outcome.series), (2, 1));
    let left: i64 = core.db().query_row("SELECT count(*) FROM comics", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
    assert!(paths.iter().all(|p| p.exists()), "os arquivos continuam no disco");
    assert!(sources::library_series(&core.db()).unwrap().iter().all(|s| s.id != series), "a obra sai da biblioteca");
}

#[test]
fn downloading_in_batch_queues_the_visible_chapters_of_each_series() {
    use prancha_core::batch::{BatchAction, Selection, apply};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let (_files, comics, _paths, series) = batch_library(&core);
    sources::set_hidden_groups(&mut core.db(), series, &["Beta".to_string()]).unwrap();
    let outcome = apply(&core, &Selection { comics, series: vec![series] }, &BatchAction::Download).unwrap();
    assert_eq!(outcome.downloads, 2, "o capítulo do grupo escondido fica fora");
    let queued: i64 = core.db().query_row("SELECT count(DISTINCT chapter_id) FROM chapter_downloads", [], |r| r.get(0)).unwrap();
    assert_eq!(queued, 2);
}

// ---------------------------------------------------------------------------
// Novidades em Notificações › Capítulos novos (M21)
// ---------------------------------------------------------------------------

/// Sincroniza de novo depois de um instante, para o `first_seen_at` dos capítulos novos ser maior.
fn later_sync(core: &Core, series: i64, chapters: &[(&str, &str, Option<&str>)]) -> Vec<i64> {
    std::thread::sleep(Duration::from_millis(3));
    sync_groups(core, series, chapters)
}

#[test]
fn the_feed_lists_what_arrived_after_the_first_sync_of_library_series() {
    use prancha_core::extensions::chapter_feed::{FeedQuery, FeedState, feed};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    sources::set_following(&core.db(), series, true).unwrap();
    sync_groups(&core, series, &[("c1", "1", Some("Alfa")), ("c2", "2", Some("Alfa"))]);
    assert!(feed(&core.db(), &FeedQuery::default()).unwrap().items.is_empty(), "o histórico da primeira sincronização não é novidade");

    later_sync(&core, series, &[("c1", "1", Some("Alfa")), ("c2", "2", Some("Alfa")), ("c3", "3", Some("Alfa")), ("c3b", "3", Some("Beta"))]);
    later_sync(&core, series, &[("c1", "1", Some("Alfa")), ("c2", "2", Some("Alfa")), ("c3", "3", Some("Alfa")), ("c3b", "3", Some("Beta")), ("c4", "4", Some("Alfa"))]);
    let page = feed(&core.db(), &FeedQuery::default()).unwrap();
    let titles: Vec<&str> = page.items.iter().map(|i| i.chapter.title.as_str()).collect();
    assert_eq!(titles, ["Capítulo 4", "Capítulo 3", "Capítulo 3"], "o mais recente primeiro");
    assert!(page.items.iter().all(|i| i.series_id == series && i.seen_at > 0));
    assert_eq!(page.next_cursor, None);

    // Grupo escondido sai; obra fora da biblioteca também.
    sources::set_hidden_groups(&mut core.db(), series, &["Beta".to_string()]).unwrap();
    assert_eq!(feed(&core.db(), &FeedQuery::default()).unwrap().items.len(), 2);
    let other = other_series(&core, series, "fora", "Outra obra");
    sync_groups(&core, other, &[("o1", "1", None)]);
    later_sync(&core, other, &[("o1", "1", None), ("o2", "2", None)]);
    assert!(feed(&core.db(), &FeedQuery::default()).unwrap().items.iter().all(|i| i.series_id == series));

    // Marcar como lido à mão tira do "só não lidos", põe em "lidos" e não vai ao MyAnimeList.
    let four = page.items[0].chapter.id;
    reading::set_read(&mut core.db(), &[four], true).unwrap();
    let unread = feed(&core.db(), &FeedQuery { state: FeedState::Unread, ..Default::default() }).unwrap();
    assert!(unread.items.iter().all(|i| i.chapter.id != four));
    let read = feed(&core.db(), &FeedQuery { state: FeedState::Read, ..Default::default() }).unwrap();
    assert_eq!(read.items.iter().map(|i| i.chapter.id).collect::<Vec<_>>(), [four]);
    let queued: i64 = core.db().query_row("SELECT count(*) FROM mal_sync_queue", [], |r| r.get(0)).unwrap();
    assert_eq!(queued, 0);
}

#[test]
fn feed_pages_never_split_chapters_that_arrived_together() {
    use prancha_core::extensions::chapter_feed::{FeedQuery, feed};
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let series = found_series(&core, "obra");
    sources::set_favorite(&core.db(), series, true).unwrap();
    let mut list: Vec<(String, String)> = vec![("p0".into(), "0".into())];
    let as_refs = |list: &[(String, String)]| list.iter().map(|(id, n)| (id.clone(), n.clone())).collect::<Vec<_>>();
    sync_groups(&core, series, &as_refs(&list).iter().map(|(a, b)| (a.as_str(), b.as_str(), None)).collect::<Vec<_>>());
    for batch in 1..=3 {
        list.push((format!("p{batch}a"), format!("{batch}")));
        list.push((format!("p{batch}b"), format!("{batch}.5")));
        let refs = as_refs(&list);
        later_sync(&core, series, &refs.iter().map(|(a, b)| (a.as_str(), b.as_str(), None)).collect::<Vec<_>>());
    }
    let first = feed(&core.db(), &FeedQuery { limit: Some(3), ..Default::default() }).unwrap();
    assert_eq!(first.items.len(), 4, "a página fecha o grupo do último capítulo");
    let cursor = first.next_cursor.expect("há mais");
    let second = feed(&core.db(), &FeedQuery { limit: Some(3), before: Some(cursor), ..Default::default() }).unwrap();
    assert_eq!(second.items.len(), 2);
    assert_eq!(second.next_cursor, None);
    let mut all: Vec<i64> = first.items.iter().chain(&second.items).map(|i| i.chapter.id).collect();
    all.dedup();
    assert_eq!(all.len(), 6);
}

// ---------------------------------------------------------------------------
// Repositórios do Mihon no formato atual: a loja `index.pb` (protobuf, em gzip) que substituiu o `repo.json`
// ---------------------------------------------------------------------------

mod mihon_store {
    use std::collections::HashMap;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};

    use super::MIHON_KEY;
    use super::http::{Reply, Server, serve};

    /// A página de erro do GitHub para um arquivo que não existe: HTML de uns 220 KB, maior que o limite de um manifesto.
    pub fn github_not_found() -> Vec<u8> {
        let mut page = b"<!DOCTYPE html><html><head><title>Page not found \xc2\xb7 GitHub</title></head><body>".to_vec();
        page.resize(224_753 - 14, b' ');
        page.extend_from_slice(b"</body></html>");
        page
    }

    type Files = Arc<Mutex<HashMap<String, (u16, Vec<u8>, bool)>>>;

    /// Um repositório servido do jeito do GitHub: o que não existe responde 404 com a página grande.
    pub struct Site {
        pub server: Server,
        files: Files,
    }

    impl Site {
        pub fn new() -> Self {
            let files: Files = Default::default();
            let served = files.clone();
            let server = serve(move |seen| match served.lock().unwrap().get(&seen.path) {
                Some((status, body, true)) => Reply::status(*status).body(body.clone()),
                // O servidor promete mais bytes do que manda: o download fica pela metade.
                Some((status, body, false)) => Reply::status(*status).body(body.clone()).without_length().header("Content-Length", &(body.len() * 2).to_string()),
                None => Reply::status(404).body(github_not_found()).header("Content-Type", "text/html; charset=utf-8"),
            });
            Site { server, files }
        }

        pub fn url(&self, path: &str) -> String {
            self.server.url(path)
        }

        pub fn put(&self, path: &str, body: impl Into<Vec<u8>>) {
            self.files.lock().unwrap().insert(path.to_string(), (200, body.into(), true));
        }

        pub fn answer(&self, path: &str, status: u16, body: impl Into<Vec<u8>>) {
            self.files.lock().unwrap().insert(path.to_string(), (status, body.into(), true));
        }

        pub fn cut_short(&self, path: &str, body: impl Into<Vec<u8>>) {
            self.files.lock().unwrap().insert(path.to_string(), (200, body.into(), false));
        }

        pub fn remove(&self, path: &str) {
            self.files.lock().unwrap().remove(path);
        }

        pub fn requested(&self, path: &str) -> usize {
            self.server.seen().iter().filter(|s| s.path == path).count()
        }
    }

    /// Uma extensão como o Keiyoushi publica hoje, com o pacote numa release do GitHub.
    pub fn extension(slug: &str, version: &str, warning: &str) -> Value {
        let release = format!("https://github.com/keiyoushi/extensions/releases/download/f8f1cfa-2/tachiyomi-pt.{slug}-v{version}");
        json!({
            "name": slug,
            "packageName": format!("eu.kanade.tachiyomi.extension.pt.{slug}"),
            "resources": {
                "apkUrl": format!("{release}.apk"),
                "iconUrl": format!("https://cdn.jsdelivr.net/gh/keiyoushi/extensions-source@main/src/pt/{slug}/res/mipmap-xhdpi/ic_launcher.png"),
                "jarUrl": format!("{release}.jar"),
            },
            "extensionLib": "1.6",
            "versionCode": "106003",
            "versionName": version,
            "contentWarning": warning,
            "sources": [{ "id": "551908063793499841", "name": slug, "language": "pt-BR", "homeUrl": format!("https://{slug}.com") }],
        })
    }

    pub fn store_json(extensions: &[Value]) -> Vec<u8> {
        serde_json::to_vec_pretty(&json!({
            "name": "Keiyoushi",
            "badgeLabel": "KEI",
            "signingKey": MIHON_KEY,
            "contact": { "website": "https://keiyoushi.github.io", "discord": "https://discord.gg/x" },
            "iconUrl": "https://keiyoushi.github.io/android-chrome-192x192.png",
            "extensionList": { "extensions": extensions },
        }))
        .unwrap()
    }

    fn varint(mut value: u64, out: &mut Vec<u8>) {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    fn bytes(field: u64, value: &[u8], out: &mut Vec<u8>) {
        varint(field << 3 | 2, out);
        varint(value.len() as u64, out);
        out.extend_from_slice(value);
    }

    fn text(field: u64, value: &Value, out: &mut Vec<u8>) {
        if let Some(value) = value.as_str() {
            bytes(field, value.as_bytes(), out);
        }
    }

    fn number(field: u64, value: u64, out: &mut Vec<u8>) {
        varint(field << 3, out);
        varint(value, out);
    }

    /// O mesmo conteúdo em protobuf, com os números de campo do Mihon e o `jarUrl` (501) do Suwayomi.
    fn extension_pb(e: &Value) -> Vec<u8> {
        let mut out = Vec::new();
        text(1, &e["name"], &mut out);
        text(2, &e["packageName"], &mut out);
        let mut resources = Vec::new();
        text(1, &e["resources"]["apkUrl"], &mut resources);
        text(2, &e["resources"]["iconUrl"], &mut resources);
        text(501, &e["resources"]["jarUrl"], &mut resources);
        bytes(3, &resources, &mut out);
        text(4, &e["extensionLib"], &mut out);
        number(5, e["versionCode"].as_str().and_then(|v| v.parse().ok()).unwrap_or(1), &mut out);
        text(6, &e["versionName"], &mut out);
        let warning = match e["contentWarning"].as_str() {
            Some("CONTENT_WARNING_SAFE") => 1,
            Some("CONTENT_WARNING_MIXED") => 2,
            Some("CONTENT_WARNING_NSFW") => 3,
            _ => 0,
        };
        if warning != 0 {
            number(7, warning, &mut out);
        }
        for source in e["sources"].as_array().into_iter().flatten() {
            let mut s = Vec::new();
            number(1, source["id"].as_str().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) as u64, &mut s);
            text(2, &source["name"], &mut s);
            text(3, &source["language"], &mut s);
            text(4, &source["homeUrl"], &mut s);
            // Campo que este Prancha não conhece: tem de ser ignorado.
            bytes(5, b"https://espelho.exemplo.com", &mut s);
            bytes(8, &s, &mut out);
        }
        out
    }

    pub fn store_pb_raw(extensions: &[Value], list_url: Option<&str>) -> Vec<u8> {
        let mut out = Vec::new();
        bytes(1, b"Keiyoushi", &mut out);
        bytes(2, b"KEI", &mut out);
        bytes(3, MIHON_KEY.as_bytes(), &mut out);
        let mut contact = Vec::new();
        bytes(1, b"https://keiyoushi.github.io", &mut contact);
        bytes(2, b"https://discord.gg/x", &mut contact);
        bytes(4, &contact, &mut out);
        bytes(5, b"https://keiyoushi.github.io/android-chrome-192x192.png", &mut out);
        match list_url {
            Some(url) => bytes(102, url.as_bytes(), &mut out),
            None => {
                let mut list = Vec::new();
                for e in extensions {
                    bytes(1, &extension_pb(e), &mut list);
                }
                bytes(101, &list, &mut out);
            }
        }
        out
    }

    pub fn list_pb(extensions: &[Value]) -> Vec<u8> {
        let mut list = Vec::new();
        for e in extensions {
            bytes(1, &extension_pb(e), &mut list);
        }
        list
    }

    pub fn gzip(data: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    /// `index.pb` como o Keiyoushi publica: protobuf comprimido em gzip.
    pub fn store_pb(extensions: &[Value]) -> Vec<u8> {
        gzip(&store_pb_raw(extensions, None))
    }

    /// O `repo.json` legado, como existiu até 16/12/2026.
    pub fn legacy_repo(index_v2: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({ "index_v2": index_v2, "meta": { "name": "Keiyoushi", "website": "https://keiyoushi.github.io", "signingKeyFingerprint": MIHON_KEY } })).unwrap()
    }

    /// Catálogo do tamanho do real: 1731 extensões, como o `index.json` de 17/12/2026.
    pub fn keiyoushi_sized(count: usize) -> Vec<Value> {
        let warnings = ["CONTENT_WARNING_SAFE", "CONTENT_WARNING_MIXED", "CONTENT_WARNING_NSFW"];
        (0..count).map(|at| extension(&format!("fonte{at:04}"), "1.6.3", warnings[at % 3])).collect()
    }
}

fn astratoons(version: &str) -> Value {
    mihon_store::extension("astratoons", version, "CONTENT_WARNING_SAFE")
}

const ASTRATOONS: &str = "eu.kanade.tachiyomi.extension.pt.astratoons";

/// O Keiyoushi de hoje: sem `repo.json`, com a loja em `index.pb` e a mesma loja em JSON no `index.json`.
fn keiyoushi_today(extensions: &[Value]) -> mihon_store::Site {
    let site = mihon_store::Site::new();
    site.put("/index.pb", mihon_store::store_pb(extensions));
    site.put("/index.json", mihon_store::store_json(extensions));
    site
}

/// O estado que o Prancha 0.14.0 gravou para o Keiyoushi: o endereço do `repo.json` e o catálogo de 8/11/2026.
fn stored_like_0_14(core: &Core, site: &mihon_store::Site, extensions: &[Value]) -> String {
    stored_like_0_14_at(core, &site.url("/repo.json"), &site.url("/index.json"), extensions)
}

/// A linha que o Prancha 0.14.0 gravou para o Keiyoushi: o endereço do `repo.json` e o catálogo que ele leu do `index.json`.
fn stored_like_0_14_at(core: &Core, repo_json: &str, index_json: &str, extensions: &[Value]) -> String {
    let id = "mihon-antigo";
    core.db()
        .execute(
            "INSERT INTO source_repositories (id, url, name, website, index_url, public_key, key_fingerprint, status, last_sync_at, last_success_at, extension_count, added_at)
             VALUES (?1, ?2, 'Keiyoushi', 'https://keiyoushi.github.io', ?3, ?4, ?4, 'ok', 1, 1, ?5, 1)",
            rusqlite::params![id, repo_json, index_json, MIHON_KEY, extensions.len() as i64],
        )
        .unwrap();
    for e in extensions {
        let entry = json!({
            "id": e["packageName"], "name": e["name"], "version": e["versionName"], "languages": ["pt-BR"], "runtime": suwayomi::RUNTIME, "apiVersion": "1",
            "minAppVersion": APP_VERSION, "artifactUrl": e["resources"]["jarUrl"], "size": 0, "sha256": "", "signatureUrl": "", "contentRating": "general",
            "sources": [{ "id": "551908063793499841", "name": e["name"], "language": "pt-BR", "contentRating": "general" }],
            "capabilities": { "network": true, "storage": false, "authentication": false, "allowedHosts": [] },
        });
        core.db()
            .execute("INSERT INTO repository_extensions (repository_id, extension_id, name, version, entry) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![id, e["packageName"].as_str(), e["name"].as_str(), e["versionName"].as_str(), entry.to_string()])
            .unwrap();
    }
    id.to_string()
}

fn catalog_version(core: &Core, extension_id: &str) -> Option<String> {
    repository::catalog(&core.db(), &CatalogQuery { limit: Some(5000), ..Default::default() }, APP_VERSION).unwrap().into_iter().find(|i| i.entry.id == extension_id).map(|i| i.entry.version)
}

#[test]
fn an_error_page_over_the_limit_still_reports_its_status() {
    let page = mihon_store::github_not_found();
    assert!(page.len() as u64 > LIMITS.max_bytes);
    let server = serve(move |seen| {
        let reply = Reply::status(404).body(page.clone());
        if seen.path == "/sem-tamanho" { reply.without_length() } else { reply }
    });
    for path in ["/declarado", "/sem-tamanho"] {
        let response = fetch(&server.url(path), Access::Public).unwrap_or_else(|e| panic!("{path}: {e:?}"));
        assert_eq!(response.status, 404, "{path}");
        assert!(response.body.len() as u64 <= LIMITS.max_bytes, "o corpo de um erro também respeita o limite: {path}");
    }
}

#[test]
fn the_current_keiyoushi_layout_is_read_from_index_pb() {
    let (_dir, core) = core();
    let extensions = [astratoons("1.6.3"), mihon_store::extension("mista", "1.0.0", "CONTENT_WARNING_MIXED"), mihon_store::extension("adulta", "2.1.0", "CONTENT_WARNING_NSFW"), json!({ "name": "quebrada" })];
    let site = keiyoushi_today(&extensions);
    let store = site.url("/index.pb");

    // O endereço que o Keiyoushi divulga, a pasta e o `repo.json` antigo levam à mesma loja.
    for address in [store.clone(), site.server.base.clone(), site.url("/"), site.url("/repo.json")] {
        let preview = repository::preview(&core, &address).unwrap_or_else(|e| panic!("{address}: {e}"));
        assert_eq!((preview.url.as_str(), preview.name.as_str(), preview.fingerprint.as_str(), preview.extension_count), (store.as_str(), "Keiyoushi", MIHON_KEY, 3), "{address}");
        assert!(preview.external);
        assert_eq!(preview.website.as_deref(), Some("https://keiyoushi.github.io"));
    }

    let added = repository::add(&core, &store, MIHON_KEY).unwrap();
    assert_eq!((added.url.as_str(), added.status.as_str(), added.extension_count), (store.as_str(), "ok", 3));
    let items = repository::catalog(&core.db(), &CatalogQuery::default(), APP_VERSION).unwrap();
    let astra = items.iter().find(|i| i.entry.id == ASTRATOONS).unwrap();
    assert_eq!(astra.entry.version, "1.6.3");
    assert_eq!(astra.entry.artifact_url, "https://github.com/keiyoushi/extensions/releases/download/f8f1cfa-2/tachiyomi-pt.astratoons-v1.6.3.jar");
    assert_eq!(astra.entry.content_rating, "general");
    assert!(items.iter().filter(|i| i.entry.id != ASTRATOONS).all(|i| i.entry.content_rating == "adult"));
    assert_eq!(repository::sync(&core, &added.id).unwrap().status, "ok");
    assert_eq!(site.requested("/index.json"), 0, "a loja é lida uma vez, pelo endereço que o repositório divulga");
}

#[test]
fn a_legacy_repo_json_leads_to_the_store_it_names() {
    let (_dir, core) = core();
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    site.remove("/index.json");
    site.put("/legado/repo.json", mihon_store::legacy_repo(&site.url("/index.pb")));
    let preview = repository::preview(&core, &site.url("/legado/repo.json")).unwrap();
    assert_eq!((preview.url.as_str(), preview.extension_count), (site.url("/index.pb").as_str(), 1));
}

#[test]
fn a_repository_saved_with_the_removed_repo_json_moves_to_the_store() {
    let (_dir, core) = core();
    let old = [astratoons("1.6.2"), mihon_store::extension("antiga", "1.0.0", "CONTENT_WARNING_SAFE")];
    let site = keiyoushi_today(&[astratoons("1.6.3"), mihon_store::extension("nova", "1.0.0", "CONTENT_WARNING_SAFE")]);
    let id = stored_like_0_14(&core, &site, &old);
    assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some("1.6.2"));

    // O `repo.json` foi apagado: o GitHub responde a página de 404.
    let info = repository::sync(&core, &id).unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    assert_eq!((info.status.as_str(), info.url.as_str(), info.extension_count, info.last_error.as_deref()), ("ok", site.url("/index.pb").as_str(), 2, None));
    assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some("1.6.3"), "o catálogo mostrado é o que acabou de ser lido");
    assert_eq!(catalog_ids(&core), ["eu.kanade.tachiyomi.extension.pt.astratoons", "eu.kanade.tachiyomi.extension.pt.nova"]);
}

#[test]
fn a_moved_store_still_answers_to_the_pinned_key() {
    let (_dir, core) = core();
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    let id = stored_like_0_14(&core, &site, &[astratoons("1.6.2")]);
    let other = mihon_store::store_pb_raw(&[astratoons("1.6.3")], None);
    // Troca só os bytes da chave: o protobuf não é texto, e convertê-lo para String estragaria os comprimentos.
    let at = other.windows(MIHON_KEY.len()).position(|w| w == MIHON_KEY.as_bytes()).expect("a chave está na loja");
    let mut changed = other.clone();
    changed[at..at + MIHON_KEY.len()].copy_from_slice("b".repeat(64).as_bytes());
    site.put("/index.pb", mihon_store::gzip(&changed));
    assert_eq!(code(repository::sync(&core, &id)), "repo_key_changed");
    let info = repository::get(&core.db(), &id).unwrap();
    assert_eq!((info.status.as_str(), info.url.as_str()), ("key_changed", site.url("/repo.json").as_str()), "nem o endereço muda sem a revisão");
    assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some("1.6.2"));
}

#[test]
fn a_catalog_the_size_of_keiyoushi_is_read_whole_in_both_formats() {
    let extensions = mihon_store::keiyoushi_sized(1731);
    let json_bytes = mihon_store::store_json(&extensions);
    let pb = mihon_store::store_pb(&extensions);
    assert!(json_bytes.len() > 1_000_000, "{}", json_bytes.len());
    for (path, body) in [("/index.pb", pb.clone()), ("/loja.json", json_bytes), ("/sem-gzip.pb", mihon_store::store_pb_raw(&extensions, None))] {
        let (_dir, core) = core();
        let site = mihon_store::Site::new();
        site.put(path, body);
        let added = repository::add(&core, &site.url(path), MIHON_KEY).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(added.extension_count, 1731, "{path}");
        let items = repository::catalog(&core.db(), &CatalogQuery { limit: Some(5000), ..Default::default() }, APP_VERSION).unwrap();
        assert_eq!(items.len(), 1731, "{path}");
    }

    // Lista em outro arquivo (`extensionListUrl`), também aceita pelo Mihon.
    let (_dir, core) = core();
    let site = mihon_store::Site::new();
    site.put("/lista.pb", mihon_store::gzip(&mihon_store::list_pb(&extensions)));
    site.put("/index.pb", mihon_store::gzip(&mihon_store::store_pb_raw(&[], Some(&site.url("/lista.pb")))));
    assert_eq!(repository::add(&core, &site.url("/index.pb"), MIHON_KEY).unwrap().extension_count, 1731);
}

#[test]
fn the_index_limit_counts_the_unpacked_bytes_and_refuses_only_above_it() {
    const MAX_INDEX: usize = 8 * 1024 * 1024;
    let (_dir, core) = core();
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    let added = repository::add(&core, &site.url("/index.pb"), MIHON_KEY).unwrap();

    // Logo abaixo do limite: aceito, mesmo com mais de 8 mil extensões.
    // O tamanho de cada extensão varia um pouco com o número no nome: mede a média em mil e fica a 3% do limite.
    let sample = mihon_store::store_pb_raw(&mihon_store::keiyoushi_sized(1000), None).len();
    let many = mihon_store::keiyoushi_sized(MAX_INDEX * 1000 / sample * 97 / 100);
    let near = mihon_store::store_pb_raw(&many, None);
    assert!(near.len() < MAX_INDEX && near.len() > MAX_INDEX * 9 / 10, "{}", near.len());
    site.put("/index.pb", mihon_store::gzip(&near));
    assert_eq!(repository::sync(&core, &added.id).unwrap().extension_count as usize, many.len());

    // Um gzip pequeno que se expande além do limite é recusado sem trocar o catálogo.
    let mut bomb = mihon_store::store_pb_raw(&[astratoons("1.6.3")], None);
    bomb.resize(MAX_INDEX + 1024, 0);
    let packed = mihon_store::gzip(&bomb);
    assert!(packed.len() < 64 * 1024, "{}", packed.len());
    site.put("/index.pb", packed);
    let error = repository::sync(&core, &added.id).unwrap_err();
    assert!(error.to_string().contains("limite"), "{error}");
    assert_eq!(repository::get(&core.db(), &added.id).unwrap().extension_count as usize, many.len());
}

#[test]
fn a_broken_store_keeps_the_last_catalog_and_the_next_good_one_recovers() {
    let (_dir, core) = core();
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    let added = repository::add(&core, &site.url("/index.pb"), MIHON_KEY).unwrap();

    let mut failures: Vec<(&str, Box<dyn Fn()>)> = Vec::new();
    failures.push(("protobuf quebrado", Box::new(|| site.put("/index.pb", mihon_store::gzip(&[0x0a, 0xff, 0xff, 0x01])))));
    failures.push(("gzip cortado", Box::new(|| site.put("/index.pb", mihon_store::store_pb(&[astratoons("1.6.4")])[..40].to_vec()))));
    failures.push(("JSON quebrado", Box::new(|| site.put("/index.pb", b"{\"name\": \"Keiyoushi\", ".to_vec()))));
    failures.push(("download interrompido", Box::new(|| site.cut_short("/index.pb", mihon_store::store_pb(&[astratoons("1.6.4")])))));
    failures.push(("HTTP 500", Box::new(|| site.answer("/index.pb", 500, "erro"))));
    failures.push(("HTTP 404", Box::new(|| site.remove("/index.pb"))));
    for (case, break_it) in &failures {
        break_it();
        let error = repository::sync(&core, &added.id).unwrap_err();
        let info = repository::get(&core.db(), &added.id).unwrap();
        assert_eq!((info.status.as_str(), info.extension_count), ("error", 1), "{case}");
        assert_eq!(info.last_error.as_deref(), Some(error.to_string().as_str()), "{case}");
        assert!(!error.to_string().contains("maior que o limite"), "{case}: {error}");
        assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some("1.6.3"), "{case}");
    }
    // A mensagem diz o que o servidor respondeu.
    site.answer("/index.pb", 500, "erro");
    assert!(repository::sync(&core, &added.id).unwrap_err().to_string().contains("500"));
    site.remove("/index.pb");
    assert!(repository::sync(&core, &added.id).unwrap_err().to_string().contains("404"));

    site.put("/index.pb", mihon_store::store_pb(&[astratoons("1.6.4")]));
    let info = repository::sync(&core, &added.id).unwrap();
    assert_eq!((info.status.as_str(), info.last_error.as_deref()), ("ok", None));
    assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some("1.6.4"));
}

// Instalação pelo Suwayomi: um servidor de mentira que responde como o v2.4.2366 de verdade.

#[derive(Clone)]
enum InstallOutcome {
    Installs(&'static str),
    Fails(&'static str),
    NotInstalled,
}

struct StoreSuwayomi {
    server: http::Server,
    outcome: Arc<std::sync::Mutex<InstallOutcome>>,
}

impl StoreSuwayomi {
    fn new(outcome: InstallOutcome) -> Self {
        let outcome = Arc::new(std::sync::Mutex::new(outcome));
        let shared = outcome.clone();
        let server = serve(move |seen| {
            let call: Value = serde_json::from_slice(&seen.body).unwrap();
            let query = call["query"].as_str().unwrap();
            let data = |field: &str, value: Value| Reply::ok(json!({ "data": { field: value } }).to_string());
            let error = |field: &str, message: &str| Reply::ok(json!({ "data": { field: null }, "errors": [{ "message": format!("Exception while fetching data (/{field}) : {message}\r\n\r\neu.kanade.tachiyomi.network.HttpException: {message}\n\tat suwayomi.tachidesk.manga.impl.extension.Extension.fetchExtensionFile(Extension.kt:1)") }] }).to_string());
            if query.contains("addExtensionStore") {
                // Como o servidor real: o `repo.json` apagado responde 404.
                return if call["variables"]["u"].as_str().unwrap().ends_with("/repo.json") {
                    error("addExtensionStore", "HTTP error 404")
                } else {
                    data("addExtensionStore", json!({ "extensionStore": { "signingKey": MIHON_KEY } }))
                };
            }
            if query.contains("fetchExtensions") {
                return data("fetchExtensions", json!({ "extensions": [{ "pkgName": ASTRATOONS }] }));
            }
            if query.contains("updateExtension") {
                return match shared.lock().unwrap().clone() {
                    InstallOutcome::Installs(version) => data(
                        "updateExtension",
                        json!({ "extension": { "isInstalled": true, "versionName": version, "source": { "nodes": [{ "id": "551908063793499841", "name": "Astratoons", "lang": "pt-BR", "contentWarning": "SAFE", "supportsLatest": true }] } } }),
                    ),
                    InstallOutcome::Fails(message) => error("updateExtension", message),
                    InstallOutcome::NotInstalled => data("updateExtension", json!({ "extension": { "isInstalled": false, "versionName": "1.6.3", "source": { "nodes": [] } } })),
                };
            }
            Reply::status(404)
        });
        StoreSuwayomi { server, outcome }
    }

    fn set(&self, outcome: InstallOutcome) {
        *self.outcome.lock().unwrap() = outcome;
    }

    fn stores_added(&self) -> Vec<String> {
        self.server.seen().iter().filter_map(|s| serde_json::from_slice::<Value>(&s.body).ok()).filter(|c| c["query"].as_str().is_some_and(|q| q.contains("addExtensionStore"))).map(|c| c["variables"]["u"].as_str().unwrap().to_string()).collect()
    }
}

/// O componente já baixado, como na máquina de quem usa: só os arquivos que `ensure_component` confere.
fn core_with_store_bridge(fake: &StoreSuwayomi) -> (tempfile::TempDir, Core) {
    let (dir, core) = core();
    let component = dir.path().join("suwayomi").join(suwayomi::VERSION);
    for file in [suwayomi::JAVA, "bin/Suwayomi-Server.jar"] {
        std::fs::create_dir_all(component.join(file).parent().unwrap()).unwrap();
        std::fs::write(component.join(file), b"falso").unwrap();
    }
    suwayomi::attach(&core, &fake.server.base).unwrap();
    (dir, core)
}

#[test]
fn installing_from_a_repository_saved_with_repo_json_uses_the_store_address() {
    let fake = StoreSuwayomi::new(InstallOutcome::Installs("1.6.3"));
    let (_dir, core) = core_with_store_bridge(&fake);
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    let id = stored_like_0_14(&core, &site, &[astratoons("1.6.2")]);

    // Antes de sincronizar: o que a pessoa tem no app depois de 16/12.
    let installed = install::install(&core, &id, ASTRATOONS).unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    assert_eq!(fake.stores_added().last().map(String::as_str), Some(site.url("/index.pb").as_str()), "o componente recebe a loja, e não o arquivo apagado");
    assert_eq!(installed.version, "1.6.3", "vale a versão que o componente instalou, e não a do catálogo antigo");
    assert_eq!(installed.sources.len(), 1);
    assert_eq!(repository::get(&core.db(), &id).unwrap().url, site.url("/index.pb"));
}

#[test]
fn a_mihon_install_that_fails_records_nothing_and_can_be_tried_again() {
    let fake = StoreSuwayomi::new(InstallOutcome::Fails("HTTP error 404"));
    let (_dir, core) = core_with_store_bridge(&fake);
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    let added = repository::add(&core, &site.url("/index.pb"), MIHON_KEY).unwrap();

    for (outcome, status) in [(InstallOutcome::Fails("HTTP error 404"), Some("404")), (InstallOutcome::Fails("HTTP error 403"), Some("403")), (InstallOutcome::Fails("HTTP error 500"), Some("500")), (InstallOutcome::NotInstalled, None)] {
        fake.set(outcome);
        let error = install::install(&core, &added.id, ASTRATOONS).unwrap_err();
        assert!(install::list(&core.db()).unwrap().is_empty(), "{error}");
        if let Some(status) = status {
            assert_eq!(error.code(), "extension_download", "{error}");
            assert!(error.to_string().contains(status) && error.to_string().contains("pacote"), "{error}");
        } else {
            assert_eq!(error.code(), "extension_install");
        }
    }

    fake.set(InstallOutcome::Installs("1.6.3"));
    assert_eq!(install::install(&core, &added.id, ASTRATOONS).unwrap().version, "1.6.3");
    assert_eq!(code(install::install(&core, &added.id, ASTRATOONS)), "extension_installed");
    assert_eq!(install::list(&core.db()).unwrap().len(), 1);
}

/// O que a nuvem guarda de um repositório e das extensões dele, como outro aparelho da conta mandou.
fn synced_catalog(core: &Core, repository_url: &str, fingerprint: &str, extensions: &[&str]) {
    let conn = core.db();
    conn.execute("INSERT INTO sync_account (id, user_id, provider, secret, expires_at, signed_in_at) VALUES (1, 'u1', 'google', x'00', 0, 0)", []).unwrap();
    let item = |kind: &str, key: &str, data: Value| {
        conn.execute("INSERT INTO sync_remote_items (kind, key, data) VALUES (?1, ?2, ?3)", rusqlite::params![kind, key, data.to_string()]).unwrap();
    };
    item("repository", repository_url, json!({ "t": "repository", "url": repository_url, "fingerprint": fingerprint, "enabled": true, "removed": false, "at": 1 }));
    for id in extensions {
        item("extension", id, json!({ "t": "extension", "id": id, "runtime": "mihon", "repository_url": repository_url, "version": "1.6.3", "enabled": true, "removed": false, "at": 1 }));
    }
}

fn completed(repositories: usize, extensions: usize) -> sync::Completed {
    sync::Completed { repositories, extensions, works: 0 }
}

#[test]
fn the_account_brings_the_mihon_repository_and_its_extensions() {
    let fake = StoreSuwayomi::new(InstallOutcome::Fails("HTTP error 500"));
    let (_dir, core) = core_with_store_bridge(&fake);
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    synced_catalog(&core, &site.url("/index.pb"), MIHON_KEY, &[ASTRATOONS]);

    // O repositório entra, a extensão falha e só volta a ser tentada depois da espera ou quando a pessoa manda sincronizar.
    assert_eq!(sync::complete(&core).unwrap(), completed(1, 0));
    fake.set(InstallOutcome::Installs("1.6.3"));
    assert_eq!(sync::complete(&core).unwrap(), completed(0, 0));
    core.sync.request();
    assert_eq!(sync::complete(&core).unwrap(), completed(0, 1));
    let installed = install::list(&core.db()).unwrap();
    assert_eq!((installed.len(), installed[0].id.as_str(), installed[0].sources.len()), (1, ASTRATOONS, 1));
    assert_eq!(library::get_setting(&core.db(), "plugins.online").unwrap(), Some(json!(true)), "Explorar aparece com as fontes");

    // O que a pessoa remove daqui não volta sozinho.
    install::remove(&core, ASTRATOONS).unwrap();
    core.sync.request();
    assert_eq!(sync::complete(&core).unwrap(), completed(0, 0));
}

#[test]
fn the_account_brings_nothing_without_the_trusted_key_or_with_online_reading_off() {
    let fake = StoreSuwayomi::new(InstallOutcome::Installs("1.6.3"));
    let (_dir, core) = core_with_store_bridge(&fake);
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    synced_catalog(&core, &site.url("/index.pb"), &"0".repeat(64), &[ASTRATOONS]);
    assert_eq!(sync::complete(&core).unwrap(), completed(0, 0), "outra chave que a do outro aparelho");
    assert!(repository::list(&core.db()).unwrap().is_empty());

    let (_other_dir, other) = core_with_store_bridge(&fake);
    synced_catalog(&other, &site.url("/index.pb"), MIHON_KEY, &[ASTRATOONS]);
    for choice in ["plugins.online", "sync.installSources"] {
        library::set_setting(&other.db(), choice, &json!(false)).unwrap();
        assert_eq!(sync::complete(&other).unwrap(), completed(0, 0), "a pessoa desligou {choice} aqui");
        other.db().execute("DELETE FROM settings WHERE key = ?1", [choice]).unwrap();
    }
    other.db().execute("DELETE FROM sync_account", []).unwrap();
    assert_eq!(sync::complete(&other).unwrap(), completed(0, 0), "saiu da conta");
}

#[test]
fn an_extension_of_the_account_uses_the_same_repository_saved_with_the_old_address() {
    let fake = StoreSuwayomi::new(InstallOutcome::Installs("1.6.3"));
    let (_dir, core) = core_with_store_bridge(&fake);
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    stored_like_0_14(&core, &site, &[astratoons("1.6.2")]);
    synced_catalog(&core, &site.url("/index.pb"), MIHON_KEY, &[ASTRATOONS]);
    assert_eq!(sync::complete(&core).unwrap().extensions, 1);
    assert_eq!(install::list(&core.db()).unwrap().len(), 1);
}

#[test]
fn a_store_the_component_cannot_read_is_reported_as_the_repository() {
    let fake = StoreSuwayomi::new(InstallOutcome::Installs("1.6.3"));
    let (_dir, core) = core_with_store_bridge(&fake);
    let site = keiyoushi_today(&[astratoons("1.6.3")]);
    site.put("/repo.json", mihon_store::legacy_repo(&site.url("/index.pb")));
    let id = stored_like_0_14(&core, &site, &[astratoons("1.6.2")]);
    // Um repositório que só o Prancha consegue ler pelo `repo.json` e o componente não: o erro é do repositório, e não da fonte.
    core.db().execute("UPDATE source_repositories SET url = ?2 WHERE id = ?1", rusqlite::params![id, site.url("/sumiu/repo.json")]).unwrap();
    let error = install::install(&core, &id, ASTRATOONS).unwrap_err();
    assert!(!error.to_string().starts_with("A fonte respondeu"), "{error}");
    assert!(error.to_string().contains("404"), "{error}");
    assert!(install::list(&core.db()).unwrap().is_empty());
}

// Com a internet e um Suwayomi v2.4.2366 de verdade já no ar (java -jar), apontado por PRANCHA_SUWAYOMI_URL.
// Rode com `PRANCHA_SUWAYOMI_URL=http://127.0.0.1:4567 cargo test --test extensions real_store -- --ignored --nocapture`.
#[test]
#[ignore = "depende da internet e de um Suwayomi no ar"]
fn real_store_keiyoushi_today_installs_astratoons_through_a_real_suwayomi() {
    let base = std::env::var("PRANCHA_SUWAYOMI_URL").expect("PRANCHA_SUWAYOMI_URL");
    let address = std::env::var("PRANCHA_KEIYOUSHI_URL").unwrap_or_else(|_| "https://github.com/keiyoushi/extensions/raw/repo/index.pb".into());
    let dir = tempfile::tempdir().unwrap();
    let start = |dir: &std::path::Path| {
        let core = Core::init(dir.to_path_buf(), Arc::new(|_, _| {})).unwrap();
        let component = dir.join("suwayomi").join(suwayomi::VERSION);
        for file in [suwayomi::JAVA, "bin/Suwayomi-Server.jar"] {
            std::fs::create_dir_all(component.join(file).parent().unwrap()).unwrap();
            std::fs::write(component.join(file), b"falso").unwrap();
        }
        suwayomi::attach(&core, &base).unwrap();
        core
    };
    let core = start(dir.path());

    let started = Instant::now();
    let preview = repository::preview(&core, &address).unwrap();
    println!("prévia: {} extensões, chave {}, endereço {} ({:?})", preview.extension_count, preview.fingerprint, preview.url, started.elapsed());
    assert_eq!((preview.name.as_str(), preview.fingerprint.as_str()), ("Keiyoushi", MIHON_KEY));
    let added = repository::add(&core, &preview.url, &preview.fingerprint).unwrap();
    assert_eq!(added.extension_count as usize, preview.extension_count);
    let version = catalog_version(&core, ASTRATOONS).expect("a Astratoons está no catálogo");
    println!("catálogo: {} extensões; Astratoons {version}", added.extension_count);

    let installed = install::install(&core, &added.id, ASTRATOONS).unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    println!("instalada: {} {} com {} fonte(s)", installed.name, installed.version, installed.sources.len());
    assert_eq!(installed.version, version);
    assert!(!installed.sources.is_empty());
    drop(core);

    // Reabre a mesma pasta: o repositório e a extensão continuam lá.
    let core = start(dir.path());
    let again = install::list(&core.db()).unwrap();
    assert_eq!(again.iter().map(|e| (e.id.as_str(), e.version.as_str())).collect::<Vec<_>>(), [(ASTRATOONS, version.as_str())]);
    assert_eq!(repository::sync(&core, &added.id).unwrap().status, "ok");
    install::remove(&core, ASTRATOONS).unwrap();
}

/// A Astratoons 1.6.2 como estava no catálogo da pessoa (índice de 08/11/2026): o pacote saiu da release `b035310-2`.
fn astratoons_of_november() -> Value {
    let mut extension = astratoons("1.6.2");
    let release = "https://github.com/keiyoushi/extensions/releases/download/b035310-2/tachiyomi-pt.astratoons-v1.6.2";
    extension["resources"]["jarUrl"] = json!(format!("{release}.jar"));
    extension["resources"]["apkUrl"] = json!(format!("{release}.apk"));
    extension
}

fn real_core(dir: &std::path::Path, base: &str) -> Core {
    let mut core = Core::init(dir.to_path_buf(), Arc::new(|_, _| {})).unwrap();
    core.net = Arc::new(Net::new(true));
    let component = dir.join("suwayomi").join(suwayomi::VERSION);
    for file in [suwayomi::JAVA, "bin/Suwayomi-Server.jar"] {
        std::fs::create_dir_all(component.join(file).parent().unwrap()).unwrap();
        std::fs::write(component.join(file), b"falso").unwrap();
    }
    suwayomi::attach(&core, base).unwrap();
    core
}

// O estado de quem usava o 0.14.0: endereço do `repo.json` (apagado) e catálogo de novembro, com a Astratoons 1.6.2.
// Rode com `PRANCHA_SUWAYOMI_URL=http://127.0.0.1:4567 cargo test --test extensions real_repository_saved -- --ignored --nocapture`.
// PRANCHA_KEIYOUSHI_FOLDER troca a pasta (padrão: https://github.com/keiyoushi/extensions/raw/repo).
#[test]
#[ignore = "depende da internet e de um Suwayomi no ar"]
fn real_repository_saved_by_0_14_recovers_and_installs_through_a_real_suwayomi() {
    let base = std::env::var("PRANCHA_SUWAYOMI_URL").expect("PRANCHA_SUWAYOMI_URL");
    let folder = std::env::var("PRANCHA_KEIYOUSHI_FOLDER").unwrap_or_else(|_| "https://github.com/keiyoushi/extensions/raw/repo".into());
    let dir = tempfile::tempdir().unwrap();
    let core = real_core(dir.path(), &base);
    let id = stored_like_0_14_at(&core, &format!("{folder}/repo.json"), &format!("{folder}/index.json"), &[astratoons_of_november()]);
    assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some("1.6.2"));

    // Direto em Instalar, como na captura de tela: sem sincronizar antes.
    let installed = install::install(&core, &id, ASTRATOONS).unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    let info = repository::get(&core.db(), &id).unwrap();
    println!("instalada: {} {} com {} fonte(s); repositório agora em {} com {} extensões", installed.name, installed.version, installed.sources.len(), info.url, info.extension_count);
    assert_eq!((info.status.as_str(), info.url.as_str()), ("ok", format!("{folder}/index.pb").as_str()));
    assert_eq!(catalog_version(&core, ASTRATOONS).as_deref(), Some(installed.version.as_str()), "o catálogo e a instalação dizem a mesma versão");
    assert_ne!(installed.version, "1.6.2");
    assert!(!installed.sources.is_empty());
    install::remove(&core, ASTRATOONS).unwrap();
}

// Os dois tipos de repositório lado a lado, com a rede de verdade: o de demonstração do Prancha (WASM assinado) e o Keiyoushi.
#[test]
#[ignore = "depende da internet e de um Suwayomi no ar"]
fn real_native_and_mihon_repositories_work_side_by_side() {
    let base = std::env::var("PRANCHA_SUWAYOMI_URL").expect("PRANCHA_SUWAYOMI_URL");
    let keiyoushi = std::env::var("PRANCHA_KEIYOUSHI_URL").unwrap_or_else(|_| "https://github.com/keiyoushi/extensions/raw/repo/index.pb".into());
    let dir = tempfile::tempdir().unwrap();
    let core = real_core(dir.path(), &base);

    let demo = repository::preview(&core, "https://raw.githubusercontent.com/CAKeysama/prancha/main/extensions/demo-repo/prancha-repo.json").unwrap();
    let demo = repository::add(&core, &demo.url, &demo.fingerprint).unwrap();
    let mihon = repository::preview(&core, &keiyoushi).unwrap();
    let mihon = repository::add(&core, &mihon.url, &mihon.fingerprint).unwrap();
    let all = repository::sync_all(&core).unwrap();
    println!("{}", all.iter().map(|r| format!("{} {} {} extensões", r.name, r.status, r.extension_count)).collect::<Vec<_>>().join("; "));
    assert!(all.iter().all(|r| r.status == "ok" && r.last_error.is_none()));

    let acervo = install::install(&core, &demo.id, "prancha.demonstracao.acervo").unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    let popular = sources::popular(&core, &acervo.id, &acervo.sources[0].id, 1, None, None).unwrap();
    println!("demonstração: {} {}, {} obra(s) na primeira página", acervo.name, acervo.version, popular.results.len());
    assert!(!popular.results.is_empty());
    let astratoons = install::install(&core, &mihon.id, ASTRATOONS).unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    println!("Keiyoushi: {} {}", astratoons.name, astratoons.version);
    assert_eq!(install::list(&core.db()).unwrap().len(), 2);
    install::remove(&core, ASTRATOONS).unwrap();
    install::remove(&core, &acervo.id).unwrap();
}

// O pacote que sumiu da release continua dando 404, agora com a causa certa e sem registro falso.
// Use um Suwayomi limpo (sem a loja do Keiyoushi), em PRANCHA_SUWAYOMI_URL.
#[test]
#[ignore = "depende da internet e de um Suwayomi limpo no ar"]
fn real_suwayomi_reports_a_removed_package_as_404() {
    let base = std::env::var("PRANCHA_SUWAYOMI_URL").expect("PRANCHA_SUWAYOMI_URL");
    let dir = tempfile::tempdir().unwrap();
    let core = real_core(dir.path(), &base);
    let site = mihon_store::Site::new();
    site.put("/index.pb", mihon_store::store_pb(&[astratoons_of_november()]));
    let added = repository::add(&core, &site.url("/index.pb"), MIHON_KEY).unwrap();

    for _ in 0..2 {
        let error = install::install(&core, &added.id, ASTRATOONS).unwrap_err();
        println!("{}: {error}", error.code());
        assert_eq!(error.code(), "extension_download");
        assert!(error.to_string().contains("404"), "{error}");
        assert!(install::list(&core.db()).unwrap().is_empty(), "nada fica registrado");
    }
}

// O Suwayomi traz só a casca de android.os.LocaleList (todo método lança "Stub!"). A ToonLivre 1.6.91 chama
// LocaleList.getDefault() ao montar o cabeçalho de idioma de cada pedido, então falhava antes de falar com o site.
// Aqui o próprio Prancha inicia um Suwayomi de verdade, como no Windows, e a fonte é chamada pelo caminho do app.
// Rode no Linux com `PRANCHA_SUWAYOMI_JAR=<Suwayomi-Server-v2.4.2366.jar> PRANCHA_JAVA=$(which java)
// cargo test --test extensions real_toonlivre -- --ignored --nocapture`. PRANCHA_KEIYOUSHI_URL troca o endereço do Keiyoushi.
#[cfg(unix)]
#[test]
#[ignore = "depende da internet, do jar do Suwayomi e de um Java"]
fn real_toonlivre_reaches_the_site_through_the_suwayomi_started_by_prancha() {
    const TOONLIVRE: &str = "eu.kanade.tachiyomi.extension.pt.mangalivre";
    let jar = std::env::var("PRANCHA_SUWAYOMI_JAR").expect("PRANCHA_SUWAYOMI_JAR");
    let java = std::env::var("PRANCHA_JAVA").expect("PRANCHA_JAVA");
    let keiyoushi = std::env::var("PRANCHA_KEIYOUSHI_URL").unwrap_or_else(|_| "https://github.com/keiyoushi/extensions/raw/repo/index.pb".into());
    let dir = tempfile::tempdir().unwrap();
    let component = dir.path().join("suwayomi").join(suwayomi::VERSION);
    std::fs::create_dir_all(component.join("bin")).unwrap();
    std::fs::create_dir_all(component.join("jre/bin")).unwrap();
    std::os::unix::fs::symlink(&jar, component.join("bin/Suwayomi-Server.jar")).unwrap();
    std::os::unix::fs::symlink(&java, component.join(suwayomi::JAVA)).unwrap();
    let core = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();

    let preview = repository::preview(&core, &keiyoushi).unwrap();
    let added = repository::add(&core, &preview.url, &preview.fingerprint).unwrap();
    let extension = install::install(&core, &added.id, TOONLIVRE).unwrap_or_else(|e| panic!("{}: {e}", e.code()));
    println!("instalada: {} {}", extension.name, extension.version);
    let source = &extension.sources[0];

    for (name, outcome) in [
        ("populares", sources::popular(&core, &extension.id, &source.id, 1, None, None)),
        ("busca", sources::search(&core, &extension.id, &source.id, "a", 1, None, None)),
    ] {
        match outcome {
            Ok(page) => {
                println!("{name}: {} obra(s)", page.results.len());
                assert!(!page.results.is_empty(), "{name}");
            }
            Err(error) => {
                println!("{name}: {}: {error}", error.code());
                assert!(!error.to_string().contains("Stub!"), "{name}: {error}");
            }
        }
    }
    install::remove(&core, TOONLIVRE).unwrap();
}

// ---------------------------------------------------------------------------
// Recomendados do Início
// ---------------------------------------------------------------------------

/// Uma fonte com obras de ação e de romance, e três de ação já na biblioteca.
fn core_with_taste() -> (tempfile::TempDir, Arc<Core>, FakeSuwayomi) {
    let mut works: Vec<FakeWork> = (1..=3).map(|n| fake_work(&format!("Lida {n}"), &["Action", "Fantasy"], &["Action", "Fantasy"])).collect();
    works.extend((1..=6).map(|n| fake_work(&format!("Romance {n}"), &["Romance"], &["Romance"])));
    works.extend((1..=14).map(|n| fake_work(&format!("Ação {n}"), &["Ação"], &["Ação"])));
    let fake = FakeSuwayomi::new(works, Duration::ZERO);
    let (dir, core) = core_with_bridge(&fake);
    for series in bridged_list(&core).results.iter().filter(|series| series.title.starts_with("Lida")) {
        sources::set_favorite(&core.db(), series.id, true).unwrap();
    }
    (dir, core, fake)
}

fn list_calls(fake: &FakeSuwayomi) -> usize {
    fake.server.seen().iter().filter(|seen| String::from_utf8_lossy(&seen.body).contains("fetchSourceManga")).count()
}

fn suggested(core: &Core, now: i64) -> Vec<String> {
    suggestions::shelf_at(core, now).unwrap().into_iter().map(|item| item.series.title).collect()
}

const DAY: i64 = 24 * 60 * 60 * 1000;

#[test]
fn suggestions_follow_the_library_and_leave_out_what_is_already_there() {
    let (_dir, core, fake) = core_with_taste();
    let now = prancha_core::db::now_ms();
    let before = list_calls(&fake);
    assert!(!suggestions::refresh(&core).unwrap());
    assert_eq!(list_calls(&fake), before, "com a leitura online desligada, nenhuma fonte é consultada");

    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    assert!(suggested(&core, now).is_empty(), "sem candidatas ainda, nada aparece");
    assert!(suggestions::refresh(&core).unwrap());
    assert_eq!(list_calls(&fake), before + 2, "Populares e Recentes");
    assert!(!suggestions::refresh(&core).unwrap(), "uma vez por dia");
    assert_eq!(list_calls(&fake), before + 2);

    let shelf = suggestions::shelf_at(&core, now).unwrap();
    assert_eq!(shelf.len(), 14, "o que não tem gênero em comum com a biblioteca fica de fora");
    assert!(shelf.iter().all(|item| item.series.title.starts_with("Ação") && item.because.starts_with("Lida")));
    assert_eq!(list_calls(&fake), before + 2, "a prateleira sai do banco, sem consultar a fonte");
}

#[test]
fn suggestions_stay_the_same_for_a_day_and_then_give_room_to_others() {
    let (_dir, core, _fake) = core_with_taste();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    suggestions::refresh(&core).unwrap();
    let now = prancha_core::db::now_ms();
    let first = suggested(&core, now);
    assert_eq!(suggested(&core, now + DAY / 2), first);
    let next = suggested(&core, now + DAY);
    assert!(next[..suggestions::SHELF].iter().any(|title| first[suggestions::SHELF..].contains(title)), "quem ficou de fora ontem entra hoje");

    let saved = stored_id(&core, &next[0]).unwrap();
    sources::set_favorite(&core.db(), saved, true).unwrap();
    assert_eq!(suggested(&core, now + DAY + 1), next[1..], "a que entrou na biblioteca sai, e as outras ficam no lugar");
}

#[test]
fn a_dismissed_suggestion_does_not_come_back_until_undone() {
    let (_dir, core, _fake) = core_with_taste();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    suggestions::refresh(&core).unwrap();
    let now = prancha_core::db::now_ms();
    let first = suggested(&core, now);
    let id = stored_id(&core, &first[0]).unwrap();
    suggestions::set_dismissed(&core.db(), id, true).unwrap();
    assert_eq!(suggested(&core, now), first[1..]);
    assert!(!suggested(&core, now + 3 * DAY).contains(&first[0]));
    suggestions::set_dismissed(&core.db(), id, false).unwrap();
    assert!(suggested(&core, now + 6 * DAY).contains(&first[0]));
}

#[test]
fn suggestions_wait_for_a_library_and_leave_with_the_source() {
    let (_dir, core, fake) = core_with_taste();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    let one = stored_id(&core, "Lida 1").unwrap();
    sources::set_favorite(&core.db(), one, false).unwrap();
    let before = list_calls(&fake);
    assert!(!suggestions::refresh(&core).unwrap());
    assert_eq!(list_calls(&fake), before, "com duas obras ainda não há gosto para seguir");
    sources::set_favorite(&core.db(), one, true).unwrap();
    suggestions::refresh(&core).unwrap();
    let now = prancha_core::db::now_ms();
    assert!(!suggested(&core, now).is_empty());
    install::set_enabled(&core.db(), BRIDGED, false).unwrap();
    assert!(suggested(&core, now).is_empty(), "sem a fonte, não haveria onde ler");
}

#[test]
fn a_source_that_fails_does_not_break_the_suggestions() {
    let (dir, core, fake) = core_with_taste();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    fake.works.lock().unwrap().clear();
    assert!(!suggestions::refresh(&core).unwrap());
    assert!(suggested(&core, prancha_core::db::now_ms()).is_empty());
    std::fs::write(dir.path().join("sugestoes.json"), b"{quebrado").unwrap();
    assert!(suggested(&core, prancha_core::db::now_ms()).is_empty(), "um arquivo ilegível é o mesmo que nenhum");
}

// ---------------------------------------------------------------------------
// Widgets do Android
// ---------------------------------------------------------------------------

#[test]
fn widgets_show_the_reading_and_the_new_chapters_of_the_sources() {
    use prancha_core::widgets;
    let (_dir, core, _repo) = core_with_fixture(&[]);
    let data = core.paths.data_dir.clone();
    let series = found_series(&core, "obra");
    sources::set_following(&core.db(), series, true).unwrap();
    sync_groups(&core, series, &[("c1", "1", None), ("c2", "2", None)]);
    let chapters: Vec<i64> = sources::chapters_of(&core.db(), series).unwrap().iter().map(|c| c.id).collect();
    reading::start(&mut core.db(), chapters[0]).unwrap();
    sources::save_chapter_progress(&core.db(), chapters[0], 2, 5, 0.0).unwrap();
    later_sync(&core, series, &[("c1", "1", None), ("c2", "2", None), ("c3", "3", None), ("c4", "4", None)]);

    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    library::set_setting(&core.db(), "appearance.theme", &json!("system")).unwrap();
    let missing = widgets::refresh(&data).unwrap();
    assert_eq!(missing, [series], "a capa ainda não está no aparelho");
    let shown = widgets::read(&core.paths);
    assert_eq!(shown.theme, "system");
    let work = &shown.reading[0];
    assert_eq!((work.work.as_str(), work.resume.as_str()), (format!("series:{series}").as_str(), format!("chapter:{}", chapters[0]).as_str()));
    assert_eq!((work.label.as_str(), work.page, work.pages, work.fresh), ("Cap. 1", 3, 5, 2));
    assert_eq!((shown.news_total, shown.news.len()), (1, 1));
    assert_eq!((shown.news[0].work.label.as_str(), shown.news[0].work.fresh), ("Cap. 4", 2));
    assert_eq!(shown.moments.len(), 1, "a sessão de leitura de hoje");
    assert_eq!(shown.panel, None, "a página não está no aparelho, e ninguém vai buscar");

    std::fs::write(sources::cover_file(&core.paths, series), b"capa").unwrap();
    assert!(widgets::refresh(&data).unwrap().is_empty());
    assert_eq!(widgets::read(&core.paths).reading[0].cover, Some(sources::cover_file(&core.paths, series)));

    // Com a leitura online desligada, as obras das fontes somem dos widgets como somem do app.
    library::set_setting(&core.db(), "plugins.online", &json!(false)).unwrap();
    widgets::refresh(&data).unwrap();
    let shown = widgets::read(&core.paths);
    assert!(shown.reading.is_empty() && shown.shelf.is_empty() && shown.news_total == 0 && shown.moments.is_empty());
}

#[test]
fn widgets_repeat_the_suggestions_of_the_day_and_can_follow_one() {
    use prancha_core::widgets;
    let (_dir, core, _fake) = core_with_taste();
    let data = core.paths.data_dir.clone();
    library::set_setting(&core.db(), "plugins.online", &json!(true)).unwrap();
    suggestions::refresh(&core).unwrap();
    widgets::refresh(&data).unwrap();
    assert!(widgets::read(&core.paths).suggestions.is_empty(), "o widget não monta a prateleira");

    let shelf = suggestions::shelf(&core).unwrap();
    widgets::refresh(&data).unwrap();
    let picks = widgets::read(&core.paths).suggestions;
    assert_eq!(picks.iter().map(|pick| pick.id).collect::<Vec<_>>(), shelf.iter().take(12).map(|item| item.series.id).collect::<Vec<_>>());

    assert!(widgets::follow(&data, picks[0].id).unwrap());
    assert!(sources::card(&core.db(), picks[0].id).unwrap().following);
    widgets::refresh(&data).unwrap();
    assert!(widgets::read(&core.paths).suggestions.iter().all(|pick| pick.id != picks[0].id), "quem entrou na biblioteca sai das recomendações");
}
