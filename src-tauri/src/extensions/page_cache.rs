//! Cache em disco das páginas lidas online (M07).
//!
//! `cache/online/<obra>/<capítulo>/<índice>.<ext>`, com o número de páginas em `paginas`. Os nomes das pastas são
//! hashes do endereço da obra e do capítulo na fonte: nada que a fonte manda vira caminho. Cada arquivo vale por 24 h
//! a partir de quando foi gravado; vencido, só serve se a fonte falhar. Passando do limite de tamanho, os capítulos
//! gravados há mais tempo saem primeiro. Endereços e cabeçalhos das páginas nunca são gravados.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use super::signing::sha256_hex;
use crate::pages::dir_size;

/// Quanto tempo uma página gravada vale sem consultar a fonte.
pub const PAGE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Limite padrão do cache. Ao passar, descarta até ficar em 90% dele.
pub const DEFAULT_LIMIT: u64 = 1024 * 1024 * 1024;
const COUNT_FILE: &str = "paginas";
const EXTENSIONS: [&str; 6] = ["jpg", "png", "webp", "gif", "bmp", "avif"];

/// Onde ficam as páginas de um capítulo, calculado a partir de onde ele está na fonte.
#[derive(Debug, Clone)]
pub struct ChapterSlot(PathBuf);

pub struct PageCache {
    root: PathBuf,
    limit: AtomicU64,
    /// Tamanho conhecido, calculado na primeira gravação. Só aproximado: o descarte recalcula pelo disco.
    size: Mutex<Option<u64>>,
}

fn series_key(extension_id: &str, source_id: &str, series_remote: &str) -> String {
    sha256_hex(format!("{extension_id}\0{source_id}\0{series_remote}").as_bytes())[..16].to_string()
}

fn fresh(path: &Path, now: SystemTime) -> Option<bool> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(now.duration_since(modified).map(|age| age < PAGE_TTL).unwrap_or(true))
}

/// O arquivo mais novo de uma pasta: diz quando o capítulo foi gravado por último.
fn newest(dir: &Path) -> Option<SystemTime> {
    std::fs::read_dir(dir).ok()?.flatten().filter_map(|e| e.metadata().ok()?.modified().ok()).max()
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

impl PageCache {
    pub fn new(root: PathBuf) -> Self {
        PageCache { root, limit: AtomicU64::new(DEFAULT_LIMIT), size: Mutex::new(None) }
    }

    /// Para os testes: um limite pequeno, para ver o descarte.
    pub fn set_limit(&self, bytes: u64) {
        self.limit.store(bytes, Ordering::Relaxed);
    }

    pub fn slot(&self, extension_id: &str, source_id: &str, series_remote: &str, chapter_remote: &str) -> ChapterSlot {
        let series = series_key(extension_id, source_id, series_remote);
        let chapter = &sha256_hex(format!("{series}\0{chapter_remote}").as_bytes())[..24];
        ChapterSlot(self.root.join(series).join(chapter))
    }

    fn page_path(slot: &ChapterSlot, index: usize) -> Option<PathBuf> {
        EXTENSIONS.iter().map(|ext| slot.0.join(format!("{index:04}.{ext}"))).find(|p| p.is_file())
    }

    /// A página gravada. `stale`: aceita também a vencida (quando a fonte falhou).
    pub fn page(&self, slot: &ChapterSlot, index: usize, stale: bool) -> Option<(Vec<u8>, &'static str)> {
        let path = Self::page_path(slot, index)?;
        if !stale && !fresh(&path, SystemTime::now())? {
            return None;
        }
        let ext = path.extension()?.to_str()?;
        let kind = EXTENSIONS.into_iter().find(|e| *e == ext)?;
        Some((std::fs::read(&path).ok()?, kind))
    }

    /// Grava uma página. Falhar ao gravar não impede a leitura: o cache é só um atalho.
    pub fn put_page(&self, slot: &ChapterSlot, index: usize, bytes: &[u8], kind: &str) {
        if !EXTENSIONS.contains(&kind) {
            return;
        }
        if let Err(e) = self.write(slot, &format!("{index:04}.{kind}"), bytes) {
            log::warn!("cache de páginas online: não foi possível gravar: {e}");
            return;
        }
        // Outra extensão para a mesma página (a fonte trocou o formato) não pode ficar sobrando.
        for ext in EXTENSIONS.iter().filter(|ext| **ext != kind) {
            let _ = std::fs::remove_file(slot.0.join(format!("{index:04}.{ext}")));
        }
        let total = {
            let mut size = self.size.lock().unwrap_or_else(|e| e.into_inner());
            // Sem tamanho conhecido, mede o disco, que já inclui esta página.
            let total = match *size {
                Some(known) => known + bytes.len() as u64,
                None => dir_size(&self.root),
            };
            *size = Some(total);
            total
        };
        if total > self.limit.load(Ordering::Relaxed) {
            self.prune();
        }
    }

    fn write(&self, slot: &ChapterSlot, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&slot.0)?;
        let partial = slot.0.join(format!("{name}.part"));
        std::fs::write(&partial, bytes)?;
        std::fs::rename(&partial, slot.0.join(name))
    }

    /// Quantas páginas o capítulo tem, se a lista foi consultada há menos de 24 h.
    pub fn page_count(&self, slot: &ChapterSlot) -> Option<usize> {
        let path = slot.0.join(COUNT_FILE);
        if !fresh(&path, SystemTime::now())? {
            return None;
        }
        std::fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    /// Anota o número de páginas. Se mudou, o capítulo foi refeito na fonte e as páginas gravadas não valem mais.
    pub fn put_page_count(&self, slot: &ChapterSlot, count: usize) {
        let previous: Option<usize> = std::fs::read_to_string(slot.0.join(COUNT_FILE)).ok().and_then(|text| text.trim().parse().ok());
        if previous.is_some_and(|previous| previous != count) {
            self.remove(&slot.0);
        }
        if let Err(e) = self.write(slot, COUNT_FILE, count.to_string().as_bytes()) {
            log::warn!("cache de páginas online: não foi possível gravar: {e}");
        }
    }

    /// Todas as páginas do capítulo estão gravadas e valendo? Então ler ou baixar não precisa da fonte.
    pub fn complete(&self, slot: &ChapterSlot) -> Option<usize> {
        let count = self.page_count(slot)?;
        let now = SystemTime::now();
        (count > 0 && (0..count).all(|i| Self::page_path(slot, i).and_then(|p| fresh(&p, now)).unwrap_or(false))).then_some(count)
    }

    /// Esquece o capítulo (a lista de páginas falhou ou mudou).
    pub fn forget_chapter(&self, slot: &ChapterSlot) {
        self.remove(&slot.0);
    }

    /// Apaga tudo o que foi gravado de uma obra. Usado quando ela é bloqueada.
    pub fn forget_series(&self, extension_id: &str, source_id: &str, series_remote: &str) {
        self.remove(&self.root.join(series_key(extension_id, source_id, series_remote)));
    }

    fn remove(&self, dir: &Path) {
        if dir.exists() && std::fs::remove_dir_all(dir).is_ok() {
            *self.size.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    pub fn size(&self) -> u64 {
        dir_size(&self.root)
    }

    /// Apaga o cache inteiro e devolve quanto liberou.
    pub fn clear(&self) -> u64 {
        let freed = self.size();
        for dir in subdirs(&self.root) {
            let _ = std::fs::remove_dir_all(dir);
        }
        *self.size.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.size());
        freed
    }

    /// Tira os capítulos vencidos e, se ainda passar do limite, os gravados há mais tempo, até ficar em 90% dele.
    /// Devolve quantos capítulos saíram.
    pub fn prune(&self) -> usize {
        let now = SystemTime::now();
        let mut chapters: Vec<(PathBuf, SystemTime, u64)> = Vec::new();
        let mut removed = 0;
        for series in subdirs(&self.root) {
            for chapter in subdirs(&series) {
                let written = newest(&chapter).unwrap_or(SystemTime::UNIX_EPOCH);
                if now.duration_since(written).is_ok_and(|age| age >= PAGE_TTL) {
                    if std::fs::remove_dir_all(&chapter).is_ok() {
                        removed += 1;
                    }
                    continue;
                }
                let size = dir_size(&chapter);
                chapters.push((chapter, written, size));
            }
            // A pasta da obra sem capítulos não serve para nada. Falha se ainda tiver algo, e tudo bem.
            let _ = std::fs::remove_dir(&series);
        }
        let mut total: u64 = chapters.iter().map(|c| c.2).sum();
        let target = self.limit.load(Ordering::Relaxed) / 10 * 9;
        if total > target {
            chapters.sort_by_key(|c| c.1);
            for (chapter, _, size) in chapters {
                if total <= target {
                    break;
                }
                if std::fs::remove_dir_all(&chapter).is_ok() {
                    total = total.saturating_sub(size);
                    removed += 1;
                }
                if let Some(series) = chapter.parent() {
                    let _ = std::fs::remove_dir(series);
                }
            }
        }
        *self.size.lock().unwrap_or_else(|e| e.into_inner()) = Some(total);
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn age(path: &Path, by: Duration) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - by).unwrap();
    }

    #[test]
    fn pages_expire_after_a_day_but_serve_when_the_source_fails() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PageCache::new(dir.path().join("online"));
        let slot = cache.slot("ext", "src", "obra", "cap-1");
        cache.put_page_count(&slot, 2);
        cache.put_page(&slot, 0, b"um", "png");
        assert_eq!(cache.page(&slot, 0, false), Some((b"um".to_vec(), "png")));
        assert_eq!(cache.page_count(&slot), Some(2));
        assert_eq!(cache.complete(&slot), None, "falta a página 2");
        cache.put_page(&slot, 1, b"dois", "webp");
        assert_eq!(cache.complete(&slot), Some(2));
        // A mesma página em outro formato substitui a antiga.
        cache.put_page(&slot, 1, b"dois", "jpg");
        assert!(!slot.0.join("0001.webp").exists());

        age(&slot.0.join("0000.png"), PAGE_TTL + Duration::from_secs(1));
        assert_eq!(cache.page(&slot, 0, false), None);
        assert_eq!(cache.page(&slot, 0, true), Some((b"um".to_vec(), "png")));
        assert_eq!(cache.complete(&slot), None);
    }

    #[test]
    fn a_new_page_count_drops_the_old_pages() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PageCache::new(dir.path().join("online"));
        let slot = cache.slot("ext", "src", "obra", "cap-1");
        cache.put_page_count(&slot, 2);
        cache.put_page(&slot, 0, b"um", "png");
        cache.put_page_count(&slot, 2);
        assert!(cache.page(&slot, 0, false).is_some());
        cache.put_page_count(&slot, 3);
        assert_eq!(cache.page(&slot, 0, true), None);
        assert_eq!(cache.page_count(&slot), Some(3));
    }

    #[test]
    fn over_the_limit_the_oldest_chapters_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PageCache::new(dir.path().join("online"));
        let old = cache.slot("ext", "src", "obra", "antigo");
        let recent = cache.slot("ext", "src", "outra", "recente");
        cache.put_page(&old, 0, &[0; 400], "png");
        age(&old.0.join("0000.png"), Duration::from_secs(3600));
        cache.put_page(&recent, 0, &[0; 400], "png");
        cache.set_limit(700);
        cache.put_page(&recent, 1, &[0; 200], "png");
        assert_eq!(cache.page(&old, 0, true), None);
        assert!(cache.page(&recent, 0, false).is_some());
        assert!(cache.page(&recent, 1, false).is_some());
        assert!(cache.size() <= 630);
    }

    #[test]
    fn expired_chapters_and_blocked_series_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let cache = PageCache::new(dir.path().join("online"));
        let stale = cache.slot("ext", "src", "obra", "velho");
        let kept = cache.slot("ext", "src", "obra", "novo");
        let blocked = cache.slot("ext", "src", "bloqueada", "cap");
        cache.put_page(&stale, 0, b"x", "png");
        age(&stale.0.join("0000.png"), PAGE_TTL * 2);
        cache.put_page(&kept, 0, b"y", "png");
        cache.put_page(&blocked, 0, b"z", "png");
        assert_eq!(cache.prune(), 1);
        assert!(!stale.0.exists());
        assert!(kept.0.exists());
        cache.forget_series("ext", "src", "bloqueada");
        assert!(!blocked.0.exists());
        assert!(cache.clear() > 0);
        assert_eq!(cache.size(), 0);
    }
}
