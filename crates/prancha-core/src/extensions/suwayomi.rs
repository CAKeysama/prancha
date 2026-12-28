//! Repositórios do Mihon rodam no Suwayomi-Server, um programa de terceiros que o Prancha baixa na primeira instalação
//! e controla como processo local. As extensões dele são código Java sem isolamento: a interface avisa antes de instalar.
//! Ele aceita pedidos de qualquer site aberto no navegador, então escuta só em 127.0.0.1, com porta e senha novas a cada início.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::net::TcpListener;
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::address::{self, decode, encode};
use super::doh::Provider;
use super::failure;
use super::identity::NumberedWork;
use super::net::{self, Cancel, Limits, NetError, Response};
use super::runtime::{Chapter, ComicDetails, ContentRating, Page, PublicationStatus, ReadingDirection, SearchPage, SearchResult, SourceInfo};
use super::signing::sha256_hex;
use super::sources::SourceChapter;
use crate::core::Core;
use crate::error::{AppError, AppResult};

pub const RUNTIME: &str = "suwayomi";
pub const EVENT_PROGRESS: &str = "component:progress";

pub const VERSION: &str = "v2.4.2366";
#[cfg(not(target_os = "linux"))]
mod package {
    pub const URL: &str = "https://github.com/Suwayomi/Suwayomi-Server/releases/download/v2.4.2366/Suwayomi-Server-v2.4.2366-windows-x64.zip";
    pub const SHA256: &str = "b955f374a8d94b8d1c2750ae28fa7eb2066b479957561b5ba9cf8ac993c8fc13";
    pub const BYTES: u64 = 343_828_201;
    pub const JAVA: &str = "jre/bin/javaw.exe";
}
#[cfg(target_os = "linux")]
mod package {
    pub const URL: &str = "https://github.com/Suwayomi/Suwayomi-Server/releases/download/v2.4.2366/Suwayomi-Server-v2.4.2366-linux-x64.tar.gz";
    pub const SHA256: &str = "7a469f8c820e65305f795d61f1776c783919884531497b587bdff898a7e0fa73";
    pub const BYTES: u64 = 337_841_487;
    pub const JAVA: &str = "jre/bin/java";
}
pub const JAR: &str = "bin/Suwayomi-Server.jar";
pub const JAVA: &str = package::JAVA;
/// Classes do Android que o Suwayomi só traz como casca (todo método lança "Stub!"). Vem antes dele no classpath.
/// Gerado por `node scripts/build-suwayomi-compat.mjs` a partir de `crates/prancha-core/suwayomi-compat/src`.
const COMPAT_JAR: &str = "prancha-compat.jar";
const COMPAT_BYTES: &[u8] = include_bytes!("../../suwayomi-compat/prancha-compat.jar");
const USER: &str = "prancha";

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
const START_TIMEOUT: Duration = Duration::from_secs(120);
const START_STEP: Duration = Duration::from_millis(250);
/// As chamadas passam pelo site da fonte, que pode ser lento.
const CALL_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_REPLY_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MESSAGE_CHARS: usize = 300;

/// Sem processo até o primeiro uso, e nada aqui impede o app de abrir.
#[derive(Default)]
pub struct Suwayomi {
    installing: Mutex<()>,
    server: Mutex<Option<Server>>,
    /// Endereço local que passa pela verificação anti-robô (ver solver.rs). Sem ele (testes), o servidor não pede.
    pub solver_url: std::sync::OnceLock<String>,
    /// Porta do túnel do DNS sobre HTTPS (dns_proxy.rs), aberto no primeiro início com a opção ligada.
    dns_proxy: std::sync::OnceLock<Option<u16>>,
}

struct Server {
    /// Só falta nos testes, que falam com um servidor já no ar.
    child: Option<Child>,
    /// Fechado pelo Windows quando o Prancha termina, mesmo em uma falha, e leva o processo junto.
    #[cfg(windows)]
    _job: Option<OwnedHandle>,
    /// No Linux, a thread que abriu o processo fica viva enquanto isto existir (ver `spawn_with_app`).
    #[cfg(target_os = "linux")]
    _parent: Option<std::sync::mpsc::Sender<()>>,
    client: Client,
}

impl Server {
    fn is_running(&mut self) -> bool {
        self.child.as_mut().is_none_or(|child| matches!(child.try_wait(), Ok(None)))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Clone)]
struct Client {
    http: reqwest::Client,
    base: String,
    password: String,
}

fn failed(code: &'static str, message: impl Into<String>) -> AppError {
    AppError::user(code, message)
}

// ---------------------------------------------------------------------------
// Componente
// ---------------------------------------------------------------------------

fn root(core: &Core) -> PathBuf {
    core.paths.data_dir.join("suwayomi")
}

fn is_complete(dir: &Path) -> bool {
    dir.join(JAR).is_file() && dir.join(JAVA).is_file()
}

/// Grava o jar de compatibilidade na pasta do componente quando falta ou mudou (uma versão nova do Prancha).
fn place_compat(dir: &Path) -> AppResult<()> {
    let path = dir.join(COMPAT_JAR);
    if std::fs::read(&path).is_ok_and(|current| current == COMPAT_BYTES) {
        return Ok(());
    }
    let partial = dir.join(format!("{COMPAT_JAR}.part"));
    let written = std::fs::write(&partial, COMPAT_BYTES).and_then(|()| std::fs::rename(&partial, &path));
    match written {
        Ok(()) => Ok(()),
        // No Windows, um servidor ainda aberto prende o arquivo. O antigo continua servindo até o próximo início.
        Err(error) if path.is_file() => {
            log::warn!("suwayomi: não foi possível trocar {COMPAT_JAR}: {error}");
            let _ = std::fs::remove_file(&partial);
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

/// O ponto de entrada que o manifesto do jar declara, o mesmo que `-jar` usaria.
fn main_class(jar: &Path) -> AppResult<String> {
    let file = std::fs::File::open(jar)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| failed("component_start", e.to_string()))?;
    let mut manifest = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("META-INF/MANIFEST.MF").map_err(|e| failed("component_start", e.to_string()))?, &mut manifest)?;
    manifest_main_class(&manifest).ok_or_else(|| failed("component_start", "O jar do componente não declara o ponto de entrada."))
}

fn manifest_main_class(manifest: &str) -> Option<String> {
    manifest.lines().find_map(|line| line.strip_prefix("Main-Class:")).map(|name| name.trim().to_string()).filter(|name| !name.is_empty())
}

/// O jar do Prancha primeiro: a classe dele vale no lugar da casca que está dentro do Suwayomi.
fn class_path() -> AppResult<std::ffi::OsString> {
    std::env::join_paths([COMPAT_JAR, JAR]).map_err(|e| failed("component_start", e.to_string()))
}

fn report(core: &Core, stage: &str, percent: u64) {
    (core.emit)(EVENT_PROGRESS, json!({ "stage": stage, "percent": percent }));
}

/// Sem um provedor de TLS, o reqwest entra em pânico ao montar o cliente, mesmo para falar só com 127.0.0.1.
fn http() -> reqwest::ClientBuilder {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder().no_proxy()
}

/// Grava o pacote em disco, sem guardar na memória, e só aceita o conteúdo esperado.
pub fn fetch_package(url: &str, file: &Path, sha256: &str, size: u64, progress: impl Fn(u64) + Send + 'static) -> AppResult<()> {
    let client = http()
        .user_agent(concat!("Prancha/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(STALL_TIMEOUT)
        .read_timeout(STALL_TIMEOUT)
        .build()
        .map_err(|e| failed("component_download", e.to_string()))?;
    let (request, path) = (client.get(url), file.to_path_buf());
    let work = async move {
        let network = |e: reqwest::Error| NetError::Network(e.to_string());
        let mut response = request.send().await.map_err(network)?;
        if !response.status().is_success() {
            return Err(NetError::Network(format!("resposta {}", response.status())));
        }
        let mut writer = File::create(&path).map_err(|e| NetError::Network(e.to_string()))?;
        let (mut hasher, mut done) = (Sha256::new(), 0u64);
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            done += chunk.len() as u64;
            if done > size {
                return Err(NetError::TooLarge);
            }
            writer.write_all(&chunk).map_err(|e| NetError::Network(e.to_string()))?;
            hasher.update(&chunk);
            progress(done);
        }
        writer.flush().map_err(|e| NetError::Network(e.to_string()))?;
        Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>())
    };
    let digest = net::wait(work, None, Instant::now() + DOWNLOAD_TIMEOUT).map_err(|error| {
        log::warn!("componente: {error}");
        failed("component_download", "Não foi possível baixar o componente destas extensões. Confira a conexão e tente de novo.")
    })?;
    if digest != sha256 {
        return Err(failed("component_hash", "O componente baixado não é o esperado e foi descartado."));
    }
    Ok(())
}

/// Só o Java e o servidor saem do pacote: ele também traz um aplicativo Electron, que o Prancha não usa.
/// Por fora de tudo há uma pasta com o nome da versão.
fn wanted(path: &Path) -> Option<PathBuf> {
    let inside: PathBuf = path.components().skip(1).collect();
    let plain = path.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    (plain && (inside.starts_with("jre") || inside == Path::new(JAR))).then_some(inside)
}

fn write_entry(entry: &mut impl std::io::Read, out: &Path) -> AppResult<()> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::io::copy(entry, &mut File::create(out)?)?;
    Ok(())
}

/// O pacote é um zip no Windows e um tar.gz no Linux.
pub fn unpack(package: &Path, target: &Path) -> AppResult<()> {
    let mut magic = [0u8; 2];
    let gzip = std::io::Read::read_exact(&mut File::open(package)?, &mut magic).is_ok() && magic == [0x1f, 0x8b];
    if gzip { unpack_tar(package, target)? } else { unpack_zip(package, target)? }
    if is_complete(target) { Ok(()) } else { Err(broken("faltam arquivos")) }
}

fn broken(why: impl std::fmt::Display) -> AppError {
    failed("component_package", format!("O componente baixado não pôde ser aberto: {why}."))
}

fn unpack_tar(package: &Path, target: &Path) -> AppResult<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(std::io::BufReader::new(File::open(package)?)));
    for entry in archive.entries().map_err(broken)? {
        let mut entry = entry.map_err(broken)?;
        let path = entry.path().map_err(broken)?.into_owned();
        let Some(inside) = wanted(&path).filter(|_| entry.header().entry_type().is_file()) else { continue };
        let out = target.join(inside);
        write_entry(&mut entry, &out)?;
        // O Java e os programas dele precisam poder ser executados.
        #[cfg(unix)]
        if entry.header().mode().is_ok_and(|mode| mode & 0o111 != 0) {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

fn unpack_zip(package: &Path, target: &Path) -> AppResult<()> {
    let mut archive = zip::ZipArchive::new(File::open(package)?).map_err(broken)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(broken)?;
        let Some(inside) = entry.enclosed_name().and_then(|path| wanted(&path)).filter(|_| !entry.is_dir()) else { continue };
        write_entry(&mut entry, &target.join(inside))?;
    }
    Ok(())
}

/// Baixa e extrai uma única vez. A pasta final só aparece com tudo no lugar.
fn ensure_component(core: &Core) -> AppResult<()> {
    let _only_one = core.suwayomi.installing.lock().unwrap_or_else(|e| e.into_inner());
    let dir = root(core).join(VERSION);
    if is_complete(&dir) {
        return Ok(());
    }
    std::fs::create_dir_all(root(core))?;
    let package = root(core).join("pacote.part");
    let staging = root(core).join(format!("{VERSION}.part"));
    let _ = std::fs::remove_dir_all(&staging);
    let emit = core.emit.clone();
    let last = Mutex::new(u64::MAX);
    let progress = move |done: u64| {
        let percent = done * 100 / package::BYTES;
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        if *last != percent {
            *last = percent;
            emit(EVENT_PROGRESS, json!({ "stage": "download", "percent": percent }));
        }
    };
    let outcome = fetch_package(package::URL, &package, package::SHA256, package::BYTES, progress)
        .and_then(|()| {
            report(core, "unpack", 0);
            unpack(&package, &staging)
        })
        .and_then(|()| Ok(std::fs::rename(&staging, &dir)?));
    let _ = std::fs::remove_file(&package);
    let _ = std::fs::remove_dir_all(&staging);
    outcome
}

// ---------------------------------------------------------------------------
// Processo
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn kill_with_app(child: &Child) -> Option<OwnedHandle> {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    // SAFETY: os ponteiros valem durante as chamadas, e o identificador do job passa a ser só do `OwnedHandle`.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let job = OwnedHandle::from_raw_handle(job);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of_val(&limits) as u32;
        let set = SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size);
        (set != 0 && AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0).then_some(job)
    }
}

/// Abre o processo de um jeito que ele termine junto com o Prancha, mesmo em uma falha. O Linux só avisa o filho quando a
/// thread que o abriu termina: por isso ela é própria, e fica parada até o `Sender` devolvido sumir.
#[cfg(target_os = "linux")]
fn spawn_with_app(mut command: Command) -> std::io::Result<(Child, std::sync::mpsc::Sender<()>)> {
    use std::os::unix::process::CommandExt;
    let app = std::process::id();
    // SAFETY: entre o fork e o exec, só chamadas ao sistema, sem alocar nem travar nada.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // O Prancha terminou antes de o aviso valer.
            if libc::getppid() as u32 != app {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let (spawned, child) = std::sync::mpsc::channel();
    let (parent, parked) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new().name("suwayomi".into()).spawn(move || {
        let _ = spawned.send(command.spawn());
        let _ = parked.recv();
    })?;
    let child = child.recv().map_err(std::io::Error::other)??;
    Ok((child, parent))
}

fn start(core: &Core, dir: &Path) -> AppResult<Server> {
    report(core, "start", 0);
    let data = root(core).join("dados");
    // O servidor guarda ali cada página e capa que passa por ele, e nunca apaga. O capítulo baixado fica na biblioteca do Prancha.
    let temporary = data.join("tmp");
    let _ = std::fs::remove_dir_all(&temporary);
    std::fs::create_dir_all(&temporary)?;

    let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| failed("component_start", e.to_string()))?;
    let password = sha256_hex(&secret);

    place_compat(dir)?;
    let class_path = class_path()?;
    let main_class = main_class(&dir.join(JAR))?;

    let setting = |name: &str, value: &str| format!("-Dsuwayomi.tachidesk.config.server.{name}={value}");
    let mut command = Command::new(dir.join(JAVA));
    command
        .current_dir(dir)
        // O coletor e o compilador simples: o servidor abre mais rápido e fica com cerca de um quarto a menos de memória.
        .args(["-Xmx512m", "-XX:+UseSerialGC", "-XX:TieredStopAtLevel=1", "-Djava.awt.headless=true", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED"])
        .arg(format!("-Djava.io.tmpdir={}", temporary.display()))
        .arg(setting("rootDir", &data.display().to_string()))
        .arg(setting("ip", "127.0.0.1"))
        .arg(setting("port", &port.to_string()))
        .arg(setting("authMode", "BASIC_AUTH"))
        .arg(setting("authUsername", USER))
        .arg(setting("authPassword", &password))
        .arg(setting("webUIEnabled", "false"))
        .arg(setting("initialOpenInBrowserEnabled", "false"))
        .arg(setting("systemTrayEnabled", "false"))
        // Sem o navegador embutido do servidor. A verificação anti-robô passa pelo Prancha, que atende no protocolo do
        // FlareSolverr e abre o site no navegador do sistema (solver.rs). Sem esse endereço, as fontes que dependem disso falham com um erro.
        .arg(setting("kcefEnabled", "false"))
        .args(solver_settings(core.suwayomi.solver_url.get().map(String::as_str)).iter().map(|(name, value)| setting(name, value)))
        // Com o DNS sobre HTTPS ligado, as conexões HTTPS do servidor passam pelo túnel local, que resolve os nomes (dns_proxy.rs).
        .args(proxy_settings(dns_tunnel_port(core)))
        // Em vez de `-jar`, que ignoraria o classpath: o mesmo ponto de entrada que o manifesto do jar declara.
        .arg("-cp")
        .arg(&class_path)
        .arg(&main_class)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    // Antes do processo: um processo solto não seria encerrado com o Prancha.
    let http = http().redirect(reqwest::redirect::Policy::none()).build().map_err(|e| failed("component_start", e.to_string()))?;
    #[cfg(target_os = "linux")]
    let (child, parent) = spawn_with_app(command)?;
    #[cfg(not(target_os = "linux"))]
    let child = command.spawn()?;
    let mut server = Server {
        #[cfg(windows)]
        _job: kill_with_app(&child),
        #[cfg(target_os = "linux")]
        _parent: Some(parent),
        child: Some(child),
        client: Client { http, base: format!("http://127.0.0.1:{port}"), password },
    };
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if server.client.graphql::<Value>("aboutServer", "{ aboutServer { version } }", json!({}), None).is_ok() {
            return Ok(server);
        }
        if !server.is_running() || Instant::now() >= deadline {
            return Err(failed("component_start", "O componente destas extensões não iniciou. Tente de novo."));
        }
        std::thread::sleep(START_STEP);
    }
}

/// Configurações do servidor para pedir a passagem da verificação ao Prancha.
fn solver_settings(url: Option<&str>) -> Vec<(&'static str, String)> {
    match url {
        Some(url) => vec![
            ("flareSolverrEnabled", "true".into()),
            ("flareSolverrUrl", url.to_string()),
            ("flareSolverrTimeout", super::solver::SERVER_TIMEOUT_SECS.to_string()),
            ("flareSolverrSessionName", "prancha".into()),
            ("flareSolverrAsResponseFallback", "false".into()),
        ],
        None => vec![("flareSolverrEnabled", "false".into())],
    }
}

/// A porta do túnel, se o DNS sobre HTTPS estiver ligado. Se o túnel não abrir, segue o DNS do sistema.
/// Serve ao servidor das fontes e às janelas de verificação do site.
pub fn dns_tunnel_port(core: &Core) -> Option<u16> {
    if core.net.doh().provider() == Provider::System {
        return None;
    }
    *core.suwayomi.dns_proxy.get_or_init(|| match super::dns_proxy::serve(core.net.doh().clone()) {
        Ok(port) => Some(port),
        Err(e) => {
            log::warn!("túnel do DNS sobre HTTPS não abriu: {e}");
            None
        }
    })
}

/// Propriedades do Java que mandam as conexões HTTPS ao túnel. As locais (o próprio Prancha) ficam fora por padrão.
fn proxy_settings(port: Option<u16>) -> Vec<String> {
    match port {
        Some(port) => vec!["-Dhttps.proxyHost=127.0.0.1".into(), format!("-Dhttps.proxyPort={port}")],
        None => Vec::new(),
    }
}

/// O servidor em execução, iniciado na primeira chamada. Só a instalação baixa o componente.
fn client(core: &Core) -> AppResult<Client> {
    let mut server = core.suwayomi.server.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(running) = server.as_mut() {
        if running.is_running() {
            return Ok(running.client.clone());
        }
    }
    *server = None;
    let dir = root(core).join(VERSION);
    if !is_complete(&dir) {
        return Err(failed("component_missing", "O componente destas extensões não está instalado. Remova a extensão e instale de novo."));
    }
    let started = start(core, &dir)?;
    let client = started.client.clone();
    *server = Some(started);
    Ok(client)
}

/// Para os testes: usa um servidor já no ar, sem iniciar o Java.
pub fn attach(core: &Core, base: &str) -> AppResult<()> {
    let http = http().redirect(reqwest::redirect::Policy::none()).build().map_err(|e| failed("component_start", e.to_string()))?;
    let client = Client { http, base: base.to_string(), password: String::new() };
    *core.suwayomi.server.lock().unwrap_or_else(|e| e.into_inner()) = Some(Server {
        child: None,
        #[cfg(windows)]
        _job: None,
        #[cfg(target_os = "linux")]
        _parent: None,
        client,
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Chamadas
// ---------------------------------------------------------------------------

fn call_error(error: NetError) -> AppError {
    match error {
        NetError::Cancelled => failed("extension_cancelled", "Operação cancelada."),
        NetError::Timeout => failed("source_network", "A fonte demorou demais para responder."),
        other => {
            log::warn!("suwayomi: {other}");
            failed("source_network", "Não foi possível falar com o componente destas extensões.")
        }
    }
}

impl Client {
    fn graphql<T: DeserializeOwned>(&self, field: &str, query: &str, variables: Value, cancel: Option<&Cancel>) -> AppResult<T> {
        self.graphql_with(field, query, variables, cancel, source_error)
    }

    /// Como `graphql`, com o erro devolvido pelo servidor descrito por quem chama.
    fn graphql_with<T: DeserializeOwned>(&self, field: &str, query: &str, variables: Value, cancel: Option<&Cancel>, on_error: impl FnOnce(&str) -> AppError) -> AppResult<T> {
        let body = serde_json::to_vec(&json!({ "query": query, "variables": variables })).map_err(|e| failed("source_data", e.to_string()))?;
        let request = self.http.post(format!("{}/api/graphql", self.base)).basic_auth(USER, Some(&self.password)).header(CONTENT_TYPE, "application/json").body(body);
        let response = net::send_local(request, Limits { max_bytes: MAX_REPLY_BYTES, timeout: CALL_TIMEOUT }, cancel).map_err(call_error)?;
        read_reply_with(&response.body, field, on_error)
    }

    /// Entrega um backup ao servidor, só com as obras: nada de categorias, configurações ou histórico.
    fn register(&self, backup: &[u8]) -> AppResult<()> {
        const QUERY: &str = "mutation($b:Upload!){restoreBackup(input:{backup:$b,flags:{includeManga:true,includeChapters:false,includeCategories:false,includeTracking:false,includeHistory:false,includeClientData:false,includeServerSettings:false}}){id}}";
        // O envio de arquivo do GraphQL: a operação, o lugar do arquivo nela e o arquivo.
        let boundary = "prancha-registro";
        let mut body = Vec::new();
        for (name, value) in [("operations", json!({ "query": QUERY, "variables": { "b": null } }).to_string()), ("map", json!({ "0": ["variables.b"] }).to_string())] {
            body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
        }
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"0\"; filename=\"obra.tachibk\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
        body.extend_from_slice(backup);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let request = self.http.post(format!("{}/api/graphql", self.base)).basic_auth(USER, Some(&self.password)).header(CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}")).body(body);
        let response = net::send_local(request, Limits { max_bytes: MAX_REPLY_BYTES, timeout: CALL_TIMEOUT }, None).map_err(call_error)?;
        // O servidor responde antes de terminar, e às vezes com um erro só do aviso de andamento: quem confere é a consulta.
        if let Err(error) = read_reply_with::<Value>(&response.body, "restoreBackup", source_error) {
            log::warn!("suwayomi: registro de obra: {error}");
        }
        Ok(())
    }

    fn image(&self, path: &str, limits: Limits, cancel: Option<&Cancel>) -> Result<Response, NetError> {
        if !path.starts_with("/api/v1/") {
            return Err(NetError::Blocked("caminho inesperado".into()));
        }
        net::send_local(self.http.get(format!("{}{path}", self.base)).basic_auth(USER, Some(&self.password)), limits, cancel)
    }
}

#[cfg(test)]
fn read_reply<T: DeserializeOwned>(body: &[u8], field: &str) -> AppResult<T> {
    read_reply_with(body, field, source_error)
}

fn read_reply_with<T: DeserializeOwned>(body: &[u8], field: &str, on_error: impl FnOnce(&str) -> AppError) -> AppResult<T> {
    let mut reply: Value = serde_json::from_slice(body).map_err(|e| failed("source_data", format!("Resposta inválida do componente: {e}.")))?;
    if let Some(message) = reply["errors"][0]["message"].as_str() {
        log::warn!("suwayomi: {field}: {}", message.lines().next().unwrap_or(message));
        return Err(on_error(message));
    }
    serde_json::from_value(reply["data"][field].take()).map_err(|e| failed("source_data", format!("Resposta inesperada do componente: {e}.")))
}

/// O erro vem do site da fonte, passando pelo servidor, com a pilha do Java junto. Para a pessoa, só a frase interessa.
fn source_error(message: &str) -> AppError {
    if is_anti_robot_check(message) {
        return failed("source_protected", "Este site pede uma verificação anti-robô que não passou sozinha. Faça a verificação no site.".to_string());
    }
    let sentence = error_sentence(message);
    // A casca do android.jar: a extensão chamou uma função do Android que o Suwayomi não tem no computador.
    if sentence == "Stub!" {
        let function = message
            .lines()
            .map(str::trim)
            .find_map(|line| line.strip_prefix("at android.").and_then(|rest| rest.split_once('(')).map(|(name, _)| format!(" (android.{name})")))
            .unwrap_or_default();
        return failed(
            "source_unsupported",
            format!("Esta extensão usa uma função do Android que o componente das extensões não tem no computador{function}. O erro do componente foi: Stub!"),
        );
    }
    failure::describe(&sentence, &exception_lines(message))
}

/// As linhas da pilha que dizem as exceções (a primeira e as que a causaram), sem os lugares do código.
fn exception_lines(message: &str) -> String {
    message.lines().map(str::trim).filter(|line| !line.starts_with("at ")).collect::<Vec<_>>().join("\n")
}

/// O site pediu a verificação e ela não passou sozinha (solver.rs). Todo pedido passa pelo CloudflareInterceptor, então
/// a pilha sempre o cita: valem a frase do erro ou o caminho que só a verificação percorre.
fn is_anti_robot_check(message: &str) -> bool {
    message.lines().next().unwrap_or(message).to_lowercase().contains("cloudflare")
        || message.lines().map(str::trim).any(|line| line.starts_with("at ") && (line.contains("CloudflareInterceptor.resolveCloudflare") || line.contains("CFClearance")))
}

/// Só a frase do erro, sem a pilha do Java nem o prefixo do GraphQL.
fn error_sentence(message: &str) -> String {
    let line = message.lines().next().unwrap_or(message);
    let line = line.split_once(" java.").map_or(line, |(sentence, _)| sentence);
    let sentence = line.strip_prefix("Exception while fetching data").and_then(|rest| rest.split_once(") : ")).map_or(line, |(_, sentence)| sentence);
    sentence.trim().chars().take(MAX_MESSAGE_CHARS).collect()
}

// ---------------------------------------------------------------------------
// Extensões
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoreReply {
    extension_store: StoreRow,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoreRow {
    signing_key: Option<String>,
}

#[derive(Deserialize)]
struct ExtensionReply {
    extension: Option<ExtensionRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtensionRow {
    is_installed: bool,
    #[serde(default)]
    version_name: Option<String>,
    source: SourceNodes,
}

/// O que o componente instalou de fato.
pub struct BridgeInstall {
    pub sources: Vec<SourceInfo>,
    /// A versão que o Suwayomi baixou da loja dele, que pode ser mais nova que a do catálogo do Prancha.
    pub version: Option<String>,
}

#[derive(Deserialize)]
struct SourceNodes {
    nodes: Vec<SourceRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceRow {
    id: String,
    name: String,
    lang: String,
    content_warning: String,
    supports_latest: bool,
}

/// O que não vier marcado como seguro conta como adulto: só aparece com o filtro +18 desligado.
fn to_source(row: SourceRow) -> SourceInfo {
    SourceInfo {
        id: row.id,
        name: row.name,
        language: row.lang,
        description: None,
        kinds: Vec::new(),
        rating: if row.content_warning == "SAFE" { ContentRating::General } else { ContentRating::Adult },
        direction: ReadingDirection::LeftToRight,
        supports_latest: row.supports_latest,
        supports_search: true,
        min_interval_ms: 0,
    }
}

/// O componente não conseguiu ler o repositório. A requisição é dele, e não da fonte.
fn repository_error(repository_url: &str) -> impl FnOnce(&str) -> AppError + '_ {
    move |message| failed("extension_repository", format!("O componente das extensões não conseguiu ler o repositório em {repository_url}: {}.", error_sentence(message)))
}

/// A loja foi lida, mas o pacote não veio ou não pôde ser carregado.
fn package_error(message: &str) -> AppError {
    let sentence = error_sentence(message);
    if sentence.contains("HTTP error") {
        failed("extension_download", format!("O pacote da extensão não pôde ser baixado do repositório ({sentence}). Atualize o repositório e tente de novo."))
    } else {
        failed("extension_install", format!("O componente não conseguiu instalar esta extensão: {sentence}."))
    }
}

/// Instala ou atualiza, confere se o repositório lido pelo servidor é o que a pessoa aprovou e devolve as fontes.
/// O endereço do pacote fica para o Android (`mihon.rs`): aqui quem baixa é o servidor.
pub fn install_extension(core: &Core, repository_url: &str, fingerprint: &str, extension_id: &str, _package_url: &str, updating: bool) -> AppResult<BridgeInstall> {
    ensure_component(core)?;
    let client = client(core)?;
    log::info!("suwayomi: instalando {extension_id} pela loja {repository_url}");
    let store: StoreReply = client.graphql_with(
        "addExtensionStore",
        "mutation($u:String!){addExtensionStore(input:{indexUrl:$u}){extensionStore{signingKey}}}",
        json!({ "u": repository_url }),
        None,
        repository_error(repository_url),
    )?;
    if store.extension_store.signing_key.as_deref() != Some(fingerprint) {
        return Err(failed("extension_provenance", "A chave deste repositório mudou. Atualize o repositório e revise a chave nova antes de instalar."));
    }
    client.graphql_with::<Value>("fetchExtensions", "mutation{fetchExtensions(input:{}){extensions{pkgName}}}", json!({}), None, repository_error(repository_url))?;
    let reply: ExtensionReply = client.graphql_with(
        "updateExtension",
        "mutation($p:String!,$i:Boolean,$u:Boolean){updateExtension(input:{id:$p,patch:{install:$i,update:$u}}){extension{isInstalled versionName source{nodes{id name lang contentWarning supportsLatest}}}}}",
        json!({ "p": extension_id, "i": !updating, "u": updating }),
        None,
        package_error,
    )?;
    let extension = reply.extension.filter(|e| e.is_installed).ok_or_else(|| failed("extension_install", "O componente não conseguiu instalar esta extensão."))?;
    log::info!("suwayomi: {extension_id} instalada, versão {}", extension.version_name.as_deref().unwrap_or("?"));
    Ok(BridgeInstall { sources: extension.source.nodes.into_iter().map(to_source).collect(), version: extension.version_name })
}

/// O componente está baixado (ou já no ar), então dá para falar com ele sem baixar nada.
pub fn available(core: &Core) -> bool {
    is_complete(&root(core).join(VERSION)) || core.suwayomi.server.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Dá para instalar uma extensão agora. O componente é baixado na primeira, se ainda não estiver aqui.
pub fn can_install(_core: &Core) -> bool {
    true
}

/// Deixa o servidor no ar antes de alguém precisar dele: abrir o Java é boa parte da primeira espera no Explorar.
pub fn warm(core: &Core) -> AppResult<()> {
    if is_complete(&root(core).join(VERSION)) { client(core).map(|_| ()) } else { Ok(()) }
}

/// Tira o Java da memória. Os arquivos ficam, e o próximo uso inicia de novo.
pub fn stop(core: &Core) {
    *core.suwayomi.server.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// O navegador que o servidor diz ser ao falar com os sites (`NetworkHelper.kt` da v2.4.2366), e muda junto com `VERSION`.
/// A janela de verificação precisa dizer o mesmo: a liberação de um site vale só para o navegador que passou por ela.
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

pub struct SiteCookie {
    pub domain: String,
    /// No formato de `Set-Cookie`, que é como o servidor guarda.
    pub text: String,
}

/// Entrega ao servidor o que um site deu à janela de verificação. Ele só lê esse arquivo ao iniciar,
/// então fica parado enquanto o arquivo muda, e o próximo uso o inicia de novo.
pub fn hand_over_cookies(core: &Core, cookies: &[SiteCookie]) -> AppResult<()> {
    let mut server = core.suwayomi.server.lock().unwrap_or_else(|e| e.into_inner());
    *server = None;
    let folder = root(core).join("dados").join("settings");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join("cookie_store.xml");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let fresh = folder.join("cookie_store.novo");
    std::fs::write(&fresh, with_cookies(&existing, cookies))?;
    std::fs::rename(&fresh, &path)?;
    Ok(())
}

fn xml_escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// O arquivo tem uma entrada por linha, com `<domínio>.size` e `<domínio>.<n>`.
/// O que chegou entra no lugar do que o domínio tinha, e os outros domínios ficam como estão.
fn with_cookies(existing: &str, cookies: &[SiteCookie]) -> String {
    let replaced = |line: &str| {
        let key = line.strip_prefix("<entry key=\"").and_then(|rest| rest.split_once('"')).map(|(key, _)| key);
        key.and_then(|key| key.rsplit_once('.')).is_some_and(|(domain, _)| cookies.iter().any(|cookie| xml_escaped(&cookie.domain) == domain))
    };
    let mut file = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE properties SYSTEM \"http://java.sun.com/dtd/properties.dtd\">\n<properties>\n");
    for line in existing.lines().map(str::trim).filter(|line| line.starts_with("<entry ") && !replaced(line)) {
        file.push_str(line);
        file.push('\n');
    }
    let mut domains: Vec<&str> = cookies.iter().map(|cookie| cookie.domain.as_str()).collect();
    domains.sort_unstable();
    domains.dedup();
    for domain in domains {
        let texts: Vec<&str> = cookies.iter().filter(|cookie| cookie.domain == domain).map(|cookie| cookie.text.as_str()).collect();
        let key = xml_escaped(domain);
        file.push_str(&format!("<entry key=\"{key}.size\">{}</entry>\n", texts.len()));
        for (index, text) in texts.iter().enumerate() {
            file.push_str(&format!("<entry key=\"{key}.{index}\">{}</entry>\n", xml_escaped(text)));
        }
    }
    file.push_str("</properties>\n");
    file
}

/// Se não der para falar com o servidor, a extensão sai do Prancha mesmo assim: nenhuma fonte dela continua disponível.
pub fn uninstall_extension(core: &Core, extension_id: &str) {
    let outcome = client(core).and_then(|client| client.graphql::<Value>("updateExtension", "mutation($p:String!){updateExtension(input:{id:$p,patch:{uninstall:true}}){extension{pkgName}}}", json!({ "p": extension_id }), None));
    if let Err(error) = outcome {
        log::warn!("suwayomi: a extensão {extension_id} ficou no componente: {error}");
    }
}

// ---------------------------------------------------------------------------
// Fontes
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MangaPage {
    mangas: Vec<MangaRow>,
    has_next_page: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MangaRow {
    /// O endereço da obra na fonte. O número dela no banco do componente nunca sai deste módulo.
    url: String,
    title: String,
    /// Só diz se a obra tem capa: o caminho leva o número dela.
    thumbnail_url: Option<String>,
    #[serde(default)]
    genre: Vec<String>,
}

#[derive(Deserialize)]
struct MangaReply {
    manga: MangaDetails,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MangaDetails {
    title: String,
    author: Option<String>,
    artist: Option<String>,
    description: Option<String>,
    status: Option<String>,
    #[serde(default)]
    genre: Vec<String>,
    thumbnail_url: Option<String>,
}

/// Os detalhes e a lista de capítulos, do mesmo pedido.
#[derive(Deserialize)]
struct SeriesReply {
    manga: MangaDetails,
    chapters: Vec<ChapterRow>,
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
struct Numbered {
    id: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredManga {
    id: i64,
    url: String,
    title: String,
    source_id: String,
}

#[derive(Deserialize)]
struct ChaptersReply {
    chapters: Vec<ChapterRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChapterRow {
    id: i64,
    url: String,
    name: String,
    chapter_number: f64,
    source_order: i64,
    upload_date: String,
    #[serde(default)]
    scanlator: Option<String>,
}

#[derive(Deserialize)]
struct PagesReply {
    pages: Vec<String>,
}

/// A capa de uma obra: o componente busca a imagem na fonte, pelo endereço da obra.
const COVER: &str = "obra ";

/// A capa que o PC guarda para a obra. O componente não informa o endereço da imagem no site.
pub fn cover_of(remote_id: &str) -> Option<String> {
    decode(remote_id).ok().map(|(source_id, url)| encode(source_id, &format!("{COVER}{url}")))
}

/// O Mihon não classifica obra por obra, e uma fonte marcada como segura ainda traz obras adultas.
/// A ponte não inventa uma classificação para a obra: quem lê os gêneros, a descrição e o título é `rating`.
fn to_search_page(source_id: &str, page: MangaPage) -> SearchPage {
    let result = |m: MangaRow| {
        let id = encode(source_id, &m.url);
        SearchResult { rating: None, cover_url: m.thumbnail_url.and_then(|_| cover_of(&id)), id, title: m.title, summary: None, author: None, status: None }
    };
    SearchPage { results: page.mangas.into_iter().map(result).collect(), has_more: page.has_next_page }
}

fn to_details(remote_id: &str, manga: MangaDetails) -> ComicDetails {
    let status = match manga.status.as_deref() {
        Some("ONGOING") => Some(PublicationStatus::Ongoing),
        Some("COMPLETED" | "PUBLISHING_FINISHED") => Some(PublicationStatus::Completed),
        Some("ON_HIATUS") => Some(PublicationStatus::Hiatus),
        Some("CANCELLED") => Some(PublicationStatus::Cancelled),
        _ => None,
    };
    let mut authors: Vec<String> = manga.author.into_iter().chain(manga.artist).collect();
    authors.dedup();
    ComicDetails { rating: None, id: remote_id.to_string(), title: manga.title, synopsis: manga.description, cover_url: manga.thumbnail_url.and_then(|_| cover_of(remote_id)), authors, genres: manga.genre, status, language: None }
}

fn to_chapter(source_id: &str, chapter: ChapterRow) -> SourceChapter {
    let group = chapter.scanlator.filter(|name| !name.trim().is_empty());
    let chapter = Chapter {
        id: encode(source_id, &chapter.url),
        title: chapter.name,
        // O servidor usa -1 quando a fonte não numera, e 0 quando não informa a data.
        number: (chapter.chapter_number >= 0.0).then(|| chapter.chapter_number.to_string()),
        published_at: chapter.upload_date.parse::<i64>().ok().filter(|date| *date > 0),
        order: chapter.source_order.max(0) as u32,
    };
    SourceChapter { chapter, group }
}

fn to_pages(paths: Vec<String>) -> Vec<Page> {
    paths.into_iter().enumerate().map(|(index, url)| Page { index: index as u32, url, headers: Vec::new() }).collect()
}

// O componente só atende pelos números do banco dele, que mudam de um PC para outro. Aqui, cada endereço vira o número
// da vez na hora de chamar.

const STORED_MANGA: &str = "id url title sourceId";
/// O registro de uma obra no componente é só uma gravação local.
const REGISTER_WAIT: Duration = Duration::from_secs(10);
const REGISTER_STEP: Duration = Duration::from_millis(50);

fn stored_manga(client: &Client, source_id: &str, url: &str, cancel: Option<&Cancel>) -> AppResult<Option<i64>> {
    let found: Nodes<Numbered> = client.graphql(
        "mangas",
        "query($s:LongString!,$u:String!){mangas(condition:{sourceId:$s,url:$u}){nodes{id}}}",
        json!({ "s": source_id, "u": url }),
        cancel,
    )?;
    Ok(found.nodes.first().map(|manga| manga.id))
}

/// O número da obra no componente. A que ele ainda não conhece (veio da sincronização, de um backup, ou o componente foi
/// baixado de novo) é registrada pelo endereço, sem consultar a fonte.
fn manga_number(core: &Core, client: &Client, remote_id: &str, cancel: Option<&Cancel>) -> AppResult<i64> {
    let (source_id, url) = decode(remote_id)?;
    if let Some(id) = stored_manga(client, source_id, url, cancel)? {
        return Ok(id);
    }
    // Algumas extensões usam o título para montar o pedido.
    let known: Option<(String, Option<String>)> = {
        use rusqlite::OptionalExtension;
        core.db().query_row("SELECT title, cover_url FROM online_series WHERE source_id = ?1 AND remote_id = ?2", [source_id, remote_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
    };
    let (title, cover) = known.unwrap_or_else(|| (url.to_string(), None));
    client.register(&registration(source_id, url, &title, cover.as_deref().and_then(address::cover_address))?)?;
    let deadline = Instant::now() + REGISTER_WAIT;
    loop {
        if let Some(id) = stored_manga(client, source_id, url, cancel)? {
            return Ok(id);
        }
        if Instant::now() >= deadline {
            return Err(failed("source_data", "O componente destas extensões não registrou esta obra. Tente de novo."));
        }
        std::thread::sleep(REGISTER_STEP);
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value > 0x7f {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn bytes_field(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// Um backup do Mihon com uma obra só: é o jeito que o componente tem de receber uma obra pelo endereço.
/// Campos de `BackupManga.kt` da v2.4.2366: fonte 1, endereço 2, título 3, capa 9 e `favorite` 100. Fora da biblioteca
/// dele, o componente não a consulta sozinho.
fn registration(source_id: &str, url: &str, title: &str, cover: Option<&str>) -> AppResult<Vec<u8>> {
    // O número da fonte é um inteiro de 64 bits com sinal, escrito sem sinal no protobuf.
    let source = source_id.parse::<i64>().map_err(|_| failed("source_data", "Esta fonte não é do Mihon."))? as u64;
    let mut manga = Vec::new();
    varint(&mut manga, 1 << 3);
    varint(&mut manga, source);
    bytes_field(&mut manga, 2, url.as_bytes());
    bytes_field(&mut manga, 3, title.as_bytes());
    if let Some(cover) = cover {
        bytes_field(&mut manga, 9, cover.as_bytes());
    }
    varint(&mut manga, 100 << 3);
    varint(&mut manga, 0);
    let mut backup = Vec::new();
    bytes_field(&mut backup, 1, &manga);
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(&backup)?;
    Ok(gzip.finish()?)
}

fn chapter_number(core: &Core, client: &Client, series_id: &str, chapter_id: &str, cancel: Option<&Cancel>) -> AppResult<i64> {
    let gone = || failed("chapter_gone", "Este capítulo não está mais na lista da fonte.");
    let manga = manga_number(core, client, series_id, cancel)?;
    let (_, url) = decode(chapter_id).map_err(|_| gone())?;
    let stored: Nodes<Numbered> = client.graphql(
        "chapters",
        "query($m:Int!,$u:String!){chapters(condition:{mangaId:$m,url:$u}){nodes{id}}}",
        json!({ "m": manga, "u": url }),
        cancel,
    )?;
    if let Some(chapter) = stored.nodes.first() {
        return Ok(chapter.id);
    }
    // O componente ainda não tem a lista desta obra: busca na fonte.
    fetch_chapters(client, manga, cancel)?.into_iter().find(|chapter| chapter.url == url).map(|chapter| chapter.id).ok_or_else(gone)
}

fn fetch_chapters(client: &Client, manga: i64, cancel: Option<&Cancel>) -> AppResult<Vec<ChapterRow>> {
    let reply: ChaptersReply = client.graphql(
        "fetchChapters",
        "mutation($i:Int!){fetchChapters(input:{mangaId:$i}){chapters{id url name chapterNumber sourceOrder uploadDate scanlator}}}",
        json!({ "i": manga }),
        cancel,
    )?;
    Ok(reply.chapters)
}

/// As obras que o componente deste PC guarda com estes números, para converter o que o Prancha registrou até a 0.15
/// (ver `identity.rs`). `None`: não há componente aqui.
pub fn works_by_number(core: &Core, numbers: &[i64]) -> AppResult<Option<Vec<NumberedWork>>> {
    if !available(core) {
        return Ok(None);
    }
    let found: Nodes<StoredManga> = client(core)?.graphql(
        "mangas",
        &format!("query($n:[Int!]){{mangas(filter:{{id:{{in:$n}}}}){{nodes{{{STORED_MANGA}}}}}}}"),
        json!({ "n": numbers }),
        None,
    )?;
    Ok(Some(found.nodes.into_iter().map(|m| NumberedWork { number: m.id, remote_id: encode(&m.source_id, &m.url), source_id: m.source_id, title: m.title }).collect()))
}

/// Os capítulos que o componente guarda para uma obra, com os números, sem consultar a fonte.
pub fn chapters_by_number(core: &Core, work: &NumberedWork) -> AppResult<Vec<(i64, SourceChapter)>> {
    let found: Nodes<ChapterRow> = client(core)?.graphql(
        "chapters",
        "query($m:Int!){chapters(condition:{mangaId:$m}){nodes{id url name chapterNumber sourceOrder uploadDate scanlator}}}",
        json!({ "m": work.number }),
        None,
    )?;
    Ok(found.nodes.into_iter().map(|chapter| (chapter.id, to_chapter(&work.source_id, chapter))).collect())
}

pub enum Browse<'a> {
    Popular,
    Latest,
    Search(&'a str),
}

/// A página e os gêneros que a lista trouxe, por obra. `SearchResult` vem do contrato das extensões e não tem esse campo.
pub fn browse(core: &Core, source_id: &str, kind: Browse, page: u32, cancel: Option<&Cancel>) -> AppResult<(SearchPage, HashMap<String, Vec<String>>)> {
    let (kind, query) = match kind {
        Browse::Popular => ("POPULAR", None),
        Browse::Latest => ("LATEST", None),
        Browse::Search(text) => ("SEARCH", Some(text)),
    };
    let found: MangaPage = client(core)?.graphql(
        "fetchSourceManga",
        "mutation($s:LongString!,$t:FetchSourceMangaType!,$p:Int!,$q:String){fetchSourceManga(input:{source:$s,type:$t,page:$p,query:$q}){hasNextPage mangas{url title thumbnailUrl genre}}}",
        json!({ "s": source_id, "t": kind, "p": page.max(1), "q": query }),
        cancel,
    )?;
    let genres = found.mangas.iter().map(|manga| (encode(source_id, &manga.url), manga.genre.clone())).collect();
    Ok((to_search_page(source_id, found), genres))
}

pub fn details(core: &Core, remote_id: &str, cancel: Option<&Cancel>) -> AppResult<ComicDetails> {
    let client = client(core)?;
    let id = manga_number(core, &client, remote_id, cancel)?;
    let reply: MangaReply = client.graphql("fetchManga", "mutation($i:Int!){fetchManga(input:{id:$i}){manga{title author artist description status genre thumbnailUrl}}}", json!({ "i": id }), cancel)?;
    Ok(to_details(remote_id, reply.manga))
}

pub fn chapters(core: &Core, remote_id: &str, cancel: Option<&Cancel>) -> AppResult<Vec<SourceChapter>> {
    let client = client(core)?;
    let (source_id, _) = decode(remote_id)?;
    let id = manga_number(core, &client, remote_id, cancel)?;
    Ok(fetch_chapters(&client, id, cancel)?.into_iter().map(|chapter| to_chapter(source_id, chapter)).collect())
}

/// Detalhes e capítulos num pedido só, como o Mihon ao abrir uma obra: na maioria das fontes os dois vêm da mesma página
/// do site, que assim é consultada uma vez em vez de duas.
pub fn series(core: &Core, remote_id: &str, cancel: Option<&Cancel>) -> AppResult<(ComicDetails, Vec<SourceChapter>)> {
    let client = client(core)?;
    let (source_id, _) = decode(remote_id)?;
    let id = manga_number(core, &client, remote_id, cancel)?;
    let reply: SeriesReply = client.graphql(
        "fetchMangaAndChapters",
        "mutation($i:Int!){fetchMangaAndChapters(input:{id:$i,fetchManga:true,fetchChapters:true}){manga{title author artist description status genre thumbnailUrl} chapters{id url name chapterNumber sourceOrder uploadDate scanlator}}}",
        json!({ "i": id }),
        cancel,
    )?;
    Ok((to_details(remote_id, reply.manga), reply.chapters.into_iter().map(|chapter| to_chapter(source_id, chapter)).collect()))
}

pub fn pages(core: &Core, series_id: &str, chapter_id: &str, cancel: Option<&Cancel>) -> AppResult<Vec<Page>> {
    let client = client(core)?;
    let id = chapter_number(core, &client, series_id, chapter_id, cancel)?;
    let reply: PagesReply = client.graphql("fetchChapterPages", "mutation($i:Int!){fetchChapterPages(input:{chapterId:$i}){pages}}", json!({ "i": id }), cancel)?;
    Ok(to_pages(reply.pages))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageAddress {
    real_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceAddress {
    home_url: Option<String>,
    base_url: Option<String>,
}

/// O endereço no site da fonte: do capítulo, da obra ou, sem eles, o da própria fonte.
pub fn site_address(core: &Core, source_id: &str, series: Option<&str>, chapter: Option<&str>) -> AppResult<String> {
    let client = client(core)?;
    let page = |name: &str, query: &str, id: Option<i64>| -> AppResult<Option<String>> {
        let Some(id) = id else { return Ok(None) };
        Ok(client.graphql::<PageAddress>(name, query, json!({ "i": id }), None)?.real_url)
    };
    // Isto serve para a pessoa passar pela verificação do site: se a própria consulta esbarrar nela, vale a página da obra.
    let chapter = series.zip(chapter).and_then(|(series, chapter)| chapter_number(core, &client, series, chapter, None).ok());
    let series = series.and_then(|series| manga_number(core, &client, series, None).ok());
    if let Some(address) = page("chapter", "query($i:Int!){chapter(id:$i){realUrl}}", chapter)?.filter(|address| !address.is_empty()) {
        return Ok(address);
    }
    if let Some(address) = page("manga", "query($i:Int!){manga(id:$i){realUrl}}", series)?.filter(|address| !address.is_empty()) {
        return Ok(address);
    }
    let source: SourceAddress = client.graphql("source", "query($s:LongString!){source(id:$s){homeUrl baseUrl}}", json!({ "s": source_id }), None)?;
    source.home_url.or(source.base_url).filter(|address| !address.is_empty()).ok_or_else(|| failed("source_data", "Esta fonte não informa o endereço do site."))
}

/// Uma capa que este módulo sabe buscar: a do PC ([`cover_of`]) ou a que veio do Android, com o endereço da imagem.
pub fn is_cover_path(path: &str) -> bool {
    address::cover_address(path).is_some() || decode(path).is_ok_and(|(_, payload)| payload.starts_with(COVER))
}

/// Páginas chegam pelo servidor local, com um caminho no lugar do endereço. Capas saem da obra, que o servidor conhece
/// pelo número.
pub fn image(core: &Core, path: &str, limits: Limits, cancel: Option<&Cancel>) -> Result<Response, NetError> {
    let network = |e: AppError| NetError::Network(e.to_string());
    let client = client(core).map_err(network)?;
    let Some(work) = cover_work(core, path).map_err(network)? else { return client.image(path, limits, cancel) };
    let id = manga_number(core, &client, &work, cancel).map_err(network)?;
    client.image(&format!("/api/v1/manga/{id}/thumbnail"), limits, cancel)
}

/// A obra de uma capa. `None`: o caminho não é de uma capa.
fn cover_work(core: &Core, path: &str) -> AppResult<Option<String>> {
    if let Some((source_id, url)) = decode(path).ok().and_then(|(source_id, payload)| Some((source_id, payload.strip_prefix(COVER)?))) {
        return Ok(Some(encode(source_id, url)));
    }
    if address::cover_address(path).is_none() {
        return Ok(None);
    }
    use rusqlite::OptionalExtension;
    Ok(core.db().query_row("SELECT remote_id FROM online_series WHERE cover_url = ?1", [path], |r| r.get(0)).optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compat_jar_comes_before_the_server_and_carries_locale_list() {
        let parts: Vec<_> = std::env::split_paths(&class_path().unwrap()).collect();
        assert_eq!(parts, [Path::new(COMPAT_JAR), Path::new(JAR)]);
        let mut jar = zip::ZipArchive::new(std::io::Cursor::new(COMPAT_BYTES)).unwrap();
        let names: Vec<String> = (0..jar.len()).map(|i| jar.by_index(i).unwrap().name().unwrap().to_string()).collect();
        assert!(names.contains(&"android/os/LocaleList.class".to_string()), "{names:?}");
        // Só classes do Android: nada que substitua o próprio Suwayomi ou as extensões.
        assert!(names.iter().all(|n| n.starts_with("android/")), "{names:?}");
        assert!(jar.by_name("android/os/LocaleList.class").unwrap().size() > 0);
    }

    #[test]
    fn the_entry_point_comes_from_the_jar_manifest() {
        let manifest = "Manifest-Version: 1.0\r\nMain-Class: suwayomi.tachidesk.MainKt\r\nImplementation-Version: r2366\r\n";
        assert_eq!(manifest_main_class(manifest).as_deref(), Some("suwayomi.tachidesk.MainKt"));
        assert_eq!(manifest_main_class("Manifest-Version: 1.0\n"), None);
    }

    #[test]
    fn the_compat_jar_is_written_once_and_replaced_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        place_compat(dir.path()).unwrap();
        assert_eq!(std::fs::read(dir.path().join(COMPAT_JAR)).unwrap(), COMPAT_BYTES);
        std::fs::write(dir.path().join(COMPAT_JAR), b"antigo").unwrap();
        place_compat(dir.path()).unwrap();
        assert_eq!(std::fs::read(dir.path().join(COMPAT_JAR)).unwrap(), COMPAT_BYTES);
        assert!(!dir.path().join(format!("{COMPAT_JAR}.part")).exists());
    }

    // Respostas copiadas do Suwayomi v2.4.2366 rodando a extensão do Webtoons.com.
    #[test]
    fn real_replies_become_prancha_types() {
        let page: MangaPage = read_reply(br#"{"data":{"fetchSourceManga":{"hasNextPage":true,"mangas":[{"url":"/en/hero-killer/list?title_no=2745","title":"Hero Killer","thumbnailUrl":"/api/v1/manga/1/thumbnail"}]}}}"#, "fetchSourceManga").unwrap();
        let page = to_search_page("55", page);
        assert!(page.has_more);
        assert_eq!((page.results[0].id.as_str(), page.results[0].cover_url.as_deref()), ("55:/en/hero-killer/list?title_no=2745", Some("55:obra /en/hero-killer/list?title_no=2745")));
        assert!(is_cover_path(page.results[0].cover_url.as_deref().unwrap()), "a capa passa pela conferência de sources::safe_cover");

        let reply: ChaptersReply = read_reply(br#"{"data":{"fetchChapters":{"chapters":[{"id":7,"url":"/ep/1","name":"Episode 1 (ch. 1)","chapterNumber":1,"sourceOrder":1,"uploadDate":"1620684028000","scanlator":"Grupo A"},{"id":8,"url":"/ep/x","name":"Extra","chapterNumber":-1,"sourceOrder":2,"uploadDate":"0","scanlator":" "},{"id":9,"url":"/ep/2.5","name":"Meio","chapterNumber":2.5,"sourceOrder":3,"uploadDate":"1","scanlator":null}]}}}"#, "fetchChapters").unwrap();
        let chapters: Vec<SourceChapter> = reply.chapters.into_iter().map(|chapter| to_chapter("55", chapter)).collect();
        // O grupo vem da fonte; em branco ou ausente é "sem grupo".
        assert_eq!(chapters.iter().map(|c| c.group.as_deref()).collect::<Vec<_>>(), vec![Some("Grupo A"), None, None]);
        let chapters: Vec<Chapter> = chapters.into_iter().map(|c| c.chapter).collect();
        assert_eq!((chapters[0].id.as_str(), chapters[0].number.as_deref(), chapters[0].published_at, chapters[0].order), ("55:/ep/1", Some("1"), Some(1_620_684_028_000), 1));
        assert_eq!((chapters[1].number.as_deref(), chapters[1].published_at), (None, None));
        assert_eq!(chapters[2].number.as_deref(), Some("2.5"));

        let reply: PagesReply = read_reply(br#"{"data":{"fetchChapterPages":{"pages":["/api/v1/manga/1/chapter/1/page/0","/api/v1/manga/1/chapter/1/page/1"]}}}"#, "fetchChapterPages").unwrap();
        let pages = to_pages(reply.pages);
        assert_eq!((pages[1].index, pages[1].url.as_str()), (1, "/api/v1/manga/1/chapter/1/page/1"));
    }

    #[test]
    fn the_registration_is_a_mihon_backup_with_one_series_outside_the_library() {
        // Uma fonte com número maior que i64::MAX/2 e sem capa: o formato inteiro, byte a byte.
        let read = |bytes: &[u8]| {
            let mut out = Vec::new();
            std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(bytes), &mut out).unwrap();
            out
        };
        let plain = read(&registration("300", "/a", "T", None).unwrap());
        assert_eq!(plain, [&[0x0a, 13][..], &[0x08, 0xac, 0x02], &[0x12, 2], b"/a", &[0x1a, 1], b"T", &[0xa0, 0x06, 0]].concat());
        let with_cover = read(&registration("300", "/a", "T", Some("https://x")).unwrap());
        assert!(with_cover.windows(11).any(|w| w == [&[0x4a, 9][..], b"https://x"].concat()));
        assert_eq!(registration("abc", "/a", "T", None).unwrap_err().code(), "source_data");
    }

    #[test]
    fn covers_come_from_the_series_or_from_the_address_android_keeps() {
        assert!(is_cover_path("55:obra /manga/1") && is_cover_path("55:capa https://site/c.jpg"));
        for other in ["/api/v1/manga/1/thumbnail", "55:/manga/1", "https://site/c.jpg", "55:capa file:///c.jpg"] {
            assert!(!is_cover_path(other), "{other}");
        }
    }

    #[test]
    fn details_fill_what_the_screen_shows() {
        let reply: MangaReply = read_reply(br#"{"data":{"fetchManga":{"manga":{"title":"T","author":"A","artist":"A","description":"D","status":"ON_HIATUS","genre":["Action"],"thumbnailUrl":null}}}}"#, "fetchManga").unwrap();
        let details = to_details("55:/obra", reply.manga);
        assert_eq!(details.authors, ["A"]);
        assert!(matches!(details.status, Some(PublicationStatus::Hiatus)));
        let reply: MangaReply = read_reply(br#"{"data":{"fetchManga":{"manga":{"title":"T","author":null,"artist":null,"description":null,"status":"UNKNOWN","thumbnailUrl":null}}}}"#, "fetchManga").unwrap();
        assert!(to_details("55:/obra", reply.manga).status.is_none());
    }

    #[test]
    fn the_bridge_does_not_rate_a_series_by_itself() {
        let reply: MangaReply = read_reply(br#"{"data":{"fetchManga":{"manga":{"title":"T","author":null,"artist":null,"description":null,"status":"ONGOING","genre":["Ecchi","Young Adult"],"thumbnailUrl":null}}}}"#, "fetchManga").unwrap();
        let details = to_details("55:/obra", reply.manga);
        assert!(details.rating.is_none());
        assert_eq!(details.genres, ["Ecchi", "Young Adult"]);
    }

    #[test]
    fn only_sources_marked_safe_count_as_general() {
        let source = |warning: &str| to_source(SourceRow { id: "1".into(), name: "F".into(), lang: "en".into(), content_warning: warning.into(), supports_latest: true });
        assert!(matches!(source("SAFE").rating, ContentRating::General));
        for other in ["MIXED", "NSFW", ""] {
            assert!(matches!(source(other).rating, ContentRating::Adult), "{other}");
        }
    }

    #[test]
    fn an_error_from_the_source_reaches_the_person_shortened() {
        let body = json!({ "errors": [{ "message": "x".repeat(MAX_MESSAGE_CHARS + 50) }], "data": null }).to_string();
        let error = read_reply::<Value>(body.as_bytes(), "fetchManga").unwrap_err();
        assert_eq!(error.code(), "source_error");
        assert!(error.to_string().chars().count() < MAX_MESSAGE_CHARS + 40, "{error}");
    }

    #[test]
    fn only_the_sentence_of_an_error_reaches_the_person() {
        for message in [
            "Exception while fetching data (/fetchSourceManga) : HTTP error 503\njava.io.IOException: HTTP error 503\n\tat keiyoushi.a.t.a(Unknown Source)",
            "Exception while fetching data (/fetchSourceManga) : HTTP error 503 java.io.IOException: HTTP error 503 at keiyoushi.a.t.a(Unknown Source)",
            "HTTP error 503",
        ] {
            let error = source_error(message);
            assert_eq!((error.code(), error.http_status()), ("source_error", 503), "{message}");
            assert!(!error.to_string().contains("java"), "{error}");
        }
    }

    #[test]
    fn the_server_asks_prancha_to_pass_the_check_only_when_it_listens() {
        assert_eq!(solver_settings(None), vec![("flareSolverrEnabled", "false".to_string())]);
        let on = solver_settings(Some("http://127.0.0.1:5000/abc"));
        assert!(on.contains(&("flareSolverrEnabled", "true".into())));
        assert!(on.contains(&("flareSolverrUrl", "http://127.0.0.1:5000/abc".into())));
    }

    #[test]
    fn https_goes_through_the_dns_tunnel_only_when_it_is_open() {
        assert!(proxy_settings(None).is_empty());
        assert_eq!(proxy_settings(Some(5300)), vec!["-Dhttps.proxyHost=127.0.0.1".to_string(), "-Dhttps.proxyPort=5300".to_string()]);
    }

    #[test]
    fn a_site_behind_an_anti_robot_check_says_so_in_plain_words() {
        let error = source_error("Exception while fetching data (/fetchSourceManga) : Cloudflare bypass currently disabled\njava.io.IOException: Cloudflare bypass currently disabled\n\tat keiyoushi.a.t.a(Unknown Source)");
        assert_eq!(error.code(), "source_protected");
        assert!(error.to_string().contains("verificação anti-robô"), "{error}");
        assert!(!error.to_string().contains("java"), "{error}");
    }

    // Pilhas reais do Suwayomi v2.4.2366 com a ToonLivre 1.6.91 (2026-12-17), encurtadas.
    const STUB_TRACE: &str = "Exception while fetching data (/fetchSourceManga) : Stub!\r\n\r\njava.lang.RuntimeException: Stub!\n\tat android.os.LocaleList.getDefault(LocaleList.java:58)\n\tat eu.kanade.tachiyomi.a.a.a.p.a(Unknown Source)\n\tat keiyoushi.source.a.headersBuilder(Unknown Source)\n\tat eu.kanade.tachiyomi.source.online.HttpSource.getHeaders(HttpSource.kt:73)";
    const NETWORK_TRACE: &str = "Exception while fetching data (/fetchSourceManga) : Unexpected response code for CONNECT: 403\n\njava.io.IOException: Unexpected response code for CONNECT: 403\n\tat keiyoushi.a.v.a(Unknown Source)\n\tat eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor.intercept(CloudflareInterceptor.kt:47)\n\tat keiyoushi.source.a.getPopularManga(Unknown Source)";

    #[test]
    fn an_android_function_missing_on_the_computer_is_named_as_such() {
        let error = source_error(STUB_TRACE);
        assert_eq!(error.code(), "source_unsupported");
        assert!(error.to_string().contains("Stub!"), "a mensagem original continua visível: {error}");
        assert!(error.to_string().contains("Android"), "{error}");
        assert!(!error.to_string().contains("java."), "{error}");
    }

    #[test]
    fn a_network_failure_is_not_taken_for_an_anti_robot_check() {
        // Todo pedido passa pelo CloudflareInterceptor, então a pilha sempre o cita. Só a frase do erro ou o caminho da
        // verificação (resolveCloudflare) dizem que o site pediu a verificação.
        let error = source_error(NETWORK_TRACE);
        assert_eq!(error.code(), "source_error");
        assert!(error.to_string().contains("CONNECT: 403"), "{error}");
        let challenge = "Exception while fetching data (/fetchSourceManga) : java.net.SocketTimeoutException: timeout\njava.io.IOException: java.net.SocketTimeoutException: timeout\n\tat eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor.resolveCloudflare(CloudflareInterceptor.kt:110)\n\tat eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor.intercept(CloudflareInterceptor.kt:66)";
        assert_eq!(source_error(challenge).code(), "source_protected");
        let failed_bypass = "Exception while fetching data (/fetchSourceManga) : java.io.IOException: eu.kanade.tachiyomi.network.interceptor.CloudflareInterceptor$CloudflareBypassException";
        assert_eq!(source_error(failed_bypass).code(), "source_protected");
    }

    #[test]
    fn cookies_from_a_site_replace_only_what_that_site_had() {
        let cookie = |domain: &str, text: &str| SiteCookie { domain: domain.into(), text: text.into() };
        let existing = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE properties SYSTEM \"http://java.sun.com/dtd/properties.dtd\">\n<properties>\n<entry key=\"site.com.size\">1</entry>\n<entry key=\"site.com.0\">velho=1; path=/</entry>\n<entry key=\"www.site.com.size\">1</entry>\n<entry key=\"www.site.com.0\">outro=1; path=/</entry>\n<entry key=\"site.com.br.size\">1</entry>\n<entry key=\"site.com.br.0\">br=1; path=/</entry>\n</properties>\n";
        let file = with_cookies(existing, &[cookie("site.com", "cf_clearance=a&b; Path=/; Secure"), cookie("site.com", "sessao=2")]);
        assert!(!file.contains("velho=1"), "{file}");
        assert!(file.contains("<entry key=\"site.com.size\">2</entry>"), "{file}");
        assert!(file.contains("<entry key=\"site.com.0\">cf_clearance=a&amp;b; Path=/; Secure</entry>"), "{file}");
        assert!(file.contains("<entry key=\"site.com.1\">sessao=2</entry>"), "{file}");
        assert!(file.contains("www.site.com.0\">outro=1") && file.contains("site.com.br.0\">br=1"), "outros domínios ficam: {file}");
        assert!(file.starts_with("<?xml") && file.ends_with("</properties>\n"), "{file}");

        // Sem arquivo ainda, o servidor nunca falou com site nenhum.
        let fresh = with_cookies("", &[cookie("site.com", "a=1")]);
        assert!(fresh.starts_with("<?xml") && fresh.contains("<entry key=\"site.com.0\">a=1</entry>") && fresh.ends_with("</properties>\n"), "{fresh}");
    }

    fn package(entries: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pacote.zip");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, body) in entries {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(body).unwrap();
        }
        writer.finish().unwrap();
        (dir, path)
    }

    #[test]
    fn only_java_and_the_server_are_unpacked() {
        let java = format!("v/{JAVA}");
        let (dir, path) = package(&[(&java, b"java"), ("v/jre/lib/x", b"lib"), ("v/bin/Suwayomi-Server.jar", b"jar"), ("v/electron/electron.exe", b"e"), ("v/Suwayomi-Launcher.jar", b"l"), ("../fora.txt", b"f")]);
        let target = dir.path().join("alvo");
        unpack(&path, &target).unwrap();
        assert!(is_complete(&target));
        assert!(target.join("jre/lib/x").is_file());
        assert!(!target.join("electron").exists());
        assert!(!target.join("Suwayomi-Launcher.jar").exists());
        assert!(!dir.path().join("fora.txt").exists());
    }

    #[test]
    fn a_tar_package_keeps_java_executable_and_stays_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pacote.tar.gz");
        let mut writer = tar::Builder::new(flate2::write::GzEncoder::new(File::create(&path).unwrap(), flate2::Compression::fast()));
        let java = format!("v/{JAVA}");
        for (name, mode, body) in [(java.as_str(), 0o755, "java"), ("v/jre/lib/x", 0o644, "lib"), ("v/bin/Suwayomi-Server.jar", 0o644, "jar"), ("v/electron/electron", 0o755, "e"), ("v/jre/../../../fora.txt", 0o644, "f")] {
            let mut header = tar::Header::new_gnu();
            // Direto no cabeçalho: o `tar` recusa escrever um caminho com `..`.
            header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
            header.set_size(body.len() as u64);
            header.set_mode(mode);
            header.set_cksum();
            writer.append(&header, body.as_bytes()).unwrap();
        }
        writer.into_inner().unwrap().finish().unwrap();
        let target = dir.path().join("a").join("alvo");
        unpack(&path, &target).unwrap();
        assert!(is_complete(&target) && target.join("jre/lib/x").is_file() && !target.join("electron").exists());
        assert!(!dir.path().join("fora.txt").exists() && !dir.path().join("a").join("fora.txt").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |file: &str| std::fs::metadata(target.join(file)).unwrap().permissions().mode() & 0o111;
            assert!(mode(JAVA) != 0 && mode("jre/lib/x") == 0);
        }
    }

    /// Quem abre o processo pode ser uma thread que termina logo: ele continua, e só sai quando o Prancha solta o `Sender`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_process_outlives_the_caller_and_leaves_with_the_app() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let (mut child, parent) = std::thread::spawn(move || spawn_with_app(command).unwrap()).join().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.try_wait().unwrap().is_none());
        drop(parent);
        let deadline = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "o processo ficou aberto");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    // O pacote oficial deste sistema, baixado antes: confere o SHA-256, extrai, inicia o servidor e encerra. Rode com
    // `PRANCHA_SUWAYOMI_PACKAGE=<arquivo> cargo test -p prancha-core --lib real_component -- --ignored --nocapture`.
    #[test]
    #[ignore = "depende do pacote do Suwayomi e do Java dele"]
    fn the_real_component_unpacks_starts_and_stops() {
        let file = PathBuf::from(std::env::var("PRANCHA_SUWAYOMI_PACKAGE").expect("PRANCHA_SUWAYOMI_PACKAGE"));
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!((bytes.len() as u64, sha256_hex(&bytes).as_str()), (package::BYTES, package::SHA256));
        let dir = tempfile::tempdir().unwrap();
        let core = Core::init(dir.path().to_path_buf(), std::sync::Arc::new(|_, _| {})).unwrap();
        let component = root(&core).join(VERSION);
        unpack(&file, &component).unwrap();
        let mut server = start(&core, &component).unwrap();
        assert!(server.is_running());
        let about: Value = server.client.graphql("aboutServer", "{ aboutServer { version } }", json!({}), None).unwrap();
        println!("{about}");
        let pid = server.child.as_ref().unwrap().id();
        drop(server);
        #[cfg(target_os = "linux")]
        assert!(!Path::new(&format!("/proc/{pid}")).exists(), "o Java ficou aberto");
        let _ = pid;
    }

    #[test]
    fn a_package_without_java_or_server_is_refused() {
        let (dir, path) = package(&[("v/bin/Suwayomi-Server.jar", b"jar")]);
        assert_eq!(unpack(&path, &dir.path().join("alvo")).unwrap_err().code(), "component_package");
    }
}
