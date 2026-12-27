//! Recomendados do Início: obras das fontes instaladas que combinam com o que a pessoa lê. Tudo acontece no aparelho:
//! o gosto não sai daqui, e as fontes só recebem os mesmos pedidos de listas que Explorar já faz.
//!
//! - **Candidatas** ([`refresh`]): uma vez por dia, em segundo plano, as listas Populares e Recentes de poucas fontes,
//!   primeiro as que a pessoa mais usa. O bloqueio de obras com menores vale como em Explorar.
//! - **Prateleira** ([`shelf`]): calculada do banco ao abrir o Início, sem internet, e a mesma o dia inteiro.
//! - A lista de candidatas fica num arquivo, e não no banco: ela pode ser refeita a qualquer hora, e assim quem testa uma
//!   prévia volta para a versão oficial sem um banco "mais novo" do que o aplicativo.
//!
//! A conta em si está em [`ranking`].

pub mod ranking;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::net::Cancel;
use super::similar::title_key;
use super::sources::{self, IN_LIBRARY, SeriesCard, SourceKey};
use super::{downloads, minors};
use crate::core::Core;
use crate::db::now_ms;
use crate::error::AppResult;
use crate::library;
use ranking::{Candidate, Liked, Signals};

/// De quanto em quanto tempo o app confere se há o que consultar. Quase sempre não há, e a conferência é só no banco.
pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

const FILE: &str = "sugestoes.json";
/// As obras recusadas. Fica nas configurações porque é escolha da pessoa: vai no backup.
const DISMISSED_SETTING: &str = "suggestions.dismissed";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Com menos obras do que isto na biblioteca, ainda não há gosto para seguir.
const MIN_LIBRARY: usize = 3;
/// Obras na prateleira do Início, e quantas "Ver tudo" mostra.
pub const SHELF: usize = 12;
const LISTED: usize = 36;
/// Uma prateleira com duas ou três obras não ajuda.
const MIN_SHELF: usize = 4;
/// Fontes consultadas por dia.
const MAX_SOURCES: usize = 3;
/// Uma fonte que falhou espera menos do que o dia.
const RETRY_MS: i64 = 3 * 60 * 60 * 1000;
/// Intervalo mínimo entre dois pedidos à mesma fonte, como na verificação da biblioteca.
const REQUEST_INTERVAL_MS: u64 = 1500;
/// Uma candidata que as listas não trazem mais sai depois disto.
const KEEP_MS: i64 = 14 * DAY_MS;
const MAX_POOL: usize = 600;
const MAX_DISMISSED: usize = 200;

/// Onde uma obra está. O id do banco não serve: ele pode ser reaproveitado depois que uma obra sai.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
struct Place {
    extension: String,
    source: String,
    remote: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Listed {
    #[serde(flatten)]
    place: Place,
    popularity: f64,
    seen_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Shelved {
    #[serde(flatten)]
    place: Place,
    because: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Shown {
    count: u32,
    last_at: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// Quando cada fonte ("extensão/fonte") pode ser consultada de novo.
    next_at: BTreeMap<String, i64>,
    pool: Vec<Listed>,
    shelf: Vec<Shelved>,
    shelf_at: i64,
    /// Por título normalizado: a mesma obra em outra fonte conta junto.
    shown: BTreeMap<String, Shown>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Dismissed {
    title: String,
    genres: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub series: SeriesCard,
    /// O título da obra da biblioteca que mais puxou esta.
    pub because: String,
}

fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// Um arquivo que não dá para ler é o mesmo que nenhum: a próxima consulta refaz.
fn read_state(data_dir: &Path) -> State {
    std::fs::read(path(data_dir)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn write_state(core: &Core, state: &State) {
    let path = path(&core.paths.data_dir);
    let temporary = path.with_extension("json.tmp");
    let written = serde_json::to_vec(state).map_err(std::io::Error::from).and_then(|bytes| std::fs::write(&temporary, bytes)).and_then(|()| std::fs::rename(&temporary, &path));
    if let Err(e) = written {
        log::warn!("recomendados: a lista não foi salva ({e})");
    }
}

fn dismissed(conn: &Connection) -> AppResult<Vec<Dismissed>> {
    Ok(library::get_setting(conn, DISMISSED_SETTING)?.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default())
}

struct Taste {
    works: Vec<Liked>,
    /// Quanto cada fonte pesa na leitura, da mais usada para a menos.
    sources: Vec<(SourceKey, f64)>,
    languages: HashSet<String>,
    /// Os títulos que a pessoa já tem, online ou em arquivos.
    owned: HashSet<String>,
}

fn taste(conn: &Connection, now: i64) -> AppResult<Taste> {
    let mut statement = conn.prepare(&format!(
        "SELECT o.title, o.genres, o.extension_id, o.source_id, o.language, o.favorite, o.following,
                (SELECT count(DISTINCT coalesce(c.number, c.id)) FROM online_chapters c WHERE c.series_id = o.id AND c.completed_at IS NOT NULL),
                coalesce((SELECT max(c.last_read_at) FROM online_chapters c WHERE c.series_id = o.id), o.created_at)
         FROM online_series o WHERE {IN_LIBRARY} ORDER BY o.id"
    ))?;
    type Row = (String, String, String, String, Option<String>, bool, bool, i64, i64);
    let rows: Vec<Row> = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)))?.collect::<Result<_, _>>()?;
    let mut works: Vec<Liked> = Vec::new();
    let mut by_title: HashMap<String, usize> = HashMap::new();
    let mut sources: HashMap<SourceKey, f64> = HashMap::new();
    let mut languages = HashSet::new();
    let mut owned = HashSet::new();
    for (title, genres, extension, source, language, favorite, following, chapters_read, last_at) in rows {
        let weight = ranking::weight(&Signals { favorite, following, chapters_read, idle_days: (now - last_at) as f64 / DAY_MS as f64 });
        *sources.entry((extension, source)).or_default() += weight;
        languages.extend(language);
        let key = title_key(&title);
        owned.insert(key.clone());
        let genres = ranking::canonical_genres(&serde_json::from_str::<Vec<String>>(&genres).unwrap_or_default());
        if genres.is_empty() {
            continue;
        }
        // A mesma obra guardada por duas fontes conta uma vez, com o peso maior.
        match by_title.get(&key) {
            Some(&at) if works[at].weight >= weight => {}
            Some(&at) => works[at] = Liked { title, genres, weight },
            None => {
                by_title.insert(key, works.len());
                works.push(Liked { title, genres, weight });
            }
        }
    }
    let mut statement = conn.prepare("SELECT DISTINCT series FROM comics WHERE series IS NOT NULL")?;
    for series in statement.query_map([], |r| r.get::<_, String>(0))? {
        owned.insert(title_key(&series?));
    }
    owned.remove("");
    let mut sources: Vec<(SourceKey, f64)> = sources.into_iter().collect();
    sources.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(Taste { works, sources, languages, owned })
}

/// As fontes a consultar: as que a pessoa mais usa e, sobrando lugar, outras no idioma em que ela lê. Uma fonte adulta só
/// entra se já houver obra dela na biblioteca.
fn sources_to_ask(conn: &Connection, taste: &Taste) -> AppResult<Vec<(SourceKey, bool)>> {
    let available = sources::available_sources(conn)?;
    let mut chosen: Vec<(SourceKey, bool)> = Vec::new();
    for (key, _) in &taste.sources {
        if let Some(source) = available.iter().find(|s| s.extension_id == key.0 && s.source_id == key.1) {
            chosen.push((key.clone(), source.supports_latest));
        }
    }
    for source in available.iter().filter(|s| s.rating != "adult" && taste.languages.contains(&s.language)) {
        let key = (source.extension_id.clone(), source.source_id.clone());
        if chosen.iter().all(|(known, _)| *known != key) {
            chosen.push((key, source.supports_latest));
        }
    }
    chosen.truncate(MAX_SOURCES);
    Ok(chosen)
}

/// Consulta as fontes que já podem ser consultadas. Devolve se alguma candidata chegou. Sem gosto conhecido, ou com a
/// leitura online desligada, nenhuma fonte é incomodada.
pub fn refresh(core: &Core) -> AppResult<bool> {
    let chosen = {
        let conn = core.db();
        if !sources::online_enabled(&conn) {
            return Ok(false);
        }
        let taste = taste(&conn, now_ms())?;
        if taste.works.len() < MIN_LIBRARY {
            return Ok(false);
        }
        sources_to_ask(&conn, &taste)?
    };
    let next_at = {
        let _file = core.suggestions.lock().unwrap_or_else(|e| e.into_inner());
        read_state(&core.paths.data_dir).next_at
    };
    let mut arrived = false;
    for ((extension, source), latest) in chosen {
        let name = format!("{extension}/{source}");
        // Uma data muito à frente é de um relógio que foi corrigido.
        if next_at.get(&name).is_some_and(|at| (now_ms()..=now_ms() + DAY_MS).contains(at)) {
            continue;
        }
        if !sources::online_enabled(&core.db()) {
            break;
        }
        let (listed, complete) = ask(core, &extension, &source, latest);
        let now = now_ms();
        arrived |= !listed.is_empty();
        let _file = core.suggestions.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = read_state(&core.paths.data_dir);
        state.next_at.insert(name, now + if complete { DAY_MS } else { RETRY_MS });
        merge(&mut state.pool, listed, now);
        write_state(core, &state);
    }
    if arrived {
        (core.emit)(crate::import::EVENT_LIBRARY, serde_json::json!({}));
    }
    Ok(arrived)
}

/// As listas Populares e Recentes de uma fonte, e se todas responderam.
fn ask(core: &Core, extension: &str, source: &str, latest: bool) -> (Vec<Listed>, bool) {
    let name = format!("{extension}/{source}");
    let interval = sources::source_row(&core.db(), extension, source).map(|row| row.min_interval_ms).unwrap_or(0).max(REQUEST_INTERVAL_MS);
    let cancel = Cancel::default();
    let mut listed: Vec<Listed> = Vec::new();
    for popular in [true, false] {
        if !popular && !latest {
            continue;
        }
        if downloads::wait_turn(core, &name, interval, &cancel).is_err() {
            return (listed, false);
        }
        let page = if popular { sources::popular(core, extension, source, 1, None, None) } else { sources::latest(core, extension, source, 1, None, None) };
        let results = match page {
            Ok(page) => page.results,
            Err(error) => {
                log::warn!("recomendados: {name} não respondeu ({})", error.code());
                return (listed, false);
            }
        };
        let total = results.len() as f64;
        for (at, series) in results.into_iter().enumerate() {
            let place = Place { extension: series.extension_id, source: series.source_id, remote: series.remote_id };
            if listed.iter().all(|other| other.place != place) {
                listed.push(Listed { place, popularity: if popular { 1.0 - at as f64 / total } else { 0.0 }, seen_at: now_ms() });
            }
        }
    }
    (listed, true)
}

fn merge(pool: &mut Vec<Listed>, listed: Vec<Listed>, now: i64) {
    let fresh: HashSet<Place> = listed.iter().map(|item| item.place.clone()).collect();
    pool.retain(|item| !fresh.contains(&item.place) && (0..KEEP_MS).contains(&(now - item.seen_at)));
    pool.extend(listed);
    pool.sort_by_key(|item| std::cmp::Reverse(item.seen_at));
    pool.truncate(MAX_POOL);
}

/// O que não pode ser sugerido: o que a pessoa já tem, o que recusou e o que está numa fonte que saiu.
struct Rules {
    owned: HashSet<String>,
    dismissed: HashSet<String>,
    sources: HashSet<SourceKey>,
}

impl Rules {
    fn of(conn: &Connection, taste: &Taste, refused: &[Dismissed]) -> AppResult<Rules> {
        Ok(Rules {
            owned: taste.owned.clone(),
            dismissed: refused.iter().map(|item| item.title.clone()).collect(),
            sources: sources::available_sources(conn)?.into_iter().map(|s| (s.extension_id, s.source_id)).collect(),
        })
    }

    fn card(&self, conn: &Connection, place: &Place) -> AppResult<Option<SeriesCard>> {
        if !self.sources.contains(&(place.extension.clone(), place.source.clone())) {
            return Ok(None);
        }
        // O que a verificação de menores ainda não conferiu não aparece em lugar nenhum.
        let id: Option<i64> = conn
            .prepare_cached("SELECT id FROM online_series WHERE extension_id = ?1 AND source_id = ?2 AND remote_id = ?3 AND classification <> 'pending'")?
            .query_row([&place.extension, &place.source, &place.remote], |r| r.get(0))
            .optional()?;
        let Some(id) = id else { return Ok(None) };
        let card = sources::card(conn, id)?;
        let key = title_key(&card.title);
        let refused = self.owned.contains(&key) || self.dismissed.contains(&key) || minors::sexualizes_minors(&card.title, &card.genres);
        Ok((!refused).then_some(card))
    }
}

/// As recomendações do dia, da melhor para a pior. As primeiras [`SHELF`] são a prateleira do Início. Vazia quando não há
/// o que recomendar bem.
pub fn shelf(core: &Core) -> AppResult<Vec<Suggestion>> {
    shelf_at(core, now_ms())
}

/// `shelf` com a hora dada, para os testes passarem os dias.
pub fn shelf_at(core: &Core, now: i64) -> AppResult<Vec<Suggestion>> {
    let _file = core.suggestions.lock().unwrap_or_else(|e| e.into_inner());
    let conn = core.db();
    if !sources::online_enabled(&conn) {
        return Ok(Vec::new());
    }
    let taste = taste(&conn, now)?;
    if taste.works.len() < MIN_LIBRARY {
        return Ok(Vec::new());
    }
    let refused = dismissed(&conn)?;
    let rules = Rules::of(&conn, &taste, &refused)?;
    let mut state = read_state(&core.paths.data_dir);
    let today = stored(&conn, &rules, &state.shelf)?;
    let expired = !(0..DAY_MS).contains(&(now - state.shelf_at));
    // No mesmo dia, a prateleira só é refeita quando não tem o bastante: a primeira vez, ou depois de muitas recusas.
    if !expired && today.len() >= SHELF {
        return Ok(today);
    }
    if expired {
        for suggestion in today.iter().take(SHELF) {
            let shown = state.shown.entry(title_key(&suggestion.series.title)).or_insert(Shown { count: 0, last_at: now });
            *shown = Shown { count: shown.count + 1, last_at: now };
        }
        state.shown.retain(|_, shown| (0..KEEP_MS).contains(&(now - shown.last_at)));
    }
    let shelf = build(&conn, &rules, &taste, &refused, &state)?;
    let suggestions = stored(&conn, &rules, &shelf)?;
    // Sem candidatas ainda, nada conta como mostrado, e a prateleira nasce assim que elas chegarem.
    if expired && !shelf.is_empty() {
        state.shelf_at = now;
    }
    state.shelf = shelf;
    write_state(core, &state);
    Ok(if suggestions.len() < MIN_SHELF { Vec::new() } else { suggestions })
}

/// A última prateleira montada, sem montar outra nem gravar nada: é o que os widgets mostram com o app fechado.
pub fn last_shelf(conn: &Connection, data_dir: &Path) -> AppResult<Vec<Suggestion>> {
    if !sources::online_enabled(conn) {
        return Ok(Vec::new());
    }
    let rules = Rules::of(conn, &taste(conn, now_ms())?, &dismissed(conn)?)?;
    let suggestions = stored(conn, &rules, &read_state(data_dir).shelf)?;
    Ok(if suggestions.len() < MIN_SHELF { Vec::new() } else { suggestions })
}

fn stored(conn: &Connection, rules: &Rules, shelf: &[Shelved]) -> AppResult<Vec<Suggestion>> {
    let mut suggestions = Vec::new();
    for item in shelf {
        if let Some(series) = rules.card(conn, &item.place)? {
            suggestions.push(Suggestion { series, because: item.because.clone() });
        }
    }
    Ok(suggestions)
}

fn build(conn: &Connection, rules: &Rules, taste: &Taste, refused: &[Dismissed], state: &State) -> AppResult<Vec<Shelved>> {
    // A mesma obra em duas fontes entra uma vez, pela fonte que a pessoa mais usa.
    let preference = |place: &Place| taste.sources.iter().position(|((extension, source), _)| *extension == place.extension && *source == place.source).unwrap_or(usize::MAX);
    let mut places: Vec<Place> = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut by_title: HashMap<String, usize> = HashMap::new();
    for item in &state.pool {
        let Some(card) = rules.card(conn, &item.place)? else { continue };
        let genres = ranking::canonical_genres(&card.genres);
        if genres.is_empty() {
            continue;
        }
        let key = title_key(&card.title);
        match by_title.get(&key) {
            Some(&at) => {
                candidates[at].popularity = candidates[at].popularity.max(item.popularity);
                if preference(&item.place) < preference(&places[at]) {
                    places[at] = item.place.clone();
                }
            }
            None => {
                candidates.push(Candidate { genres, popularity: item.popularity, shown: state.shown.get(&key).map_or(0, |shown| shown.count) });
                places.push(item.place.clone());
                by_title.insert(key, places.len() - 1);
            }
        }
    }
    let refused: Vec<BTreeSet<String>> = refused.iter().map(|item| item.genres.clone()).collect();
    let picks = ranking::rank(&taste.works, &refused, &candidates, SHELF, LISTED);
    Ok(picks.into_iter().map(|pick| Shelved { place: places[pick.candidate].clone(), because: taste.works[pick.because].title.clone() }).collect())
}

/// "Não me interessa", ou a volta atrás. Vale para a obra em qualquer fonte.
pub fn set_dismissed(conn: &Connection, id: i64, value: bool) -> AppResult<()> {
    let card = sources::card(conn, id)?;
    let title = title_key(&card.title);
    let mut list = dismissed(conn)?;
    list.retain(|item| item.title != title);
    if value && !title.is_empty() {
        list.push(Dismissed { title, genres: ranking::canonical_genres(&card.genres) });
        // As mais antigas saem primeiro: o valor de uma configuração tem limite de tamanho.
        let extra = list.len().saturating_sub(MAX_DISMISSED);
        list.drain(..extra);
        while list.len() > 1 && serde_json::to_vec(&list).map_or(0, |bytes| bytes.len()) > 48 * 1024 {
            list.remove(0);
        }
    }
    library::set_setting(conn, DISMISSED_SETTING, &serde_json::json!(list))
}
