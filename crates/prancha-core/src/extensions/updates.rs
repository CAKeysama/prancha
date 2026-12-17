//! Versões novas das extensões instaladas: o aviso na central, o contador da navegação e "Atualizar todas".
//!
//! Só conta a versão oferecida pelo repositório de onde a extensão veio, com a mesma chave da instalação, que
//! este Prancha consegue rodar. Uma versão que pede permissões novas não é instalada por "Atualizar todas":
//! ela passa pela revisão da tela, como numa atualização feita uma a uma.

use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;

use super::install;
use super::repository::{self, ExtensionEntry};
use crate::core::Core;
use crate::db::now_ms;
use crate::error::AppResult;
use crate::library;
use crate::notifications::{self, Event, Kind, NewNotification};

/// A interface atualiza o contador da navegação quando recebe isto, com o número de extensões a atualizar.
pub const EVENT_CHANGED: &str = "extensions:updates";

/// Repositórios sincronizados há mais que isto são consultados de novo na abertura do app.
const RECHECK_AFTER_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUpdate {
    pub id: String,
    pub name: String,
    pub version: String,
    pub available_version: String,
    /// A versão nova pede o que a instalada não tinha: só atualiza depois da revisão na tela.
    pub new_permissions: Vec<String>,
}

/// O que a versão nova pede além da instalada, com o texto que a tela de revisão também mostra.
pub fn new_permissions(installed: &ExtensionEntry, offered: &ExtensionEntry) -> Vec<String> {
    let mut added = Vec::new();
    if offered.runtime != installed.runtime {
        added.push("Outro tipo de execução".to_string());
    }
    if offered.capabilities.network && !installed.capabilities.network {
        added.push("Acesso à internet".to_string());
    }
    for host in &offered.capabilities.allowed_hosts {
        if !installed.capabilities.allowed_hosts.contains(host) {
            added.push(host.clone());
        }
    }
    if offered.capabilities.storage && !installed.capabilities.storage {
        added.push("Guardar dados próprios".to_string());
    }
    added
}

fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((semver::Version::parse(candidate), semver::Version::parse(current)), (Ok(a), Ok(b)) if a > b)
}

/// Extensões instaladas com versão nova que dá para instalar: do próprio repositório (habilitado, com a chave da
/// instalação e sem chave nova à espera de revisão) e compatível com esta versão do app.
pub fn pending(conn: &Connection, app_version: &str) -> AppResult<Vec<PendingUpdate>> {
    let mut statement = conn.prepare(
        "SELECT i.id, i.name, i.version, i.entry, r.entry
         FROM installed_extensions i
         JOIN repository_extensions r ON r.repository_id = i.repository_id AND r.extension_id = i.id
         JOIN source_repositories s ON s.id = i.repository_id AND s.enabled = 1 AND s.status != 'key_changed' AND s.public_key = i.public_key
         ORDER BY i.name COLLATE NATSORT",
    )?;
    let rows = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, version, installed, offered) = row?;
        // Uma linha ilegível não impede as outras.
        let (Ok(installed), Ok(offered)) = (serde_json::from_str::<ExtensionEntry>(&installed), serde_json::from_str::<ExtensionEntry>(&offered)) else {
            log::warn!("extensão {id}: dados do catálogo ilegíveis");
            continue;
        };
        if !is_newer(&offered.version, &version) || repository::incompatibility(&offered, app_version).is_some() || offered.capabilities.authentication {
            continue;
        }
        out.push(PendingUpdate { id, name, version, available_version: offered.version.clone(), new_permissions: new_permissions(&installed, &offered) });
    }
    Ok(out)
}

/// Avisa a interface do número atual. Uma falha aqui só deixa o contador para a próxima consulta.
pub fn announce(core: &Core) {
    match pending(&core.db(), env!("CARGO_PKG_VERSION")) {
        Ok(list) => (core.emit)(EVENT_CHANGED, json!({ "count": list.len() })),
        Err(e) => log::warn!("contagem de atualizações de extensões: {e}"),
    }
}

/// Um aviso na central para as versões ainda não anunciadas. Cada versão de cada extensão é anunciada uma vez,
/// e as que chegam na mesma semana somam no aviso ainda não lido.
pub fn notify(core: &Core) {
    let found = match pending(&core.db(), env!("CARGO_PKG_VERSION")) {
        Ok(found) => found,
        Err(e) => {
            log::warn!("atualizações de extensões: {e}");
            return;
        }
    };
    (core.emit)(EVENT_CHANGED, json!({ "count": found.len() }));
    if found.is_empty() {
        return;
    }
    let mut notice = NewNotification::new(Kind::ExtensionUpdates).grouped(notifications::EXTENSION_UPDATES_WINDOW_MS);
    for update in &found {
        notice = notice.event(Event::new(format!("extension:update:{}:{}", update.id, update.available_version)).item(format!("{} {}", update.name, update.available_version)));
    }
    notifications::publish(core, &notice);
}

/// Na abertura: com a leitura online ligada, consulta os repositórios que não foram consultados no último dia e
/// avisa as versões novas. Cada repositório registra o próprio resultado, como na sincronização da tela.
pub fn check_on_startup(core: &Core) -> AppResult<()> {
    let online = library::get_setting(&core.db(), "plugins.online")?.and_then(|v| v.as_bool()).unwrap_or(false);
    if !online {
        return Ok(());
    }
    let installed: i64 = core.db().query_row("SELECT count(*) FROM installed_extensions", [], |r| r.get(0))?;
    if installed == 0 {
        return Ok(());
    }
    let due: bool = core.db().query_row(
        "SELECT EXISTS (SELECT 1 FROM source_repositories WHERE enabled = 1 AND (last_sync_at IS NULL OR last_sync_at < ?1))",
        [now_ms() - RECHECK_AFTER_MS],
        |r| r.get(0),
    )?;
    if due {
        repository::sync_all(core)?;
    }
    notify(core);
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedExtension {
    pub id: String,
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedUpdate {
    pub id: String,
    pub name: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAllReport {
    pub updated: Vec<UpdatedExtension>,
    pub failed: Vec<FailedUpdate>,
    /// Pedem permissões novas: ficaram como estavam, à espera da revisão uma a uma.
    pub needs_review: Vec<PendingUpdate>,
}

/// Atualiza, uma por uma, as que não pedem nada novo. Cada atualização passa pelas mesmas conferências de
/// sempre (assinatura, SHA-256, fontes declaradas); a falha de uma fica no relatório e não para as outras.
pub fn update_all(core: &Core) -> AppResult<UpdateAllReport> {
    let mut report = UpdateAllReport::default();
    // Em separado: a conexão não pode ficar presa durante as atualizações, que também a usam.
    let found = pending(&core.db(), env!("CARGO_PKG_VERSION"))?;
    for update in found {
        if !update.new_permissions.is_empty() {
            report.needs_review.push(update);
            continue;
        }
        match install::update(core, &update.id) {
            Ok(done) => report.updated.push(UpdatedExtension { id: done.id, name: done.name, version: done.version }),
            Err(error) => {
                log::warn!("atualização de {}: {error}", update.id);
                report.failed.push(FailedUpdate { id: update.id, name: update.name, message: error.to_string() });
            }
        }
    }
    announce(core);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::repository::Capabilities;

    fn entry(network: bool, hosts: &[&str], storage: bool) -> ExtensionEntry {
        let mut entry: ExtensionEntry = serde_json::from_value(json!({
            "id": "com.exemplo.ext", "name": "Ext", "version": "1.0.0", "description": null, "authors": [], "languages": ["pt-BR"],
            "runtime": "wasm-component", "apiVersion": "1", "minAppVersion": "0.1.0", "artifactUrl": "https://exemplo.com/a.wasm",
            "size": 1, "sha256": "0".repeat(64), "signatureUrl": "https://exemplo.com/a.sig", "supportedKinds": ["comic"],
            "contentRating": "general", "sources": [],
            "capabilities": { "network": false, "storage": false, "authentication": false, "allowedHosts": [] }
        }))
        .unwrap();
        entry.capabilities = Capabilities { network, storage, authentication: false, allowed_hosts: hosts.iter().map(|h| h.to_string()).collect() };
        entry
    }

    #[test]
    fn only_what_the_installed_version_did_not_have_counts_as_new() {
        let installed = entry(true, &["a.com"], false);
        assert!(new_permissions(&installed, &entry(true, &["a.com"], false)).is_empty());
        assert!(new_permissions(&installed, &entry(false, &[], false)).is_empty(), "pedir menos não precisa de revisão");
        assert_eq!(new_permissions(&installed, &entry(true, &["a.com", "b.com"], true)), ["b.com", "Guardar dados próprios"]);
        assert_eq!(new_permissions(&entry(false, &[], false), &entry(true, &[], false)), ["Acesso à internet"]);
        let mut other_runtime = installed.clone();
        other_runtime.runtime = "suwayomi".into();
        assert_eq!(new_permissions(&installed, &other_runtime), ["Outro tipo de execução"]);
    }
}
