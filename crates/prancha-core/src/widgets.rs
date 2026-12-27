//! Os widgets da tela inicial do Android. O núcleo grava em `widgets/estado.json` o que eles mostram, e o Kotlin
//! (apps/android/…/Widgets.kt) desenha a partir dele, sem abrir o banco a cada desenho.
//!
//! - Nada aqui vai à internet nem muda o banco, a não ser [`follow`], o botão de adicionar do widget Recomendado: com o app
//!   fechado, só o que já está no aparelho aparece.
//! - "Quadro" mostra a página onde a leitura parou. Ela sai do arquivo ou do cache de páginas, com os quadros que a Leitura
//!   Guiada encontra; sem a página no aparelho, o widget usa a capa.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::core::AppPaths;
use crate::covers;
use crate::db;
use crate::error::AppResult;
use crate::extensions::chapter_feed::{self, FeedQuery, FeedState};
use crate::extensions::page_cache::PageCache;
use crate::extensions::sources::{self, LibrarySeries};
use crate::extensions::suggestions;
use crate::guided;
use crate::library::{self, ComicSummary, LibraryQuery};
use crate::pages::PageService;

const FOLDER: &str = "widgets";
const FILE: &str = "estado.json";
/// O maior widget mostra oito obras.
const READING: usize = 8;
const SHELF: usize = 12;
const NEWS: usize = 8;
const SUGGESTIONS: usize = 12;
/// Obras entre as quais o Sorteio escolhe.
const DRAW: usize = 200;
/// O mês inteiro, com folga para o fuso.
const DAYS_MS: i64 = 33 * 24 * 60 * 60 * 1000;
const HOUR_MS: i64 = 60 * 60 * 1000;
/// Largura da página do widget Quadro, e quantas larguras de altura ela mostra no máximo (as tiras são muito longas).
const PANEL_WIDTH: u32 = 1080;
const PANEL_MAX_ASPECT: f32 = 1.8;

/// Uma obra num widget.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Work {
    /// A página da obra no app: `series:9` ou `comic:3`.
    pub work: String,
    /// Onde a leitura continua: `chapter:12` ou `read:3`.
    pub resume: String,
    pub title: String,
    /// "Cap. 11", "#3", "Vol. 2". Vazio quando a obra não tem número: o título basta.
    pub label: String,
    /// Página em que parou, a partir de 1, e o total. Zero quando não há.
    pub page: i64,
    pub pages: i64,
    /// Quanto da obra inteira foi lido, de 0 a 1.
    pub read: f64,
    /// Capítulos novos.
    pub fresh: i64,
    pub cover: Option<PathBuf>,
}

/// Uma obra com capítulos novos, do mais recente para o mais antigo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct News {
    #[serde(flatten)]
    pub work: Work,
    pub seen_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pick {
    pub id: i64,
    pub title: String,
    pub genres: Vec<String>,
    pub cover: Option<PathBuf>,
}

/// Uma leitura: o Kotlin junta por dia, no fuso do aparelho.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moment {
    pub at: i64,
    pub cover: Option<PathBuf>,
}

/// A página onde a leitura mais recente parou.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    /// O capítulo e a página: enquanto não mudam, a imagem gravada serve.
    pub key: String,
    pub file: PathBuf,
    /// Os quadros da página, `[x, y, largura, altura]` de 0 a 1.
    pub panels: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    /// O tema do app: `dark`, `light` ou `system`.
    pub theme: String,
    pub reading: Vec<Work>,
    pub news: Vec<News>,
    /// Quantas obras têm capítulos novos. A lista `news` para em oito.
    pub news_total: usize,
    pub shelf: Vec<Work>,
    pub draw: Vec<Work>,
    pub suggestions: Vec<Pick>,
    pub moments: Vec<Moment>,
    pub panel: Option<Panel>,
}

pub fn folder(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join(FOLDER)
}

/// O que os widgets mostram agora. Vazio antes da primeira gravação.
pub fn read(paths: &AppPaths) -> Snapshot {
    std::fs::read(folder(paths).join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Refaz o que os widgets mostram, a partir do banco em `data_dir`. Devolve as obras das fontes que aparecem sem capa neste
/// aparelho, para quem tem o app aberto buscar. Sem banco, ou com um que o app ainda vai migrar, não muda nada.
pub fn refresh(data_dir: &Path) -> AppResult<Vec<i64>> {
    let paths = AppPaths::new(data_dir.to_path_buf())?;
    let Some(conn) = db::open_current(&paths.db)? else { return Ok(Vec::new()) };
    let snapshot = build(&conn, &paths, read(&paths).panel, db::now_ms())?;
    write(&paths, &snapshot)?;
    Ok(without_cover(&snapshot))
}

/// O botão de adicionar do widget Recomendado: a obra passa a ser acompanhada, como em "Acompanhar" na página dela.
pub fn follow(data_dir: &Path, id: i64) -> AppResult<bool> {
    let paths = AppPaths::new(data_dir.to_path_buf())?;
    let Some(conn) = db::open_current(&paths.db)? else { return Ok(false) };
    sources::set_following(&conn, id, true)?;
    Ok(true)
}

fn write(paths: &AppPaths, snapshot: &Snapshot) -> AppResult<()> {
    let folder = folder(paths);
    std::fs::create_dir_all(&folder)?;
    // Um widget pode ler no meio da gravação: a troca é de uma vez.
    let temporary = folder.join(format!("{FILE}.tmp"));
    std::fs::write(&temporary, serde_json::to_vec(snapshot).map_err(std::io::Error::from)?)?;
    std::fs::rename(&temporary, folder.join(FILE))?;
    // As páginas de leituras anteriores.
    let current = snapshot.panel.as_ref().map(|panel| panel.file.clone());
    for entry in std::fs::read_dir(&folder)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "jpg") && Some(&path) != current.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

fn without_cover(snapshot: &Snapshot) -> Vec<i64> {
    let works = snapshot.reading.iter().chain(snapshot.news.iter().map(|news| &news.work)).chain(&snapshot.shelf);
    let works = works.filter(|work| work.cover.is_none()).filter_map(|work| work.work.strip_prefix("series:")?.parse().ok());
    let picks = snapshot.suggestions.iter().filter(|pick| pick.cover.is_none()).map(|pick| pick.id);
    let mut seen = HashSet::new();
    works.chain(picks).filter(|id| seen.insert(*id)).collect()
}

fn build(conn: &Connection, paths: &AppPaths, previous: Option<Panel>, now: i64) -> AppResult<Snapshot> {
    let online = sources::online_enabled(conn);
    let comics: Vec<ComicSummary> = library::list_comics(conn, &LibraryQuery::default())?.into_iter().filter(|comic| !comic.missing).collect();
    let series = if online { sources::library_series(conn)? } else { Vec::new() };
    let covers = Covers::load(conn, paths)?;

    // As mesmas obras, na mesma ordem, do "Continuar lendo" do Início (domain/library-items.ts).
    let mut items: Vec<(i64, i64, bool, Work)> = Vec::new();
    for comic in &comics {
        let recency = comic.progress.as_ref().map(|progress| progress.updated_at).or(comic.last_opened_at).unwrap_or(0);
        items.push((recency, comic.added_at, comic.status == "reading", comic_work(comic, &covers)));
    }
    for one in &series {
        items.push((one.last_opened_at.unwrap_or(0), one.added_at, one.reading.read_status == "reading", series_work(conn, one, &covers)?));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then_with(|| a.3.title.cmp(&b.3.title)));

    let reading: Vec<Work> = items.iter().filter(|item| item.2).take(READING).map(|item| item.3.clone()).collect();
    let shelf = items.iter().take(SHELF).map(|item| item.3.clone()).collect();
    let mut draw: Vec<&Work> = items.iter().filter(|item| item.3.read < 1.0).map(|item| &item.3).collect();
    if draw.is_empty() {
        draw = items.iter().map(|item| &item.3).collect();
    }
    // De uma estante enorme, uma amostra espalhada por ela.
    let step = draw.len().div_ceil(DRAW).max(1);
    let draw = draw.into_iter().step_by(step).cloned().collect();

    let (news, news_total) = if online { news(conn, &series, &covers)? } else { (Vec::new(), 0) };
    let suggestions = suggestions::last_shelf(conn, &paths.data_dir)?
        .into_iter()
        .take(SUGGESTIONS)
        .map(|item| Pick { id: item.series.id, cover: covers.series(item.series.id), title: item.series.title, genres: item.series.genres })
        .collect();
    let panel = reading.first().and_then(|work| panel(conn, paths, work, previous));
    let theme = library::get_setting(conn, "appearance.theme")?.and_then(|value| value.as_str().map(String::from)).unwrap_or_else(|| "dark".into());
    Ok(Snapshot { theme, reading, news, news_total, shelf, draw, suggestions, moments: moments(conn, &comics, &covers, now, online)?, panel })
}

/// As miniaturas que já estão neste aparelho.
struct Covers<'a> {
    paths: &'a AppPaths,
    comics: HashMap<i64, String>,
}

impl<'a> Covers<'a> {
    fn load(conn: &Connection, paths: &'a AppPaths) -> AppResult<Self> {
        let mut statement = conn.prepare("SELECT id, cover_file FROM comics WHERE cover_file IS NOT NULL AND cover_file <> ''")?;
        let comics = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(Covers { paths, comics })
    }

    fn comic(&self, id: i64) -> Option<PathBuf> {
        Some(self.paths.covers.join(self.comics.get(&id)?)).filter(|path| path.is_file())
    }

    fn series(&self, id: i64) -> Option<PathBuf> {
        Some(sources::cover_file(self.paths, id)).filter(|path| path.is_file())
    }
}

fn comic_work(comic: &ComicSummary, covers: &Covers) -> Work {
    let (page, pages) = comic.progress.as_ref().map_or((0, 0), |progress| (progress.page_index + 1, if progress.page_count > 0 { progress.page_count } else { comic.page_count.unwrap_or(0) }));
    let read = match comic.status.as_str() {
        "completed" => 1.0,
        "reading" if pages > 0 => (page as f64 / pages as f64).clamp(0.0, 1.0),
        _ => 0.0,
    };
    let label = match (&comic.issue_number, &comic.volume) {
        (Some(number), _) => format!("#{number}"),
        (None, Some(volume)) => format!("Vol. {volume}"),
        (None, None) => String::new(),
    };
    Work { work: format!("comic:{}", comic.id), resume: format!("read:{}", comic.id), title: comic.title.clone(), label, page, pages, read, fresh: 0, cover: covers.comic(comic.id) }
}

/// "Cap. 11", ou o nome do capítulo quando a fonte não diz o número.
fn chapter_label(number: Option<&str>, title: &str) -> String {
    number.map_or_else(|| title.to_string(), |number| format!("Cap. {number}"))
}

fn series_work(conn: &Connection, series: &LibrarySeries, covers: &Covers) -> AppResult<Work> {
    let id = series.id;
    let mut work = Work { work: format!("series:{id}"), resume: format!("series:{id}"), title: series.title.clone(), fresh: series.new_count, cover: covers.series(id), ..Default::default() };
    if series.reading.read_status == "completed" {
        work.read = 1.0;
    } else if series.reading.chapter_count > 0 {
        work.read = series.reading.chapters_read as f64 / series.reading.chapter_count as f64;
    }
    if let Some(resume) = &series.reading.resume {
        let number: Option<String> = conn.query_row("SELECT number FROM online_chapters WHERE id = ?1", [resume.chapter_id], |r| r.get(0)).optional()?.flatten();
        work.resume = format!("chapter:{}", resume.chapter_id);
        work.label = chapter_label(number.as_deref(), &resume.title);
        if let Some(progress) = &resume.progress {
            (work.page, work.pages) = (progress.page_index + 1, progress.page_count);
        }
    }
    Ok(work)
}

/// As obras com capítulos novos, uma vez cada, com o capítulo mais recente. São as que o app marca com "Novo": abrir ou
/// marcar como lido tira daqui também.
fn news(conn: &Connection, series: &[LibrarySeries], covers: &Covers) -> AppResult<(Vec<News>, usize)> {
    let total = series.iter().filter(|one| one.new_count > 0).count();
    let mut news: Vec<News> = Vec::new();
    let mut before = None;
    while news.len() < total.min(NEWS) {
        let page = chapter_feed::feed(conn, &FeedQuery { state: FeedState::Unread, before, limit: Some(200) })?;
        for item in page.items.iter().filter(|item| item.chapter.is_new) {
            let known = format!("series:{}", item.series_id);
            if news.len() >= NEWS || news.iter().any(|one| one.work.work == known) {
                continue;
            }
            let fresh = series.iter().find(|one| one.id == item.series_id).map_or(1, |one| one.new_count);
            news.push(News {
                work: Work {
                    resume: known.clone(),
                    work: known,
                    title: item.series_title.clone(),
                    label: chapter_label(item.chapter.number.as_deref(), &item.chapter.title),
                    fresh,
                    cover: covers.series(item.series_id),
                    ..Default::default()
                },
                seen_at: item.seen_at,
            });
        }
        before = page.next_cursor;
        if before.is_none() {
            break;
        }
    }
    Ok((news, total))
}

/// Quando houve leitura no último mês, e de quê. Das obras das fontes há o registro de cada sessão; de um arquivo, só o da
/// última vez.
fn moments(conn: &Connection, comics: &[ComicSummary], covers: &Covers, now: i64, online: bool) -> AppResult<Vec<Moment>> {
    let since = now - DAYS_MS;
    let mut moments: Vec<Moment> = Vec::new();
    if online {
        let mut statement = conn.prepare(
            "SELECT c.series_id, max(s.last_activity_at) FROM reading_sessions s JOIN online_chapters c ON c.id = s.chapter_id
             WHERE s.last_activity_at >= ?1 GROUP BY c.series_id, s.last_activity_at / ?2",
        )?;
        for row in statement.query_map([since, HOUR_MS], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))? {
            let (series, at) = row?;
            moments.push(Moment { at, cover: covers.series(series) });
        }
    }
    for comic in comics {
        let at = comic.progress.as_ref().map(|progress| progress.updated_at).unwrap_or(0);
        if at >= since {
            moments.push(Moment { at, cover: covers.comic(comic.id) });
        }
    }
    moments.sort_by_key(|moment| moment.at);
    Ok(moments)
}

/// Onde a leitura está dentro da página: numa tira, só a parte que estava na tela interessa.
fn scroll_ratio(conn: &Connection, table: &str, column: &str, id: i64) -> f32 {
    conn.query_row(&format!("SELECT scroll_ratio FROM {table} WHERE {column} = ?1"), [id], |r| r.get::<_, f64>(0)).unwrap_or(0.0) as f32
}

fn panel(conn: &Connection, paths: &AppPaths, work: &Work, previous: Option<Panel>) -> Option<Panel> {
    if work.page < 1 {
        return None;
    }
    let key = format!("{}/{}", work.resume, work.page);
    if let Some(previous) = previous.filter(|panel| panel.key == key && panel.file.is_file()) {
        return Some(previous);
    }
    let index = usize::try_from(work.page - 1).ok()?;
    let pages = PageService::new(paths.pages_cache.clone());
    let (kind, id) = work.resume.split_once(':')?;
    let id: i64 = id.parse().ok()?;
    let (bytes, ratio) = match kind {
        "chapter" => (sources::kept_page(conn, &pages, &PageCache::new(paths.online_cache.clone()), id, index).ok()??, scroll_ratio(conn, "chapter_progress", "chapter_id", id)),
        "read" => (pages.read_page(&library::file_info(conn, id).ok()?, index).ok()?.0, scroll_ratio(conn, "reading_progress", "comic_id", id)),
        _ => return None,
    };
    let image = covers::decode_limited(&bytes).ok()?;
    let window = ((image.width() as f32 * PANEL_MAX_ASPECT) as u32).clamp(1, image.height());
    let top = ((image.height() - window) as f32 * ratio.clamp(0.0, 1.0)) as u32;
    let mut image = image.crop_imm(0, top, image.width(), window);
    if image.width() > PANEL_WIDTH {
        let height = (u64::from(image.height()) * u64::from(PANEL_WIDTH) / u64::from(image.width())).max(1) as u32;
        image = image.resize_exact(PANEL_WIDTH, height, image::imageops::FilterType::Triangle);
    }
    let panels = guided::panels(&image).into_iter().map(|rect| [rect.x, rect.y, rect.w, rect.h]).collect();
    let folder = folder(paths);
    std::fs::create_dir_all(&folder).ok()?;
    // Um nome por página: o widget que ainda mostra a anterior não lê uma imagem pela metade.
    let file = folder.join(format!("quadro-{}.jpg", key.replace([':', '/'], "-")));
    let mut out = std::io::BufWriter::new(std::fs::File::create(&file).ok()?);
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
    image::DynamicImage::ImageRgb8(image.to_rgb8()).write_with_encoder(encoder).ok()?;
    Some(Panel { key, file, panels })
}
