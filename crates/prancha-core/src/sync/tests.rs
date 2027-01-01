use std::collections::BTreeMap;
use std::sync::Arc;

use rusqlite::params;
use serde_json::{Value, json};

use super::*;
use crate::extensions::runtime::Chapter;
use crate::extensions::sources::{self, SourceChapter};

/// Nuvem falsa com as mesmas regras de conflito do banco (supabase/migrations/20261115220000_sync.sql), em memória.
#[derive(Default)]
struct FakeCloud {
    state: Mutex<Cloud>,
}

#[derive(Default)]
struct Cloud {
    seq: i64,
    rows: BTreeMap<String, (i64, Value)>,
    fail: bool,
    pushes: usize,
    history: BTreeMap<String, (i64, Value)>,
    without_history: bool,
}

fn row_key(c: &Value) -> String {
    let t = c["t"].as_str().unwrap();
    match t {
        "repository" => format!("repository|{}", c["url"].as_str().unwrap()),
        "extension" | "collection" => format!("{t}|{}", c["id"].as_str().unwrap()),
        "series" => format!("series|{}", c["key"].as_str().unwrap()),
        "chapter" => format!("chapter|{}|{}", c["series"].as_str().unwrap(), c["key"].as_str().unwrap()),
        "series_collection" => format!("series_collection|{}|{}", c["series"].as_str().unwrap(), c["collection"].as_str().unwrap()),
        _ => format!("mal_link|{}", c["series"].as_str().unwrap()),
    }
}

fn newer(change: &Value, old: &Value, at: &str) -> bool {
    change[at].as_i64().unwrap_or(0) > old[at].as_i64().unwrap_or(0)
}

impl Cloud {
    fn series_alive(&self, key: &str) -> bool {
        self.rows.get(&format!("series|{key}")).is_some_and(|(_, s)| s["removed"] != json!(true))
    }

    fn apply(&mut self, c: &Value) {
        let key = row_key(c);
        let old = self.rows.get(&key).map(|(_, v)| v.clone());
        let merged = match c["t"].as_str().unwrap() {
            "series" => {
                let mut row = old.unwrap_or_else(|| json!({ "following": false, "favorite": false, "chapter_sort": "desc", "removed": false }));
                for (field, at) in [("title", "meta_at"), ("following", "following_at"), ("favorite", "favorite_at"), ("chapter_sort", "chapter_sort_at"), ("reader_mode", "reader_mode_at"), ("removed", "removed_at")] {
                    if newer(c, &row, at) {
                        row[field] = c[field].clone();
                        row[at] = c[at].clone();
                        if field == "title" {
                            row["cover_url"] = c["cover_url"].clone();
                        }
                    }
                }
                for field in ["t", "key", "extension_id", "source_id", "item_key"] {
                    row[field] = c[field].clone();
                }
                if row["removed"] == json!(true) {
                    let series = c["key"].as_str().unwrap().to_string();
                    self.rows.retain(|k, _| !(k.starts_with(&format!("chapter|{series}|")) || k.starts_with(&format!("series_collection|{series}|"))));
                }
                row
            }
            "chapter" => {
                if !self.series_alive(c["series"].as_str().unwrap()) {
                    return;
                }
                let mut row = old.unwrap_or_else(|| json!({ "t": "chapter", "series": c["series"], "key": c["key"] }));
                for field in ["started_at", "acknowledged_at"] {
                    if let Some(v) = c[field].as_i64() {
                        row[field] = json!(row[field].as_i64().map_or(v, |o| o.min(v)));
                    }
                }
                if c.get("read").is_some() {
                    if row["read"] == json!(true) && c["read"] == json!(true) {
                        row["completed_at"] = json!(row["completed_at"].as_i64().unwrap().min(c["completed_at"].as_i64().unwrap_or(i64::MAX)));
                    } else if newer(c, &row, "read_at") {
                        row["completed_at"] = if c["read"] == json!(true) { json!(c["completed_at"].as_i64().or(c["read_at"].as_i64())) } else { Value::Null };
                    }
                    if newer(c, &row, "read_at") {
                        row["read"] = c["read"].clone();
                        row["read_at"] = c["read_at"].clone();
                    }
                }
                if c.get("page_index").is_some() && newer(c, &row, "position_at") {
                    for field in ["page_index", "page_count", "scroll_ratio", "position_at"] {
                        row[field] = c[field].clone();
                    }
                }
                row
            }
            "series_collection" | "mal_link" if !self.series_alive(c["series"].as_str().unwrap()) => return,
            _ => match old {
                Some(old) if !newer(c, &old, "at") => return,
                _ => c.clone(),
            },
        };
        self.seq += 1;
        self.rows.insert(key, (self.seq, merged));
    }
}

impl Cloud {
    /// As regras de supabase/migrations/20270101235000_history.sql.
    fn apply_history(&mut self, c: &Value) {
        let all = json!("0".repeat(32));
        let (t, merged) = match c["t"].as_str().unwrap() {
            "work" => (format!("work|{}", c["key"]), c.clone()),
            "gone" => {
                let at = c["at"].as_i64();
                self.history.retain(|_, (_, r)| r["t"] != "reading" || r["started_at"].as_i64() > at || (c["work"] != all && r["work"] != c["work"]));
                let used: std::collections::HashSet<String> = self.history.values().filter(|(_, r)| r["t"] == "reading").map(|(_, r)| r["work"].to_string()).collect();
                self.history.retain(|_, (_, w)| w["t"] != "work" || used.contains(&w["key"].to_string()));
                (format!("gone|{}", c["work"]), c.clone())
            }
            _ => {
                if self.history.values().any(|(_, g)| g["t"] == "gone" && (g["work"] == all || g["work"] == c["work"]) && g["at"].as_i64() >= c["started_at"].as_i64()) {
                    return;
                }
                let key = format!("reading|{}", c["uid"]);
                let mut row = c.clone();
                if let Some((_, old)) = self.history.get(&key) {
                    for field in ["ended_at", "active_ms", "pages"] {
                        row[field] = json!(old[field].as_i64().max(c[field].as_i64()));
                    }
                    row["finished"] = json!(old["finished"] == true || c["finished"] == true);
                    if old["moved_at"].as_i64() >= c["moved_at"].as_i64() {
                        for field in ["work", "item", "title", "number", "moved_at"] {
                            row[field] = old[field].clone();
                        }
                    }
                }
                (key, row)
            }
        };
        if self.history.get(&t).is_none_or(|(_, old)| *old != merged) {
            self.seq += 1;
            self.history.insert(t, (self.seq, merged));
        }
    }
}

impl Remote for FakeCloud {
    fn push(&self, device: &Value, changes: &[Value]) -> Result<Value, CallError> {
        let mut cloud = self.state.lock().unwrap();
        if cloud.fail {
            return Err(CallError::Api(crate::account::api::ApiError::Server(500)));
        }
        assert!(device["id"].as_str().is_some_and(|id| id.len() == 36), "o aparelho vai com o id");
        assert!(changes.len() <= MAX_BATCH);
        cloud.pushes += 1;
        for change in changes {
            cloud.apply(change);
        }
        Ok(json!({ "applied": changes.len(), "skipped": 0, "cursor": cloud.seq }))
    }

    fn pull(&self, since: i64, limit: u32) -> Result<Value, CallError> {
        let cloud = self.state.lock().unwrap();
        let mut rows: Vec<&(i64, Value)> = cloud.rows.values().filter(|(seq, _)| *seq > since).collect();
        rows.sort_by_key(|(seq, _)| *seq);
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let next = rows.last().map_or(since, |(seq, _)| *seq);
        Ok(json!({ "changes": rows.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(), "next": next, "more": more, "reset": false, "server_time": now_ms() }))
    }

    fn history_push(&self, changes: &[Value]) -> Result<Value, CallError> {
        let mut cloud = self.state.lock().unwrap();
        if cloud.without_history {
            return Err(CallError::Api(crate::account::api::ApiError::Missing));
        }
        for change in changes {
            cloud.apply_history(change);
        }
        Ok(json!({ "applied": changes.len(), "skipped": 0 }))
    }

    fn history_pull(&self, since: i64, _: u32) -> Result<Value, CallError> {
        let cloud = self.state.lock().unwrap();
        if cloud.without_history {
            return Err(CallError::Api(crate::account::api::ApiError::Missing));
        }
        let mut rows: Vec<&(i64, Value)> = cloud.history.values().filter(|(seq, _)| *seq > since).collect();
        rows.sort_by_key(|(seq, _)| *seq);
        // Páginas de três, para passar por mais de uma.
        let more = rows.len() > 3;
        rows.truncate(3);
        Ok(json!({ "changes": rows.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(), "next": rows.last().map_or(since, |(seq, _)| *seq), "more": more }))
    }
}

const EXTENSION: &str = "dev.prancha.demo";

/// Um aparelho com a extensão do Prancha instalada e uma obra com três capítulos.
fn device() -> (tempfile::TempDir, Core, i64) {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    let id = {
        let conn = core.db();
        conn.execute(
            "INSERT INTO installed_extensions (id, repository_id, repository_name, public_key, key_fingerprint, name, version, entry, file_name, sha256, installed_at, updated_at)
             VALUES (?1, 'r', 'R', 'k', 'f', 'Demo', '1.0.0', '{\"runtime\":\"wasm-component\"}', 'e', 'h', 1, 1)",
            [EXTENSION],
        )
        .unwrap();
        // Entrar na conta é o que liga o envio: aqui, direto no banco.
        conn.execute("INSERT INTO sync_account (id, user_id, provider, secret, expires_at, signed_in_at) VALUES (1, 'u1', 'google', x'00', 0, 0)", []).unwrap();
        conn.execute("INSERT INTO online_series (extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (?1, 'fonte', 'obra-1', 'Obra', 1000, 1000)", [EXTENSION]).unwrap();
        conn.last_insert_rowid()
    };
    list_chapters(&core, id);
    (dir, core, id)
}

fn list_chapters(core: &Core, series_id: i64) {
    let chapters: Vec<SourceChapter> = (1..=3).map(|n| Chapter { id: format!("cap-{n}"), title: format!("Capítulo {n}"), number: Some(n.to_string()), published_at: None, order: n }.into()).collect();
    sources::store_chapters(&mut core.db(), series_id, &chapters).unwrap();
}

fn chapter(core: &Core, series_id: i64, remote: &str) -> i64 {
    core.db().query_row("SELECT id FROM online_chapters WHERE series_id = ?1 AND remote_id = ?2", params![series_id, remote], |r| r.get(0)).unwrap()
}

fn sync(core: &Core, cloud: &FakeCloud) -> Report {
    let mut conn = db::open(&core.paths.db).unwrap();
    run(core, cloud, &mut conn).unwrap()
}

fn series_of(core: &Core) -> Option<i64> {
    core.db().query_row("SELECT id FROM online_series WHERE remote_id = 'obra-1'", [], |r| r.get(0)).ok()
}

#[test]
fn as_chaves_sao_estaveis_e_portateis() {
    let key = series_key(EXTENSION, "fonte", "obra-1");
    assert_eq!(key.len(), 32);
    assert!(key.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert_eq!(key, series_key(EXTENSION, "fonte", "obra-1"));
    assert_ne!(key, series_key(EXTENSION, "fonte", "obra-2"));
    // O separador impede que "a" + "bc" e "ab" + "c" virem a mesma obra.
    assert_ne!(series_key("a", "bc", "d"), series_key("ab", "c", "d"));
    assert_ne!(chapter_key(&key, "cap-1"), chapter_key(&series_key(EXTENSION, "fonte", "obra-2"), "cap-1"));
}

#[test]
fn a_leitura_do_pc_continua_no_celular() {
    let cloud = FakeCloud::default();
    let (_a, pc, series) = device();
    let (first, second) = (chapter(&pc, series, "cap-1"), chapter(&pc, series, "cap-2"));
    {
        let mut conn = pc.db();
        sources::set_favorite(&conn, series, true).unwrap();
        crate::extensions::reading::complete(&mut conn, first).unwrap();
        sources::save_chapter_progress(&conn, second, 7, 20, 0.5).unwrap();
        let folder = crate::library::create_collection(&conn, "Lendo").unwrap();
        sources::add_series_to_collection(&mut conn, folder, &[series]).unwrap();
    }
    let sent = sync(&pc, &cloud);
    assert!(sent.pushed >= 4, "obra, capítulos, pasta e a obra na pasta: {sent:?}");

    // O celular não tinha nada: a obra aparece, e o estado entra assim que a lista de capítulos chega.
    let dir = tempfile::tempdir().unwrap();
    let phone = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    phone.db().execute("INSERT INTO sync_account (id, user_id, provider, secret, expires_at, signed_in_at) VALUES (1, 'u1', 'google', x'00', 0, 0)", []).unwrap();
    let got = sync(&phone, &cloud);
    assert!(got.applied);
    let id = series_of(&phone).expect("a obra veio da nuvem");
    let (favorite, title): (bool, String) = phone.db().query_row("SELECT favorite, title FROM online_series WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((favorite, title.as_str()), (true, "Obra"));
    let folders: Vec<String> = {
        let conn = phone.db();
        let mut s = conn.prepare("SELECT c.name FROM series_collections x JOIN collections c ON c.id = x.collection_id WHERE x.series_id = ?1").unwrap();
        s.query_map([id], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    };
    assert_eq!(folders, vec!["Lendo".to_string()]);
    assert_eq!(phone.db().query_row("SELECT value FROM settings WHERE key = 'plugins.online'", [], |r| r.get::<_, String>(0)).unwrap(), "true");

    list_chapters(&phone, id);
    let (one, two) = (chapter(&phone, id, "cap-1"), chapter(&phone, id, "cap-2"));
    let (completed, unread): (Option<i64>, bool) =
        phone.db().query_row("SELECT completed_at, manual_unread FROM online_chapters WHERE id = ?1", [one], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert!(completed.is_some() && !unread, "o capítulo 1 chegou lido");
    let position: (i64, i64) = phone.db().query_row("SELECT page_index, page_count FROM chapter_progress WHERE chapter_id = ?1", [two], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(position, (7, 20));
    let listed = sources::library_series(&phone.db()).unwrap();
    assert!(listed.iter().any(|s| s.id == id));

    // Aplicar o que veio da nuvem não volta para a fila de envio.
    let queued: i64 = phone.db().query_row("SELECT count(*) FROM sync_dirty", [], |r| r.get(0)).unwrap();
    assert_eq!(queued, 0);
}

#[test]
fn a_mudanca_mais_nova_vence_e_a_remocao_chega_ao_outro_aparelho() {
    let cloud = FakeCloud::default();
    let (_a, pc, series) = device();
    let (_b, phone, phone_series) = device();
    sources::set_favorite(&pc.db(), series, true).unwrap();
    sources::set_following(&pc.db(), series, true).unwrap();
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert!(phone.db().query_row("SELECT favorite FROM online_series WHERE id = ?1", [phone_series], |r| r.get::<_, bool>(0)).unwrap());

    // O celular desfaz o favorito depois: vale no PC.
    std::thread::sleep(Duration::from_millis(5));
    sources::set_favorite(&phone.db(), phone_series, false).unwrap();
    sync(&phone, &cloud);
    sync(&pc, &cloud);
    let (favorite, following): (bool, bool) = pc.db().query_row("SELECT favorite, following FROM online_series WHERE id = ?1", [series], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((favorite, following), (false, true), "cada campo com a própria data");

    // O PC tira a obra da biblioteca: some do celular também.
    std::thread::sleep(Duration::from_millis(5));
    sources::forget_series(&pc, series).unwrap();
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    let listed = sources::library_series(&phone.db()).unwrap();
    assert!(series_of(&phone).is_none_or(|id| !listed.iter().any(|s| s.id == id)));
    let gone = cloud.state.lock().unwrap().rows.get(&format!("series|{}", series_key(EXTENSION, "fonte", "obra-1"))).unwrap().1["removed"].clone();
    assert_eq!(gone, json!(true));
}

#[test]
fn uma_falha_no_envio_mantem_a_fila_e_o_erro() {
    let cloud = FakeCloud::default();
    let (_a, pc, series) = device();
    sync(&pc, &cloud);
    sources::set_favorite(&pc.db(), series, true).unwrap();
    struct PushFails<'a>(&'a FakeCloud);
    impl Remote for PushFails<'_> {
        fn push(&self, _: &Value, _: &[Value]) -> Result<Value, CallError> {
            Err(CallError::Api(crate::account::api::ApiError::Server(500)))
        }
        fn pull(&self, since: i64, limit: u32) -> Result<Value, CallError> {
            self.0.pull(since, limit)
        }
        fn history_push(&self, changes: &[Value]) -> Result<Value, CallError> {
            self.0.history_push(changes)
        }
        fn history_pull(&self, since: i64, limit: u32) -> Result<Value, CallError> {
            self.0.history_pull(since, limit)
        }
    }
    let mut conn = db::open(&pc.paths.db).unwrap();
    assert!(run(&pc, &PushFails(&cloud), &mut conn).is_err());
    let (queued, error): (i64, Option<String>) = conn.query_row("SELECT (SELECT count(*) FROM sync_dirty), last_error FROM sync_state", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(queued, 1);
    assert!(error.is_some());
    // Na próxima, sobe.
    sync(&pc, &cloud);
    let key = format!("series|{}", series_key(EXTENSION, "fonte", "obra-1"));
    assert_eq!(cloud.state.lock().unwrap().rows.get(&key).unwrap().1["favorite"], json!(true));
}

const MIHON: &str = "mihon.ext";

/// Um aparelho na conta, com uma extensão do Mihon.
fn mihon_device() -> (tempfile::TempDir, Core) {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    let conn = core.db();
    conn.execute(
        "INSERT INTO installed_extensions (id, repository_id, repository_name, public_key, key_fingerprint, name, version, entry, file_name, sha256, installed_at, updated_at)
         VALUES (?1, 'r', 'R', 'k', 'f', 'Mihon', '1.0.0', ?2, 'e', 'h', 1, 1)",
        params![MIHON, json!({ "runtime": crate::extensions::suwayomi::RUNTIME }).to_string()],
    )
    .unwrap();
    conn.execute("INSERT INTO sync_account (id, user_id, provider, secret, expires_at, signed_in_at) VALUES (1, 'u1', 'google', x'00', 0, 0)", []).unwrap();
    drop(conn);
    (dir, core)
}

/// Uma obra do Mihon, favorita, com três capítulos.
fn mihon_series(core: &Core, remote: &str, cover: &str, chapters: impl Fn(u32) -> String) -> i64 {
    let id = {
        let conn = core.db();
        conn.execute("INSERT INTO online_series (extension_id, source_id, remote_id, title, cover_url, created_at, updated_at) VALUES (?1, '123', ?2, 'Farol', ?3, 1000, 1000)", params![MIHON, remote, cover]).unwrap();
        let id = conn.last_insert_rowid();
        sources::set_favorite(&conn, id, true).unwrap();
        id
    };
    mihon_chapters(core, id, chapters);
    id
}

fn mihon_chapters(core: &Core, id: i64, remote: impl Fn(u32) -> String) {
    let chapters: Vec<SourceChapter> = (1..=3).map(|n| Chapter { id: remote(n), title: format!("Capítulo {n}"), number: Some(n.to_string()), published_at: None, order: n }.into()).collect();
    sources::store_chapters(&mut core.db(), id, &chapters).unwrap();
}

fn address_of(n: u32) -> String {
    format!("123:/obra/farol/{n}")
}

fn read(core: &Core, series: i64, remote: &str) {
    let id = chapter(core, series, remote);
    crate::extensions::reading::complete(&mut core.db(), id).unwrap();
}

fn is_read(core: &Core, chapter: i64) -> bool {
    core.db().query_row("SELECT completed_at IS NOT NULL AND NOT manual_unread FROM online_chapters WHERE id = ?1", [chapter], |r| r.get(0)).unwrap()
}

#[test]
fn obras_do_mihon_sobem_pelo_endereco_e_nunca_pelo_numero() {
    let cloud = FakeCloud::default();
    let (_a, pc) = mihon_device();
    mihon_series(&pc, "45", "/api/v1/manga/45/thumbnail", |n| format!("{}", 450 + n));
    sync(&pc, &cloud);
    assert!(cloud.state.lock().unwrap().rows.keys().all(|key| !key.starts_with("series|")), "o número só vale no PC");

    let farol = mihon_series(&pc, "123:/obra/farol", "123:obra /obra/farol", address_of);
    read(&pc, farol, &address_of(1));
    sync(&pc, &cloud);
    let key = series_key(MIHON, "123", "123:/obra/farol");
    let sent = cloud.state.lock().unwrap().rows.get(&format!("series|{key}")).unwrap().1.clone();
    assert_eq!((&sent["title"], &sent["cover_url"]), (&json!("Farol"), &Value::Null), "a capa do PC não serve em outro aparelho");

    // O celular lê o segundo capítulo, e o PC recebe.
    let (_b, phone) = mihon_device();
    sync(&phone, &cloud);
    let on_phone: i64 = phone.db().query_row("SELECT id FROM online_series WHERE remote_id = '123:/obra/farol' AND favorite = 1", [], |r| r.get(0)).unwrap();
    let waiting: Vec<(i64, bool)> = apply::incomplete_series(&phone.db()).unwrap().into_iter().map(|w| (w.id, w.bridged)).collect();
    assert_eq!(waiting, [(on_phone, true)]);
    mihon_chapters(&phone, on_phone, address_of);
    assert!(is_read(&phone, chapter(&phone, on_phone, &address_of(1))));
    phone.db().execute("UPDATE online_series SET cover_url = '123:capa https://site/c.jpg', updated_at = ?2 WHERE id = ?1", params![on_phone, now_ms() + 10]).unwrap();
    read(&phone, on_phone, &address_of(2));
    sync(&phone, &cloud);
    sync(&pc, &cloud);
    assert!(is_read(&pc, chapter(&pc, farol, &address_of(2))));

    // O PC muda a obra depois: a capa que o celular mandou continua na nuvem.
    let in_cloud = || cloud.state.lock().unwrap().rows.get(&format!("series|{key}")).unwrap().1.clone();
    assert_eq!(in_cloud()["cover_url"], json!("123:capa https://site/c.jpg"));
    pc.db().execute("UPDATE online_series SET title = 'Farol de Papel', updated_at = ?2 WHERE id = ?1", params![farol, now_ms() + 20]).unwrap();
    sources::set_following(&pc.db(), farol, true).unwrap();
    sync(&pc, &cloud);
    let row = in_cloud();
    assert_eq!((&row["title"], &row["cover_url"]), (&json!("Farol de Papel"), &json!("123:capa https://site/c.jpg")));
}

#[test]
fn a_capa_que_um_aparelho_descobre_chega_aos_outros_e_nao_se_perde() {
    const COVER: &str = "123:capa https://site/c.jpg";
    let cloud = FakeCloud::default();
    let (_a, pc) = mihon_device();
    mihon_series(&pc, "123:/obra/farol", "123:obra /obra/farol", address_of);
    sync(&pc, &cloud);

    // Os dois celulares recebem a obra sem capa, que o PC não sabe mandar, e ela espera pela fonte mesmo sem leitura.
    let (_b, phone) = mihon_device();
    let (_c, tablet) = mihon_device();
    let cover = |core: &Core| core.db().query_row("SELECT cover_url FROM online_series", [], |r| r.get::<_, Option<String>>(0)).unwrap();
    for device in [&phone, &tablet] {
        sync(device, &cloud);
        assert_eq!(cover(device), None);
        assert_eq!(apply::incomplete_series(&device.db()).unwrap().len(), 1);
    }

    phone.db().execute("UPDATE online_series SET cover_url = ?1, updated_at = ?2", params![COVER, now_ms() + 10]).unwrap();
    phone.db().execute("INSERT INTO sync_dirty (kind, ref) SELECT 'series', id FROM online_series", []).unwrap();
    assert!(apply::incomplete_series(&phone.db()).unwrap().is_empty());
    sync(&phone, &cloud);
    let in_cloud = || cloud.state.lock().unwrap().rows.values().find(|(_, row)| row["t"] == json!("series")).unwrap().1["cover_url"].clone();
    assert_eq!(in_cloud(), json!(COVER));

    // O tablet muda a obra sem ainda ter a capa: a da nuvem fica, e chega a ele no mesmo ciclo.
    tablet.db().execute("UPDATE online_series SET updated_at = ?1, following = 1", [now_ms() + 20]).unwrap();
    assert!(sync(&tablet, &cloud).applied);
    assert_eq!((in_cloud(), cover(&tablet)), (json!(COVER), Some(COVER.to_string())));
    sync(&pc, &cloud);
    assert_eq!(cover(&pc).as_deref(), Some("123:obra /obra/farol"), "a capa que o PC já tinha fica");
}

#[test]
fn o_repositorio_e_a_extensao_do_mihon_chegam_ao_outro_aparelho() {
    const STORE: &str = "https://exemplo.com/index.pb";
    let cloud = FakeCloud::default();
    let (_a, pc) = mihon_device();
    pc.db().execute("INSERT INTO source_repositories (id, url, name, index_url, public_key, key_fingerprint, added_at) VALUES ('r', ?1, 'Loja', ?1, 'k', 'f', 1)", [STORE]).unwrap();
    sync(&pc, &cloud);

    let dir = tempfile::tempdir().unwrap();
    let phone = Core::init(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
    phone.db().execute("INSERT INTO sync_account (id, user_id, provider, secret, expires_at, signed_in_at) VALUES (1, 'u1', 'google', x'00', 0, 0)", []).unwrap();
    sync(&phone, &cloud);
    let repositories: Vec<_> = apply::missing_repositories(&phone.db()).unwrap().into_iter().map(|r| (r.url, r.fingerprint, r.enabled)).collect();
    assert_eq!(repositories, [(STORE.to_string(), "f".to_string(), true)]);
    assert!(apply::missing_extensions(&phone.db()).unwrap().is_empty(), "a extensão espera pelo repositório");

    // O repositório entra com o endereço antigo da mesma loja: a chave diz que é ele.
    {
        let conn = phone.db();
        conn.execute("INSERT INTO source_repositories (id, url, name, index_url, public_key, key_fingerprint, added_at) VALUES ('aqui', 'https://exemplo.com/repo.json', 'Loja', ?1, 'k', 'f', 1)", [STORE]).unwrap();
        conn.execute("INSERT INTO repository_extensions (repository_id, extension_id, name, version, entry) VALUES ('aqui', ?1, 'Mihon', '1.0.0', '{}')", [MIHON]).unwrap();
    }
    let extensions: Vec<_> = apply::missing_extensions(&phone.db()).unwrap().into_iter().map(|e| (e.id, e.repository_id, e.bridged, e.enabled)).collect();
    assert_eq!(extensions, [(MIHON.to_string(), "aqui".to_string(), true, true)]);
    assert!(apply::missing_repositories(&pc.db()).unwrap().is_empty() && apply::missing_extensions(&pc.db()).unwrap().is_empty());
}

#[test]
fn a_espera_de_uma_fonte_dobra_ate_o_limite() {
    let sync = Sync::default();
    assert!(!sync.is_resting("obra:1"));
    let wait = || sync.resting.lock().unwrap()["obra:1"].1;
    sync.rest("obra:1".into());
    assert!(sync.is_resting("obra:1") && !sync.is_resting("obra:2"));
    assert_eq!(wait(), SOURCE_REST);
    sync.rest("obra:1".into());
    assert_eq!(wait(), SOURCE_REST * 2);
    for _ in 0..10 {
        sync.rest("obra:1".into());
    }
    assert_eq!(wait(), MAX_SOURCE_REST);
}

#[test]
fn a_obra_com_o_numero_antigo_espera_a_troca_em_vez_de_aparecer_em_dobro() {
    let cloud = FakeCloud::default();
    let (_a, phone) = mihon_device();
    let on_phone = mihon_series(&phone, "123:/obra/farol", "123:capa https://site/c.jpg", address_of);
    read(&phone, on_phone, &address_of(1));
    sync(&phone, &cloud);

    let (_b, pc) = mihon_device();
    let farol = mihon_series(&pc, "45", "/api/v1/manga/45/thumbnail", |n| format!("{}", 450 + n));
    let read_here = chapter(&pc, farol, "452");
    crate::extensions::reading::complete(&mut pc.db(), read_here).unwrap();
    sync(&pc, &cloud);
    let count = |core: &Core| core.db().query_row("SELECT count(*) FROM online_series", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count(&pc), 1, "a obra da nuvem espera no espelho");

    // A troca, como identity::rebind faz, e o que a nuvem sabia entra.
    {
        let conn = pc.db();
        quietly(&conn, || {
            conn.execute("UPDATE online_series SET remote_id = '123:/obra/farol' WHERE id = ?1", [farol])?;
            for n in 1..=3 {
                conn.execute("UPDATE online_chapters SET remote_id = ?3 WHERE series_id = ?1 AND remote_id = ?2", params![farol, format!("{}", 450 + n), address_of(n)])?;
            }
            Ok(conn.execute("INSERT INTO sync_dirty (kind, ref) VALUES ('series', ?1) ON CONFLICT DO NOTHING", [farol])?)
        })
        .unwrap();
    }
    series_identified(&pc, &mut pc.db()).unwrap();
    assert!(is_read(&pc, chapter(&pc, farol, &address_of(1))) && is_read(&pc, read_here));
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert!(is_read(&phone, chapter(&phone, on_phone, &address_of(2))), "o que foi lido no PC antes da troca chega ao celular");
    assert_eq!((count(&pc), count(&phone)), (1, 1));
}

#[test]
fn lotes_respeitam_os_limites_da_nuvem() {
    let changes: Vec<Value> = (0..1200).map(|i| json!({ "t": "collection", "id": format!("{i}"), "name": "x".repeat(100) })).collect();
    let batches = push::batches(changes);
    assert_eq!(batches.iter().map(Vec::len).sum::<usize>(), 1200);
    assert!(batches.iter().all(|b| b.len() <= MAX_BATCH && serde_json::to_string(b).unwrap().len() <= MAX_BATCH_BYTES + 2));
    assert_eq!(batches[0][0]["id"], json!("0"), "a ordem fica");
}

// ---------------------------------------------------------------------------
// Histórico de leitura: uma conta, um Recap
// ---------------------------------------------------------------------------

const DAY: i64 = 86_400_000;

fn log(core: &Core, uid: &str, target: crate::bookmarks::Target, started_at: i64, minutes: i64) {
    let entry = crate::reading_log::Entry {
        uid: uid.into(),
        target,
        started_at,
        ended_at: started_at + minutes * 60_000,
        active_ms: minutes * 60_000,
        pages: 9,
        page_count: 20,
        finished: true,
        mode: Some("webtoon".into()),
        utc_offset: -180,
    };
    crate::reading_log::record(&mut core.db(), &entry).unwrap();
}

/// O que o Recap lê, sem os números internos de cada banco.
fn recap(core: &Core) -> Vec<(String, String, i64, Option<i64>, bool)> {
    let history = crate::recap::history(&core.db()).unwrap();
    history.readings.iter().map(|r| (history.works[r.0].title.clone(), history.items[r.1].title.clone(), r.2, r.4, r.6)).collect()
}

fn add_comic(core: &Core) -> i64 {
    core.db()
        .execute("INSERT INTO comics (path, file_name, format, fingerprint, title, added_at, updated_at) VALUES ('/a.pdf', 'a.pdf', 'pdf', 'digital', 'HQ do PC', 1, 1)", [])
        .unwrap();
    core.db().query_row("SELECT id FROM comics WHERE fingerprint = 'digital'", [], |r| r.get(0)).unwrap()
}

#[test]
fn o_recap_fica_igual_nos_dois_aparelhos_e_nada_conta_duas_vezes() {
    use crate::bookmarks::Target;
    let cloud = FakeCloud::default();
    let (_a, pc, pc_series) = device();
    let (_b, phone, phone_series) = device();
    let start = now_ms() - 30 * DAY;
    log(&pc, "pc-1", Target::Chapter { id: chapter(&pc, pc_series, "cap-1") }, start, 10);
    log(&pc, "pc-2", Target::Comic { id: add_comic(&pc) }, start + DAY, 20);
    // O mesmo capítulo relido no celular é outra leitura do mesmo item.
    log(&phone, "cel-1", Target::Chapter { id: chapter(&phone, phone_series, "cap-1") }, start + 2 * DAY, 5);
    log(&phone, "cel-2", Target::Chapter { id: chapter(&phone, phone_series, "cap-2") }, start + 3 * DAY, 7);
    for _ in 0..3 {
        sync(&pc, &cloud);
        sync(&phone, &cloud);
    }
    assert_eq!(recap(&pc).len(), 4);
    assert_eq!(recap(&pc), recap(&phone));
    let history = crate::recap::history(&phone.db()).unwrap();
    assert_eq!((history.works.len(), history.items.len()), (2, 3), "a mesma obra e o mesmo capítulo são um só");

    // A leitura aberta cresce depois de ter subido: os dois veem o valor novo, na mesma linha.
    log(&pc, "pc-1", Target::Chapter { id: chapter(&pc, pc_series, "cap-1") }, start, 15);
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert_eq!(recap(&phone)[0].3, Some(15 * 60_000));
    assert_eq!(recap(&pc), recap(&phone));
}

#[test]
fn apagar_o_historico_apaga_nos_dois_e_o_antigo_nao_volta() {
    use crate::bookmarks::Target;
    let cloud = FakeCloud::default();
    let (_a, pc, pc_series) = device();
    let (_b, phone, phone_series) = device();
    let start = now_ms() - 30 * DAY;
    log(&pc, "pc-1", Target::Chapter { id: chapter(&pc, pc_series, "cap-1") }, start, 10);
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert_eq!(recap(&phone).len(), 1);
    // O celular leu sem internet, antes de o PC apagar.
    log(&phone, "cel-1", Target::Chapter { id: chapter(&phone, phone_series, "cap-2") }, start + DAY, 10);
    crate::reading_log::clear(&mut pc.db()).unwrap();
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    sync(&pc, &cloud);
    assert!(recap(&pc).is_empty() && recap(&phone).is_empty(), "{:?} {:?}", recap(&pc), recap(&phone));
    log(&phone, "cel-2", Target::Chapter { id: chapter(&phone, phone_series, "cap-3") }, now_ms() + 1, 1);
    sync(&phone, &cloud);
    sync(&pc, &cloud);
    assert_eq!(recap(&pc).len(), 1);
}

#[test]
fn a_leitura_que_chega_antes_da_ficha_da_obra_espera_por_ela() {
    use crate::bookmarks::Target;
    let cloud = FakeCloud::default();
    let (_a, pc, pc_series) = device();
    let (_b, phone, _) = device();
    for n in 1..=3 {
        log(&pc, &format!("pc-{n}"), Target::Chapter { id: chapter(&pc, pc_series, &format!("cap-{n}")) }, now_ms() - n * DAY, 10);
    }
    log(&pc, "hq", Target::Comic { id: add_comic(&pc) }, now_ms() - 9 * DAY, 10);
    sync(&pc, &cloud);
    {
        // As fichas mudaram depois das leituras: na nuvem, passam para o fim da fila.
        let mut state = cloud.state.lock().unwrap();
        let works: Vec<String> = state.history.keys().filter(|k| k.starts_with("work")).cloned().collect();
        for key in works {
            state.seq += 1;
            let seq = state.seq;
            state.history.get_mut(&key).unwrap().0 = seq;
        }
    }
    sync(&phone, &cloud);
    assert_eq!(recap(&pc), recap(&phone));
    assert_eq!(phone.db().query_row("SELECT count(*) FROM sync_history_waiting", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn desligado_ou_sem_o_historico_na_nuvem_o_recap_e_so_do_aparelho() {
    use crate::bookmarks::Target;
    let cloud = FakeCloud::default();
    cloud.state.lock().unwrap().without_history = true;
    let (_a, pc, pc_series) = device();
    let (_b, phone, _) = device();
    sources::set_favorite(&pc.db(), pc_series, true).unwrap();
    log(&pc, "pc-1", Target::Chapter { id: chapter(&pc, pc_series, "cap-1") }, now_ms() - DAY, 10);
    assert!(sync(&pc, &cloud).pushed > 0, "o resto da sincronização continua");
    assert_eq!(pc.db().query_row("SELECT last_error FROM sync_state", [], |r| r.get::<_, Option<String>>(0)).unwrap(), None);

    // A nuvem ganhou o histórico: o que esperava sobe. No celular ele está desligado.
    cloud.state.lock().unwrap().without_history = false;
    crate::library::set_setting(&phone.db(), "sync.history", &json!(false)).unwrap();
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert!(recap(&phone).is_empty());
    crate::library::set_setting(&phone.db(), "sync.history", &json!(true)).unwrap();
    sync(&phone, &cloud);
    assert_eq!(recap(&phone), recap(&pc));

    // Apagar com ele desligado é só deste aparelho.
    crate::library::set_setting(&phone.db(), "sync.history", &json!(false)).unwrap();
    crate::reading_log::clear(&mut phone.db()).unwrap();
    sync(&phone, &cloud);
    sync(&pc, &cloud);
    assert_eq!((recap(&phone).len(), recap(&pc).len()), (0, 1));
}

#[test]
fn trocar_de_fonte_num_aparelho_junta_o_historico_no_outro() {
    use crate::bookmarks::Target;
    let cloud = FakeCloud::default();
    let (_a, pc, pc_series) = device();
    let (_b, phone, _) = device();
    log(&pc, "pc-1", Target::Chapter { id: chapter(&pc, pc_series, "cap-1") }, now_ms() - DAY, 10);
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    {
        let conn = pc.db();
        conn.execute("INSERT INTO online_series (extension_id, source_id, remote_id, title, created_at, updated_at) VALUES (?1, 'outra', 'obra-x', 'Obra nova', 1000, 1000)", [EXTENSION]).unwrap();
        let new = conn.last_insert_rowid();
        crate::reading_log::carry(&conn, pc_series, new).unwrap();
    }
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert_eq!(recap(&phone)[0].0, "Obra nova");
    assert_eq!(recap(&phone), recap(&pc));
    assert_eq!(phone.db().query_row("SELECT count(*) FROM reading_works", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn apagar_uma_obra_nao_tira_as_fichas_de_um_envio_grande() {
    use crate::bookmarks::Target;
    let cloud = FakeCloud::default();
    let (_a, pc, series) = device();
    let (_b, phone, _) = device();
    sync(&phone, &cloud);
    let cap = chapter(&pc, series, "cap-1");
    for n in 0..520 {
        log(&pc, &format!("pc-{n}"), Target::Chapter { id: cap }, now_ms() - DAY - n * 60_000, 1);
    }
    log(&pc, "hq", Target::Comic { id: add_comic(&pc) }, now_ms() - DAY, 10);
    super::history_gone(&pc.db(), Some("[\"coleção\",\"outra\"]")).unwrap();
    sync(&pc, &cloud);
    sync(&phone, &cloud);
    assert_eq!(recap(&phone).len(), 521);
    assert_eq!(recap(&phone), recap(&pc));
}
