//! Testes de integração do backend: formatos, importação, capas, catálogo e progresso.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::*;
use prancha_core::covers::COVER_PARAMS_VERSION;
use prancha_core::formats::{self, ComicFormat};
use prancha_core::import::{self, DuplicatePolicy, ItemResult};
use prancha_core::library::{self, FieldTerm, LibraryQuery, MetadataPatch};
use prancha_core::pages::PageService;
use prancha_core::db;
use rusqlite::Connection;

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    covers: PathBuf,
    db_path: PathBuf,
    conn: Connection,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let covers = root.join("covers");
    std::fs::create_dir_all(&covers).unwrap();
    std::fs::create_dir_all(root.join("in")).unwrap();
    let db_path = root.join("t.db");
    let conn = db::open(&db_path).unwrap();
    Env { _dir: dir, covers, conn, db_path, root }
}

impl Env {
    fn input(&self, name: &str) -> PathBuf {
        self.root.join("in").join(name)
    }
    fn import(&self, path: &Path) -> ItemResult {
        import::process_one(&self.conn, &self.covers, path, DuplicatePolicy::Skip)
    }
    fn import_ok(&self, path: &Path) -> i64 {
        let r = self.import(path);
        assert_eq!(r.status, "added", "import falhou: {r:?}");
        r.comic_id.unwrap()
    }
}

// ---------------------------------------------------------------------------
// Formatos
// ---------------------------------------------------------------------------

#[test]
fn cbz_pages_are_naturally_ordered_and_filtered() {
    let e = env();
    let files = vec![
        ("10.png", png(10, 10, 1)),
        ("2.png", png(10, 10, 2)),
        ("1.png", png(10, 10, 3)),
        ("__MACOSX/._1.png", vec![0; 10]),
        ("notas.txt", b"x".to_vec()),
        ("3.jpg", jpeg(10, 10, 4)),
    ];
    let p = make_cbz(&e.input("ordem.cbz"), &files);
    let listing = formats::list(ComicFormat::Cbz, &p).unwrap();
    let names: Vec<&str> = listing.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["1.png", "2.png", "3.jpg", "10.png"]);
}

#[test]
fn detect_uses_content_signature() {
    let e = env();
    // .cbr que na verdade é ZIP: comum em arquivos reais.
    let p = make_cbz(&e.input("falso.cbr"), &as_files(&pages(2)));
    assert_eq!(formats::detect(&p).unwrap(), ComicFormat::Cbz);
    let rar = make_rar5(&e.input("a.cbr"), &as_files(&pages(1)));
    assert_eq!(formats::detect(&rar).unwrap(), ComicFormat::Cbr);
    let pdf = make_pdf(&e.input("a.pdf"), 1, None);
    assert_eq!(formats::detect(&pdf).unwrap(), ComicFormat::Pdf);
    let cb7 = make_cb7(&e.input("a.cb7"), &as_files(&pages(1)));
    assert_eq!(formats::detect(&cb7).unwrap(), ComicFormat::Cb7);
    let cbt = make_cbt(&e.input("a.cbt"), &as_files(&pages(1)));
    assert_eq!(formats::detect(&cbt).unwrap(), ComicFormat::Cbt);
}

#[test]
fn rar5_listing_reading_and_extraction() {
    let e = env();
    let pg = pages(12);
    let p = make_rar5(&e.input("serie.cbr"), &as_files(&pg));
    let listing = formats::list(ComicFormat::Cbr, &p).unwrap();
    assert_eq!(listing.pages.len(), 12);
    assert_eq!(listing.pages[9].name, "10.png");
    let data = formats::read_entry(ComicFormat::Cbr, &p, &listing.pages[9]).unwrap();
    assert_eq!(data, pg[9].1);
    let wanted = listing.pages.iter().enumerate().map(|(i, p)| (p.name.clone(), i)).collect();
    let mut got = vec![None; 12];
    formats::extract_pages(ComicFormat::Cbr, &p, &wanted, &mut |i, d| {
        got[i] = Some(d);
        Ok(true)
    })
    .unwrap();
    for (i, d) in got.into_iter().enumerate() {
        assert_eq!(d.unwrap(), pg[i].1, "página {i}");
    }
}

#[test]
fn cb7_and_cbt_round_trip() {
    let e = env();
    let pg = pages(5);
    let p7 = make_cb7(&e.input("x.cb7"), &as_files(&pg));
    let l7 = formats::list(ComicFormat::Cb7, &p7).unwrap();
    assert_eq!(l7.pages.len(), 5);
    assert_eq!(formats::read_entry(ComicFormat::Cb7, &p7, &l7.pages[3]).unwrap(), pg[3].1);
    let wanted = l7.pages.iter().enumerate().map(|(i, p)| (p.name.clone(), i)).collect();
    let mut count = 0;
    formats::extract_pages(ComicFormat::Cb7, &p7, &wanted, &mut |i, d| {
        assert_eq!(d, pg[i].1);
        count += 1;
        Ok(true)
    })
    .unwrap();
    assert_eq!(count, 5);

    let pt = make_cbt(&e.input("x.cbt"), &as_files(&pg));
    let lt = formats::list(ComicFormat::Cbt, &pt).unwrap();
    assert_eq!(lt.pages.len(), 5);
    assert_eq!(formats::read_entry(ComicFormat::Cbt, &pt, &lt.pages[4]).unwrap(), pg[4].1);
}

#[test]
fn pdf_metadata_and_page_count() {
    let e = env();
    let p = make_pdf(&e.input("doc.pdf"), 7, Some("Minha Graphic Novel"));
    let l = formats::list(ComicFormat::Pdf, &p).unwrap();
    assert_eq!(l.page_count, 7);
    assert_eq!(l.pdf_title.as_deref(), Some("Minha Graphic Novel"));
    assert_eq!(l.pdf_author.as_deref(), Some("Autora Teste"));
}

#[test]
fn comicinfo_inside_archives() {
    let e = env();
    let xml = r#"<?xml version="1.0"?><ComicInfo><Title>Capítulo Final</Title><Series>Série X</Series><Number>7</Number>
        <Writer>Fulana</Writer><Tags>drama</Tags><Pages><Page Image="2" Type="FrontCover"/></Pages></ComicInfo>"#;
    let mut files = as_files(&pages(4));
    files.push(("ComicInfo.xml", xml.as_bytes().to_vec()));
    for (name, maker) in [
        ("m.cbz", make_cbz as fn(&Path, Files) -> PathBuf),
        ("m.cbr", make_rar5),
        ("m.cb7", make_cb7),
        ("m.cbt", make_cbt),
    ] {
        let p = maker(&e.input(name), &files);
        let f = formats::detect(&p).unwrap();
        let l = formats::list(f, &p).unwrap();
        let info = l.comic_info.unwrap_or_else(|| panic!("sem ComicInfo em {name}"));
        assert_eq!(info.title.as_deref(), Some("Capítulo Final"), "{name}");
        assert_eq!(info.front_cover, Some(2), "{name}");
        assert_eq!(l.pages.len(), 4, "{name}");
    }
}

#[test]
fn corrupt_and_unsupported_files_are_reported() {
    let e = env();
    let bad = e.input("quebrado.cbz");
    std::fs::write(&bad, b"PK\x03\x04 isto nao e um zip de verdade").unwrap();
    let r = e.import(&bad);
    assert_eq!(r.status, "failed");
    assert!(r.message.unwrap().contains("corrompido"), "mensagem deve explicar");

    let random = e.input("aleatorio.cbr");
    std::fs::write(&random, vec![7u8; 4096]).unwrap();
    let r = e.import(&random);
    assert_eq!(r.status, "failed");
    assert!(r.message.unwrap().contains("cabeçalho inválido"));

    let empty = e.input("vazio.cbz");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(e.import(&empty).status, "failed");

    let txt = e.input("leia.txt");
    std::fs::write(&txt, b"oi").unwrap();
    let (cands, errors) = import::expand(&[txt]);
    assert!(cands.is_empty());
    assert!(errors[0].message.as_ref().unwrap().contains("Formato não suportado"));

    let no_images = make_cbz(&e.input("sem-imagens.cbz"), &[("a.txt", b"x".to_vec())]);
    let r = e.import(&no_images);
    assert_eq!(r.status, "failed");
    assert!(r.message.unwrap().contains("Nenhuma página"));

    // RAR cortado antes da primeira entrada completa.
    let truncated = e.input("cortado.cbr");
    let full = std::fs::read(make_rar5(&e.input("inteiro.cbr"), &as_files(&pages(3)))).unwrap();
    std::fs::write(&truncated, &full[..40]).unwrap();
    let r = e.import(&truncated);
    assert_eq!(r.status, "failed", "{r:?}");
}

#[test]
fn damaged_page_is_reported_without_breaking_the_comic() {
    let e = env();
    let pg = pages(3);
    let p = e.input("pagina-danificada.cbz");
    {
        let f = std::fs::File::create(&p).unwrap();
        let mut zip = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in &pg {
            zip.start_file(*name, opts).unwrap();
            std::io::Write::write_all(&mut zip, data).unwrap();
        }
        zip.finish().unwrap();
    }
    // Corrompe bytes no meio da segunda página (o CRC deixa de bater).
    let mut bytes = std::fs::read(&p).unwrap();
    let page = &pg[1].1;
    let start = bytes.windows(page.len()).position(|w| w == page.as_slice()).unwrap();
    let pos = start + page.len() / 2;
    for b in &mut bytes[pos..pos + 16] {
        *b = !*b;
    }
    std::fs::write(&p, bytes).unwrap();
    let id = e.import_ok(&p);
    let info = library::file_info(&e.conn, id).unwrap();
    let svc = PageService::new(e.root.join("pc"));
    assert!(svc.read_page(&info, 0).is_ok());
    assert!(svc.read_page(&info, 1).is_err(), "página danificada gera erro tratável");
    assert!(svc.read_page(&info, 2).is_ok(), "as demais páginas continuam legíveis");
}

#[cfg(windows)]
#[test]
fn locked_file_fails_gracefully() {
    use std::os::windows::fs::OpenOptionsExt;
    let e = env();
    let p = make_cbz(&e.input("bloqueado.cbz"), &as_files(&pages(2)));
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
    let r = e.import(&p);
    assert_eq!(r.status, "failed");
    assert!(r.message.is_some());
}

// ---------------------------------------------------------------------------
// Importação e capas
// ---------------------------------------------------------------------------

#[test]
fn import_valid_cbz_generates_real_cover_and_title() {
    let e = env();
    let p = make_cbz(&e.input("Minha_Primeira_HQ.cbz"), &as_files(&pages(3)));
    let id = e.import_ok(&p);
    let d = library::details(&e.conn, id).unwrap();
    assert_eq!(d.summary.title, "Minha Primeira HQ");
    assert_eq!(d.field_sources["title"], "filename");
    assert_eq!(d.summary.page_count, Some(3));
    assert_eq!(d.summary.cover_kind, "first_page");
    assert_eq!(d.summary.status, "unread");
    let info = library::file_info(&e.conn, id).unwrap();
    let cover = std::fs::read(e.covers.join(info.cover_file.unwrap())).unwrap();
    let img = image::load_from_memory(&cover).unwrap();
    assert_eq!(img.width(), 60, "imagens pequenas não são ampliadas");
}

#[test]
fn cover_preference_order() {
    let e = env();
    // 1. FrontCover do ComicInfo
    let xml = r#"<ComicInfo><Pages><Page Image="1" Type="FrontCover"/></Pages></ComicInfo>"#;
    let mut files = as_files(&pages(3));
    files.push(("ComicInfo.xml", xml.as_bytes().to_vec()));
    let id = e.import_ok(&make_cbz(&e.input("meta.cbz"), &files));
    let d = library::details(&e.conn, id).unwrap();
    assert_eq!((d.summary.cover_kind.as_str(), d.cover_page), ("metadata", Some(1)));

    // 2. Imagem nomeada como capa
    let mut files = as_files(&pages(3));
    files.push(("cover.jpg", jpeg(40, 60, 9)));
    let id = e.import_ok(&make_cbz(&e.input("nomeada.cbz"), &files));
    assert_eq!(library::details(&e.conn, id).unwrap().summary.cover_kind, "format");

    // 3. Primeira página inválida -> usa a próxima válida
    let files = vec![("1.png", b"nao e png".to_vec()), ("2.png", png(30, 40, 3))];
    let id = e.import_ok(&make_cbz(&e.input("primeira-ruim.cbz"), &files));
    let d = library::details(&e.conn, id).unwrap();
    assert_eq!((d.summary.cover_kind.as_str(), d.cover_page), ("first_page", Some(1)));
}

#[test]
fn placeholder_cover_when_no_page_decodes() {
    let e = env();
    let files = vec![("1.png", b"lixo".to_vec()), ("2.jpg", b"mais lixo".to_vec())];
    let r = e.import(&make_cbz(&e.input("sem-capa.cbz"), &files));
    assert_eq!(r.status, "added");
    assert!(r.message.unwrap().contains("capa substituta"));
    let d = library::details(&e.conn, r.comic_id.unwrap()).unwrap();
    assert_eq!(d.summary.cover_kind, "placeholder");
    assert!(d.summary.cover_error.is_some(), "o motivo da capa substituta é registrado");
}

#[test]
fn import_folder_of_images_and_nested_scan() {
    let e = env();
    let root = e.input("colecao");
    make_folder(&root.join("Volume 1"), &as_files(&pages(4)));
    make_folder(&root.join("Volume 2"), &as_files(&pages(2)));
    make_cbz(&root.join("extra.cbz"), &as_files(&pages(2)));
    std::fs::create_dir_all(root.join("vazia")).unwrap();
    let (cands, errors) = import::expand(&[root.clone()]);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(cands.len(), 3);

    let cancel = AtomicBool::new(false);
    let job = library::create_import_job(&e.conn).unwrap();
    let (counts, items, cancelled) =
        import::run_import(&e.conn, &e.covers, job, &[root], &cancel, &mut |_, _, _, _| {});
    assert!(!cancelled);
    assert_eq!(counts.added, 3, "{items:?}");
    let folder = items.iter().find(|i| i.name == "Volume 1").unwrap();
    let d = library::details(&e.conn, folder.comic_id.unwrap()).unwrap();
    assert_eq!(d.summary.format, "folder");
    assert_eq!(d.summary.page_count, Some(4));
    assert_eq!(d.summary.cover_kind, "first_page");

    let empty = e.input("so-texto");
    make_folder(&empty, &[("a.txt", b"x".to_vec())]);
    let (_, errors) = import::expand(&[empty]);
    assert!(errors[0].message.as_ref().unwrap().contains("não contém imagens"));

    // Formatos de leitura não suportados dentro de pastas são relatados, não ignorados.
    let mixed = e.input("mista");
    make_folder(&mixed, &[("livro.epub", b"PK".to_vec()), ("leia.txt", b"x".to_vec())]);
    make_cbz(&mixed.join("ok.cbz"), &as_files(&pages(1)));
    let (cands, errors) = import::expand(&[mixed]);
    assert_eq!(cands.len(), 1);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].message.as_ref().unwrap().contains(".epub"));
}

#[test]
fn manga_comicinfo_opens_right_to_left_until_the_reader_chooses_otherwise() {
    let e = env();
    let manga = r#"<ComicInfo><Title>Mangá</Title><Manga>YesAndRightToLeft</Manga></ComicInfo>"#;
    let mut files = as_files(&pages(3));
    files.push(("ComicInfo.xml", manga.as_bytes().to_vec()));
    let path = make_cbz(&e.input("manga.cbz"), &files);
    let id = e.import_ok(&path);
    let prefs = library::reader_prefs(&e.conn, id).unwrap();
    assert_eq!((prefs.reader_mode.as_deref(), prefs.reader_direction.as_deref()), (None, Some("rtl")));
    assert_eq!(library::details(&e.conn, id).unwrap().reader.reader_direction.as_deref(), Some("rtl"));

    // Sem Manga, ou com Manga=Yes, a HQ segue o padrão.
    let mut yes = as_files(&pages(2));
    yes.push(("ComicInfo.xml", br#"<ComicInfo><Title>Outro</Title><Manga>Yes</Manga></ComicInfo>"#.to_vec()));
    let other = e.import_ok(&make_cbz(&e.input("outro.cbz"), &yes));
    assert_eq!(library::reader_prefs(&e.conn, other).unwrap(), library::ReaderPrefs::default());

    // A escolha da pessoa vale mais, também ao importar o mesmo arquivo de novo.
    library::set_reader_direction(&e.conn, id, Some("ltr")).unwrap();
    library::set_reader_mode(&e.conn, id, Some("double")).unwrap();
    assert_eq!(e.import(&path).status, "skipped");
    let prefs = library::reader_prefs(&e.conn, id).unwrap();
    assert_eq!((prefs.reader_mode.as_deref(), prefs.reader_direction.as_deref()), (Some("double"), Some("ltr")));
    assert_eq!(library::reader_prefs(&e.conn, other).unwrap(), library::ReaderPrefs::default(), "a outra HQ não muda");

    // Voltar ao padrão.
    library::set_reader_mode(&e.conn, id, None).unwrap();
    library::set_reader_direction(&e.conn, id, None).unwrap();
    assert_eq!(library::reader_prefs(&e.conn, id).unwrap(), library::ReaderPrefs::default());
}

#[test]
fn reading_choices_only_accept_known_values() {
    let e = env();
    let id = e.import_ok(&make_cbz(&e.input("a.cbz"), &as_files(&pages(2))));
    assert_eq!(library::set_reader_mode(&e.conn, id, Some("lado")).unwrap_err().code(), "bad_request");
    assert_eq!(library::set_reader_direction(&e.conn, id, Some("ttb")).unwrap_err().code(), "bad_request");
    assert!(matches!(library::set_reader_mode(&e.conn, 9999, Some("single")), Err(prancha_core::error::AppError::NotFound)));
    assert_eq!(library::reader_prefs(&e.conn, id).unwrap(), library::ReaderPrefs::default());
}

#[test]
fn duplicates_by_content_not_by_name() {
    let e = env();
    let a = make_cbz(&e.input("original.cbz"), &as_files(&pages(3)));
    let id = e.import_ok(&a);
    // Mesmo conteúdo, nome diferente: duplicata.
    let copy = e.input("copia-com-outro-nome.cbz");
    std::fs::copy(&a, &copy).unwrap();
    let r = e.import(&copy);
    assert_eq!(r.status, "duplicate");
    assert_eq!(r.comic_id, Some(id));
    // Mesmo nome, conteúdo diferente: não é duplicata.
    std::fs::create_dir_all(e.input("outra-pasta")).unwrap();
    let other = make_cbz(&e.input("outra-pasta/original.cbz"), &as_files(&pages(5)));
    assert_eq!(e.import(&other).status, "added");
    // Mesmo caminho de novo: ignorado.
    assert_eq!(e.import(&a).status, "skipped");
    // Política "importar mesmo assim".
    let r = import::process_one(&e.conn, &e.covers, &copy, DuplicatePolicy::Allow);
    assert_eq!(r.status, "added");
}

#[test]
fn moved_file_is_relinked_and_keeps_progress() {
    let e = env();
    let a = make_cbz(&e.input("vai-mudar.cbz"), &as_files(&pages(10)));
    let id = e.import_ok(&a);
    library::mark_opened(&e.conn, id, 10).unwrap();
    library::save_progress(&e.conn, id, 6, 10, 0.0).unwrap();
    std::fs::create_dir_all(e.input("novo")).unwrap();
    let moved = e.input("novo/mudou.cbz");
    std::fs::rename(&a, &moved).unwrap();
    library::set_missing(&e.conn, id, true).unwrap();
    let r = e.import(&moved);
    assert_eq!(r.status, "relinked", "{r:?}");
    assert_eq!(r.comic_id, Some(id));
    let d = library::details(&e.conn, id).unwrap();
    assert!(!d.summary.missing);
    assert!(d.path.ends_with("mudou.cbz"));
    assert_eq!(d.summary.progress.unwrap().page_index, 6);
}

#[test]
fn bookmarks_survive_relinking_the_file() {
    use prancha_core::bookmarks::{self, Target};
    let e = env();
    let a = make_cbz(&e.input("marcada.cbz"), &as_files(&pages(10)));
    let id = e.import_ok(&a);
    let target = Target::Comic { id };
    assert!(bookmarks::toggle(&e.conn, target, 4).unwrap(), "marcou");
    assert!(bookmarks::toggle(&e.conn, target, 7).unwrap());
    assert!(!bookmarks::toggle(&e.conn, target, 7).unwrap(), "a segunda vez desmarca");
    assert!(bookmarks::toggle(&e.conn, target, -1).is_err());
    assert!(matches!(bookmarks::list(&e.conn, Target::Comic { id: id + 99 }), Err(prancha_core::error::AppError::NotFound)));

    std::fs::create_dir_all(e.input("outra")).unwrap();
    let moved = e.input("outra/marcada.cbz");
    std::fs::rename(&a, &moved).unwrap();
    library::set_missing(&e.conn, id, true).unwrap();
    assert_eq!(e.import(&moved).status, "relinked");
    let list = bookmarks::list(&e.conn, target).unwrap();
    assert_eq!(list.iter().map(|b| b.page_index).collect::<Vec<_>>(), [4]);

    bookmarks::remove(&e.conn, list[0].id).unwrap();
    bookmarks::remove(&e.conn, list[0].id).unwrap();
    assert!(bookmarks::list(&e.conn, target).unwrap().is_empty());
    bookmarks::toggle(&e.conn, target, 2).unwrap();
    e.conn.execute("DELETE FROM comics WHERE id = ?1", [id]).unwrap();
    let left: i64 = e.conn.query_row("SELECT count(*) FROM bookmarks", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0, "a HQ removida leva os marcadores");
}

#[test]
fn all_formats_import_end_to_end() {
    let e = env();
    let pg = as_files(&pages(3));
    let ids = [
        e.import_ok(&make_cbz(&e.input("f.cbz"), &pg)),
        e.import_ok(&make_rar5(&e.input("f.cbr"), &pg)),
        e.import_ok(&make_cb7(&e.input("f.cb7"), &pg)),
        e.import_ok(&make_cbt(&e.input("f.cbt"), &pg)),
        e.import_ok(&make_folder(&e.input("f-pasta"), &pg)),
    ];
    for id in ids {
        let d = library::details(&e.conn, id).unwrap();
        assert_eq!(d.summary.page_count, Some(3), "{}", d.summary.format);
        assert_eq!(d.summary.cover_kind, "first_page", "{}", d.summary.format);
    }
    let pdf = e.import_ok(&make_pdf(&e.input("f.pdf"), 4, Some("Titulo do PDF")));
    let d = library::details(&e.conn, pdf).unwrap();
    assert_eq!(d.summary.title, "Titulo do PDF");
    assert_eq!(d.summary.page_count, Some(4));
    assert_eq!(d.summary.cover_kind, "pending", "capa do PDF é renderizada pela interface");
    assert_eq!(library::pending_covers(&e.conn, true).unwrap(), vec![pdf]);
}

// ---------------------------------------------------------------------------
// Serviço de páginas
// ---------------------------------------------------------------------------

#[test]
fn page_service_serves_every_format() {
    let e = env();
    let pg = pages(6);
    let files = as_files(&pg);
    let svc = PageService::new(e.root.join("pages-cache"));
    for path in [
        make_cbz(&e.input("s.cbz"), &files),
        make_rar5(&e.input("s.cbr"), &files),
        make_cb7(&e.input("s.cb7"), &files),
        make_cbt(&e.input("s.cbt"), &files),
        make_folder(&e.input("s-pasta"), &files),
    ] {
        let id = e.import_ok(&path);
        let info = library::file_info(&e.conn, id).unwrap();
        for i in [5usize, 0, 3] {
            let (bytes, mime) = svc.read_page(&info, i).unwrap();
            assert_eq!(bytes, pg[i].1, "{} página {i}", info.format);
            assert_eq!(mime, "image/png");
        }
        assert!(svc.read_page(&info, 6).is_err(), "página inexistente");
    }
    // RAR/7z ficam no cache de páginas; limpar não afeta os originais.
    assert!(svc.cache_size() > 0);
    svc.clear_cache();
    assert_eq!(svc.cache_size(), 0);
    assert!(e.input("s.cbr").exists());
}

#[test]
fn page_service_reports_missing_file() {
    let e = env();
    let p = make_cbz(&e.input("some.cbz"), &as_files(&pages(2)));
    let id = e.import_ok(&p);
    let info = library::file_info(&e.conn, id).unwrap();
    std::fs::remove_file(&p).unwrap();
    let svc = PageService::new(e.root.join("pc"));
    let err = svc.read_page(&info, 0).unwrap_err();
    assert_eq!(err.code(), "file_missing");
}

// ---------------------------------------------------------------------------
// Catálogo
// ---------------------------------------------------------------------------

fn seed(e: &Env) -> (i64, i64, i64) {
    let a = e.import_ok(&make_cbz(&e.input("Ação_Total_01.cbz"), &as_files(&pages(3))));
    let b = e.import_ok(&make_cb7(&e.input("Mangá Legal 2.cb7"), &as_files(&pages(4))));
    let c = e.import_ok(&make_folder(&e.input("Diário de Bordo"), &as_files(&pages(2))));
    (a, b, c)
}

fn titles(e: &Env, q: LibraryQuery) -> Vec<String> {
    library::list_comics(&e.conn, &q).unwrap().into_iter().map(|c| c.title).collect()
}

#[test]
fn search_filters_and_sorting() {
    let e = env();
    let (a, b, c) = seed(&e);
    // Busca sem acento e por nome de arquivo.
    assert_eq!(titles(&e, LibraryQuery { text: Some("acao".into()), ..Default::default() }), vec!["Ação Total 01"]);
    assert_eq!(titles(&e, LibraryQuery { text: Some("legal 2.cb7".into()), ..Default::default() }).len(), 1);
    // Tags e autor
    let mut conn = db::open(&e.db_path).unwrap();
    library::update_metadata(
        &mut conn,
        b,
        &MetadataPatch {
            title: "Mangá Legal 2".into(),
            series: Some("Legal".into()),
            issue_number: Some("2".into()),
            volume: None,
            year: Some(2020),
            writer: Some("Kenji Autor".into()),
            artist: None,
            publisher: None,
            summary: None,
            tags: vec!["shonen".into(), "comédia".into()],
        },
    )
    .unwrap();
    assert_eq!(titles(&e, LibraryQuery { text: Some("comedia".into()), ..Default::default() }), vec!["Mangá Legal 2"]);
    assert_eq!(titles(&e, LibraryQuery { text: Some("kenji".into()), ..Default::default() }), vec!["Mangá Legal 2"]);
    // Filtros
    library::set_favorite(&e.conn, c, true).unwrap();
    assert_eq!(titles(&e, LibraryQuery { favorites_only: true, ..Default::default() }), vec!["Diário de Bordo"]);
    assert_eq!(titles(&e, LibraryQuery { formats: vec!["cb7".into()], ..Default::default() }), vec!["Mangá Legal 2"]);
    library::mark_opened(&e.conn, a, 3).unwrap();
    assert_eq!(titles(&e, LibraryQuery { statuses: vec!["reading".into()], ..Default::default() }), vec!["Ação Total 01"]);
    assert_eq!(titles(&e, LibraryQuery { statuses: vec!["unread".into()], ..Default::default() }).len(), 2);
    // Ordenação por título (natural) e por progresso
    assert_eq!(
        titles(&e, LibraryQuery { sort: Some("title".into()), ..Default::default() }),
        vec!["Ação Total 01", "Diário de Bordo", "Mangá Legal 2"]
    );
    library::save_progress(&e.conn, a, 2, 3, 0.0).unwrap(); // concluída
    let by_progress = titles(&e, LibraryQuery { sort: Some("progress".into()), descending: true, ..Default::default() });
    assert_eq!(by_progress[0], "Ação Total 01");
    // Recentes: apenas abertas
    assert_eq!(titles(&e, LibraryQuery { opened_only: true, ..Default::default() }), vec!["Ação Total 01"]);
}

fn field(field: &str, value: &str, exclude: bool) -> FieldTerm {
    FieldTerm { field: field.into(), value: value.into(), exclude }
}

fn tag_and_credit(e: &Env, id: i64, title: &str, writer: Option<&str>, publisher: Option<&str>, tags: &[&str]) {
    let mut conn = db::open(&e.db_path).unwrap();
    library::update_metadata(
        &mut conn,
        id,
        &MetadataPatch {
            title: title.into(),
            series: None,
            issue_number: None,
            volume: None,
            year: None,
            writer: writer.map(Into::into),
            artist: None,
            publisher: publisher.map(Into::into),
            summary: None,
            tags: tags.iter().map(|t| t.to_string()).collect(),
        },
    )
    .unwrap();
}

#[test]
fn search_terms_exclusions_and_fields_combine() {
    let e = env();
    let (a, b, c) = seed(&e);
    tag_and_credit(&e, a, "Ação Total 01", Some("Ana Roteirista"), Some("Editora Sol"), &["ação", "policial"]);
    tag_and_credit(&e, b, "Mangá Legal 2", Some("Kenji Autor"), Some("Editora Lua"), &["shonen", "comédia"]);
    let q = |f: fn(&mut LibraryQuery)| {
        let mut q = LibraryQuery { sort: Some("title".into()), ..Default::default() };
        f(&mut q);
        titles(&e, q)
    };
    // Frase entre aspas chega pronta em `words`; acento e caixa não importam.
    assert_eq!(q(|q| q.words = vec!["mangá legal".into()]), vec!["Mangá Legal 2"]);
    assert_eq!(q(|q| q.words = vec!["legal mangá".into()]), Vec::<String>::new());
    // -palavra
    assert_eq!(q(|q| q.excluded_words = vec!["acao".into()]), vec!["Diário de Bordo", "Mangá Legal 2"]);
    // Campo: autor, editora, tag (com e sem acento).
    assert_eq!(q(|q| q.fields = vec![field("writer", "kenji", false)]), vec!["Mangá Legal 2"]);
    assert_eq!(q(|q| q.fields = vec![field("publisher", "editora", false)]), vec!["Ação Total 01", "Mangá Legal 2"]);
    assert_eq!(q(|q| q.fields = vec![field("tag", "comedia", false)]), vec!["Mangá Legal 2"]);
    // Excluir um campo mantém quem não tem o campo preenchido.
    assert_eq!(q(|q| q.fields = vec![field("tag", "shonen", true)]), vec!["Ação Total 01", "Diário de Bordo"]);
    assert_eq!(q(|q| q.fields = vec![field("writer", "ana", true)]), vec!["Diário de Bordo", "Mangá Legal 2"]);
    // A palavra do campo não vaza para o texto livre: "sol" só existe na editora.
    assert_eq!(q(|q| q.fields = vec![field("writer", "sol", false)]), Vec::<String>::new());
    // Campo desconhecido e termo vazio são ignorados.
    assert_eq!(q(|q| q.fields = vec![field("estado", "x", false), field("tag", "  ", false)]).len(), 3);
    // Estados, formatos e favoritas: incluir e excluir.
    library::mark_opened(&e.conn, a, 3).unwrap();
    library::set_favorite(&e.conn, c, true).unwrap();
    assert_eq!(q(|q| q.exclude_statuses = vec!["reading".into()]), vec!["Diário de Bordo", "Mangá Legal 2"]);
    assert_eq!(q(|q| q.exclude_statuses = vec!["bogus".into()]).len(), 3);
    assert_eq!(q(|q| q.exclude_formats = vec!["cb7".into(), "folder".into()]), vec!["Ação Total 01"]);
    assert_eq!(q(|q| q.exclude_favorites = true), vec!["Ação Total 01", "Mangá Legal 2"]);
    // Tudo junto: não lidas, sem favoritas, editora "lua", sem a tag "policial".
    assert_eq!(
        q(|q| {
            q.statuses = vec!["unread".into()];
            q.exclude_favorites = true;
            q.fields = vec![field("publisher", "lua", false), field("tag", "policial", true)];
        }),
        vec!["Mangá Legal 2"]
    );
}

/// Medição do M09: rode com `cargo test --release --test backend -- --ignored library_filters_stay_fast --nocapture`.
#[test]
#[ignore]
fn library_filters_stay_fast_with_20k_comics() {
    let e = env();
    {
        let tx = e.conn.unchecked_transaction().unwrap();
        for i in 0..20_000 {
            tx.execute(
                "INSERT INTO comics (path, file_name, title, format, file_size, file_mtime, page_count, status, favorite, writer, publisher, search_text, added_at, fingerprint, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, 0, 10, ?5, ?6, ?7, ?8, ?9, 0, ?1, 0)",
                rusqlite::params![
                    format!("/x/{i}.cbz"),
                    format!("{i}.cbz"),
                    format!("HQ {i}"),
                    if i % 3 == 0 { "pdf" } else { "cbz" },
                    ["unread", "reading", "completed"][i % 3],
                    (i % 7 == 0) as i64,
                    format!("Autor {}", i % 50),
                    format!("Editora {}", i % 20),
                    format!("hq {i} autor {} editora {}", i % 50, i % 20),
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    let query = LibraryQuery {
        words: vec!["hq".into()],
        excluded_words: vec!["editora 3".into()],
        fields: vec![field("writer", "autor 1", false), field("tag", "x", true)],
        statuses: vec!["unread".into(), "reading".into()],
        exclude_formats: vec!["pdf".into()],
        exclude_favorites: true,
        sort: Some("title".into()),
        ..Default::default()
    };
    library::list_comics(&e.conn, &query).unwrap();
    let start = std::time::Instant::now();
    let found = library::list_comics(&e.conn, &query).unwrap();
    let took = start.elapsed();
    println!("{} HQs em {took:?}", found.len());
    assert!(!found.is_empty());
    assert!(took.as_millis() < 100, "filtros levaram {took:?}");
}

#[test]
fn edit_metadata_tracks_manual_fields() {
    let mut e = env();
    let id = e.import_ok(&make_cbz(&e.input("x.cbz"), &as_files(&pages(1))));
    let patch = MetadataPatch {
        title: "  Novo Título  ".into(),
        series: Some("Série".into()),
        issue_number: Some("5".into()),
        volume: None,
        year: Some(1999),
        writer: None,
        artist: Some("Arte".into()),
        publisher: None,
        summary: Some("Resumo".into()),
        tags: vec!["a".into(), "b".into()],
    };
    library::update_metadata(&mut e.conn, id, &patch).unwrap();
    let d = library::details(&e.conn, id).unwrap();
    assert_eq!(d.summary.title, "Novo Título");
    assert_eq!(d.field_sources["title"], "user");
    assert_eq!(d.field_sources["series"], "user");
    assert!(d.field_sources.get("writer").is_none(), "campo não alterado não muda de origem");
    assert_eq!(d.tags, vec!["a", "b"]);
    let bad = MetadataPatch { title: "   ".into(), ..patch.clone() };
    assert!(library::update_metadata(&mut e.conn, id, &bad).is_err());
    let bad_year = MetadataPatch { year: Some(12), ..patch };
    assert!(library::update_metadata(&mut e.conn, id, &bad_year).is_err());
}

#[test]
fn favorites_toggle() {
    let e = env();
    let id = e.import_ok(&make_cbz(&e.input("f.cbz"), &as_files(&pages(1))));
    library::set_favorite(&e.conn, id, true).unwrap();
    assert!(library::summary(&e.conn, id).unwrap().favorite);
    library::set_favorite(&e.conn, id, false).unwrap();
    assert!(!library::summary(&e.conn, id).unwrap().favorite);
    assert!(library::set_favorite(&e.conn, 9999, true).is_err());
}

#[test]
fn collections_lifecycle() {
    let mut e = env();
    let (a, b, _) = seed(&e);
    let col = library::create_collection(&e.conn, "Favoritas de 2024").unwrap();
    assert!(library::create_collection(&e.conn, "favoritas de 2024").is_err(), "nome repetido (sem diferenciar maiúsculas)");
    assert!(library::create_collection(&e.conn, "   ").is_err());
    library::add_to_collection(&mut e.conn, col, &[a, b]).unwrap();
    let list = library::list_collections(&e.conn).unwrap();
    assert_eq!(list[0].comic_count, 2);
    assert_eq!(list[0].preview.len(), 2);
    library::rename_collection(&e.conn, col, "Clássicos").unwrap();
    assert_eq!(library::list_collections(&e.conn).unwrap()[0].name, "Clássicos");
    // Busca dentro da coleção
    let found = library::list_comics(
        &e.conn,
        &LibraryQuery { collection_id: Some(col), text: Some("manga".into()), ..Default::default() },
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    library::set_comic_collections(&mut e.conn, a, &[]).unwrap();
    assert_eq!(library::list_collections(&e.conn).unwrap()[0].comic_count, 1);
    // Excluir a coleção não remove as HQs
    library::delete_collection(&e.conn, col).unwrap();
    assert!(library::list_collections(&e.conn).unwrap().is_empty());
    assert_eq!(library::list_comics(&e.conn, &LibraryQuery::default()).unwrap().len(), 3);
}

#[test]
fn removing_from_library_keeps_original_file() {
    let e = env();
    let p = make_cbz(&e.input("fica.cbz"), &as_files(&pages(2)));
    let id = e.import_ok(&p);
    library::save_progress(&e.conn, id, 1, 2, 0.0).unwrap();
    library::delete_comic(&e.conn, id).unwrap();
    assert!(p.exists(), "o arquivo original continua no disco");
    assert!(library::summary(&e.conn, id).is_err());
    let orphan: i64 =
        e.conn.query_row("SELECT count(*) FROM reading_progress WHERE comic_id = ?", [id], |r| r.get(0)).unwrap();
    assert_eq!(orphan, 0, "progresso removido em cascata");
}

// ---------------------------------------------------------------------------
// Progresso
// ---------------------------------------------------------------------------

#[test]
fn progress_survives_reopening_the_database() {
    let e = env();
    let id = e.import_ok(&make_cbz(&e.input("longa.cbz"), &as_files(&pages(20))));
    let start = library::mark_opened(&e.conn, id, 20).unwrap();
    assert_eq!(start.page_index, 0);
    assert_eq!(library::summary(&e.conn, id).unwrap().status, "reading");
    library::save_progress(&e.conn, id, 11, 20, 0.42).unwrap();
    let db_path = e.db_path.clone();
    drop(e.conn); // "fecha o aplicativo"
    let conn = db::open(&db_path).unwrap();
    let s = library::summary(&conn, id).unwrap();
    let p = s.progress.unwrap();
    assert_eq!((p.page_index, p.page_count), (11, 20));
    assert!((p.scroll_ratio - 0.42).abs() < 1e-9);
    let resumed = library::mark_opened(&conn, id, 20).unwrap();
    assert_eq!(resumed.page_index, 11, "retoma na página salva");
}

#[test]
fn completion_reset_and_unread() {
    let e = env();
    let id = e.import_ok(&make_cbz(&e.input("c.cbz"), &as_files(&pages(5))));
    library::mark_opened(&e.conn, id, 5).unwrap();
    assert_eq!(library::save_progress(&e.conn, id, 4, 5, 0.0).unwrap(), "completed");
    // HQ concluída recomeça do início ao reabrir, mantendo o estado.
    assert_eq!(library::mark_opened(&e.conn, id, 5).unwrap().page_index, 0);
    assert_eq!(library::summary(&e.conn, id).unwrap().status, "completed");
    library::reset_progress(&e.conn, id).unwrap();
    let s = library::summary(&e.conn, id).unwrap();
    assert_eq!((s.status.as_str(), s.progress.unwrap().page_index), ("reading", 0));
    library::set_read_status(&e.conn, id, "unread").unwrap();
    let s = library::summary(&e.conn, id).unwrap();
    assert_eq!(s.status, "unread");
    assert!(s.progress.is_none());
    library::set_read_status(&e.conn, id, "completed").unwrap();
    assert_eq!(library::summary(&e.conn, id).unwrap().progress.unwrap().page_index, 4);
    // Valores fora do intervalo são limitados.
    library::save_progress(&e.conn, id, 99, 5, 7.0).unwrap();
    let p = library::summary(&e.conn, id).unwrap().progress.unwrap();
    assert_eq!(p.page_index, 4);
    assert!(p.scroll_ratio <= 1.0);
    assert!(library::save_progress(&e.conn, id, 0, 0, 0.0).is_err());
}

#[test]
fn clearing_cover_cache_keeps_progress_and_regenerates() {
    let e = env();
    let id = e.import_ok(&make_cbz(&e.input("k.cbz"), &as_files(&pages(4))));
    library::mark_opened(&e.conn, id, 4).unwrap();
    library::save_progress(&e.conn, id, 2, 4, 0.0).unwrap();
    for f in std::fs::read_dir(&e.covers).unwrap() {
        std::fs::remove_file(f.unwrap().path()).unwrap();
    }
    library::reset_all_covers(&e.conn).unwrap();
    assert_eq!(library::summary(&e.conn, id).unwrap().cover_kind, "pending");
    let emit: import::Emit = std::sync::Arc::new(|_, _| {});
    assert_eq!(import::regenerate_covers(&e.conn, &e.covers, &emit).unwrap(), 1);
    let s = library::summary(&e.conn, id).unwrap();
    assert_eq!(s.cover_kind, "first_page");
    assert_eq!(s.progress.unwrap().page_index, 2, "progresso preservado");
    let params: i64 = e.conn.query_row("SELECT cover_params FROM comics WHERE id = ?", [id], |r| r.get(0)).unwrap();
    assert_eq!(params, COVER_PARAMS_VERSION);
}

#[test]
fn settings_round_trip_and_validation() {
    let e = env();
    library::set_setting(&e.conn, "appearance.theme", &serde_json::json!("light")).unwrap();
    library::set_setting(&e.conn, "appearance.theme", &serde_json::json!("dark")).unwrap();
    let s = library::get_settings(&e.conn).unwrap();
    assert_eq!(s["appearance.theme"], "dark");
    assert!(library::set_setting(&e.conn, "chave inválida!", &serde_json::json!(1)).is_err());
    assert_eq!(import::duplicate_policy(&e.conn), DuplicatePolicy::Skip);
    library::set_setting(&e.conn, "library.duplicates", &serde_json::json!("allow")).unwrap();
    assert_eq!(import::duplicate_policy(&e.conn), DuplicatePolicy::Allow);
}

#[test]
fn import_job_cancellation() {
    let e = env();
    let paths: Vec<PathBuf> =
        (0..3).map(|i| make_cbz(&e.input(&format!("c{i}.cbz")), &as_files(&pages(1 + i)))).collect();
    let cancel = AtomicBool::new(true);
    let job = library::create_import_job(&e.conn).unwrap();
    let (counts, _, cancelled) = import::run_import(&e.conn, &e.covers, job, &paths, &cancel, &mut |_, _, _, _| {});
    assert!(cancelled);
    assert_eq!(counts.added, 0);
    let status: String = e.conn.query_row("SELECT status FROM import_jobs WHERE id = ?", [job], |r| r.get(0)).unwrap();
    assert_eq!(status, "cancelled");
}

// ---------------------------------------------------------------------------
// Pastas monitoradas (M06)
// ---------------------------------------------------------------------------

mod pastas {
    use super::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use prancha_core::core::Core;
    use prancha_core::folders::{self, FolderView, Timing};

    struct Watched {
        dir: tempfile::TempDir,
        core: Arc<Core>,
        root: PathBuf,
    }

    impl Drop for Watched {
        fn drop(&mut self) {
            self.core.folders.stop();
        }
    }

    impl Watched {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let core = Core::init(dir.path().join("dados"), Arc::new(|_, _| {})).unwrap();
            core.folders.set_timing(Timing { tick: Duration::from_millis(50), settle: Duration::from_millis(400), recheck: Duration::from_millis(100) });
            let root = dir.path().join("hqs");
            std::fs::create_dir_all(&root).unwrap();
            let root = import::canonical(&root).unwrap();
            Watched { dir, core: Arc::new(core), root }
        }

        fn add_folder(&self) {
            folders::add(&self.core.db(), &self.root, &self.core.paths.data_dir).unwrap();
        }

        /// Começa a observar e espera a primeira procura.
        fn start(&self) {
            let ready = self.core.folders.start(&self.core).unwrap();
            ready.recv_timeout(Duration::from_secs(30)).expect("primeira procura");
        }

        fn comic(&self, path: &Path) -> Option<(i64, bool)> {
            self.core
                .db()
                .query_row("SELECT id, missing FROM comics WHERE path = ?1", [path.to_string_lossy()], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))
                .ok()
        }

        fn path_of(&self, id: i64) -> (String, bool) {
            self.core.db().query_row("SELECT path, missing FROM comics WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))).unwrap()
        }

        fn count(&self) -> i64 {
            self.core.db().query_row("SELECT COUNT(*) FROM comics", [], |r| r.get(0)).unwrap()
        }

        fn view(&self) -> FolderView {
            self.core.folders.view(&self.core.db()).unwrap().remove(0)
        }
    }

    fn wait_until(what: &str, f: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("tempo esgotado esperando: {what}");
    }

    fn cbz_bytes(dir: &Path, seed: u8) -> Vec<u8> {
        let tmp = dir.join(format!("modelo-{seed}.cbz"));
        let pages = [("01.png", png(40, 60, seed)), ("02.png", png(40, 60, seed.wrapping_add(1))), ("03.png", png(40, 60, seed.wrapping_add(2)))];
        make_cbz(&tmp, &pages);
        let bytes = std::fs::read(&tmp).unwrap();
        std::fs::remove_file(&tmp).unwrap();
        bytes
    }

    #[test]
    fn folders_inside_the_app_data_or_another_watched_folder_are_refused() {
        let w = Watched::new();
        let data_sub = w.core.paths.data_dir.join("downloads");
        std::fs::create_dir_all(&data_sub).unwrap();
        assert_eq!(folders::add(&w.core.db(), &data_sub, &w.core.paths.data_dir).unwrap_err().code(), "invalid");
        let file = w.root.join("a.cbz");
        std::fs::write(&file, cbz_bytes(w.dir.path(), 1)).unwrap();
        assert_eq!(folders::add(&w.core.db(), &file, &w.core.paths.data_dir).unwrap_err().code(), "invalid");
        assert_eq!(folders::add(&w.core.db(), &w.dir.path().join("nao-existe"), &w.core.paths.data_dir).unwrap_err().code(), "folder_unavailable");

        let inner = w.root.join("marvel");
        std::fs::create_dir_all(&inner).unwrap();
        folders::add(&w.core.db(), &inner, &w.core.paths.data_dir).unwrap();
        assert_eq!(folders::add(&w.core.db(), &inner.join("."), &w.core.paths.data_dir).unwrap_err().code(), "exists");
        // A pasta de fora cobre a de dentro, que sai da lista.
        w.add_folder();
        let list = folders::list(&w.core.db()).unwrap();
        assert_eq!(list.iter().map(|f| f.path.clone()).collect::<Vec<_>>(), vec![w.root.clone()]);
        assert_eq!(folders::add(&w.core.db(), &inner, &w.core.paths.data_dir).unwrap_err().code(), "exists");

        // Parar de monitorar não tira as HQs da biblioteca.
        w.start();
        assert!(w.comic(&file).is_some());
        assert!(folders::remove(&w.core.db(), list[0].id).unwrap());
        w.core.folders.reload();
        assert!(w.comic(&file).is_some());
        assert!(folders::list(&w.core.db()).unwrap().is_empty());
    }

    #[test]
    fn files_enter_on_their_own_only_once_complete() {
        let w = Watched::new();
        let before = w.root.join("antes.cbz");
        std::fs::write(&before, cbz_bytes(w.dir.path(), 10)).unwrap();
        w.add_folder();
        w.start();
        // O que já estava na pasta entra na primeira procura, sem esperar.
        assert!(w.comic(&before).is_some(), "arquivo que já estava na pasta");
        assert!(w.view().last_scan_at.is_some());

        // Uma cópia aos poucos: só entra completa, e entra uma vez só.
        let bytes = cbz_bytes(w.dir.path(), 20);
        let copy = w.root.join("sub").join("novo.cbz");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        let third = bytes.len() / 3;
        std::fs::write(&copy, &bytes[..third]).unwrap();
        for end in [2 * third, bytes.len()] {
            std::thread::sleep(Duration::from_millis(150));
            assert!(w.comic(&copy).is_none(), "entrou pela metade");
            std::fs::write(&copy, &bytes[..end]).unwrap();
        }
        wait_until("cópia completa entrar", || w.comic(&copy).is_some());
        let (id, missing) = w.comic(&copy).unwrap();
        assert!(!missing);
        let pages: Option<i64> = w.core.db().query_row("SELECT page_count FROM comics WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(pages, Some(3));
        assert_eq!(w.count(), 2);
        let skips: i64 = w.core.db().query_row("SELECT COUNT(*) FROM library_folder_skips", [], |r| r.get(0)).unwrap();
        assert_eq!(skips, 0, "a versão pela metade não pode ficar anotada como problema");

        // Um aviso só junta as HQs novas, com a ação de abrir a HQ quando é uma.
        wait_until("aviso das HQs novas", || {
            w.core.db().query_row("SELECT title FROM notifications WHERE kind = 'folder_comics'", [], |r| r.get::<_, String>(0)).ok().as_deref() == Some("2 HQs novas na biblioteca")
        });
        let count: i64 = w.core.db().query_row("SELECT COUNT(*) FROM notifications WHERE kind = 'folder_comics'", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 1);
        let (category, title, body): (String, String, String) =
            w.core.db().query_row("SELECT category, title, body FROM notifications WHERE kind = 'folder_comics'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(category, "library");
        assert_eq!(title, "2 HQs novas na biblioteca");
        assert!(body.contains("Vieram das pastas monitoradas"), "{body}");
    }

    #[test]
    fn a_file_moved_inside_the_folder_keeps_its_progress_and_a_deleted_one_goes_missing() {
        let w = Watched::new();
        let first = w.root.join("volume 1.cbz");
        let second = w.root.join("volume 2.cbz");
        std::fs::write(&first, cbz_bytes(w.dir.path(), 30)).unwrap();
        std::fs::write(&second, cbz_bytes(w.dir.path(), 40)).unwrap();
        w.add_folder();
        w.start();
        let (id, _) = w.comic(&first).unwrap();
        library::save_progress(&w.core.db(), id, 1, 3, 0.0).unwrap();

        let moved = w.root.join("lidos").join("volume 1 (lido).cbz");
        std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
        std::fs::rename(&first, &moved).unwrap();
        wait_until("religar o arquivo movido", || w.path_of(id) == (moved.to_string_lossy().to_string(), false));
        let page: i64 = w.core.db().query_row("SELECT page_index FROM reading_progress WHERE comic_id = ?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(page, 1);
        assert_eq!(w.count(), 2);

        let (gone, _) = w.comic(&second).unwrap();
        std::fs::remove_file(&second).unwrap();
        wait_until("arquivo apagado ficar ausente", || w.path_of(gone).1);
        assert_eq!(w.view().missing, 1);
    }

    #[test]
    fn an_unreachable_folder_does_not_mark_its_comics_missing() {
        let w = Watched::new();
        let file = w.root.join("a.cbz");
        std::fs::write(&file, cbz_bytes(w.dir.path(), 50)).unwrap();
        w.add_folder();
        w.start();
        let (id, _) = w.comic(&file).unwrap();
        w.core.folders.stop();

        // A pasta de rede caiu ou o disco foi desconectado.
        let away = w.dir.path().join("hqs-desconectada");
        std::fs::rename(&w.root, &away).unwrap();
        assert_eq!(w.core.verify_files().unwrap(), (0, 0));
        assert!(!w.path_of(id).1);
        let view = w.view();
        assert!(!view.available);
        assert_eq!(view.comics, 1);

        // Com a observação ligada, a pasta que volta é procurada de novo.
        w.start();
        assert!(!w.view().available);
        assert!(!w.path_of(id).1);
        std::fs::rename(&away, &w.root).unwrap();
        wait_until("pasta voltar", || w.view().available);
        let later = w.root.join("b.cbz");
        std::fs::write(&later, cbz_bytes(w.dir.path(), 60)).unwrap();
        wait_until("arquivo novo na pasta que voltou", || w.comic(&later).is_some());
        assert!(!w.path_of(id).1);
    }

    #[test]
    fn repeated_and_broken_files_are_noted_and_read_again_only_when_they_change() {
        let w = Watched::new();
        let original = cbz_bytes(w.dir.path(), 70);
        std::fs::write(w.root.join("original.cbz"), &original).unwrap();
        std::fs::write(w.root.join("copia.cbz"), &original).unwrap();
        let broken = w.root.join("quebrado.cbz");
        std::fs::write(&broken, b"isto nao e um zip").unwrap();
        w.add_folder();
        w.start();
        assert_eq!(w.count(), 1);
        let seen = || -> Vec<(String, String, i64)> {
            let conn = w.core.db();
            let mut stmt = conn.prepare("SELECT path, status, seen_at FROM library_folder_skips ORDER BY path").unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
        };
        let first = seen();
        assert_eq!(first.iter().map(|(_, s, _)| s.as_str()).collect::<Vec<_>>(), vec!["duplicate", "failed"]);
        let view = w.view();
        assert_eq!(view.problem_count, 1);
        assert_eq!(view.problems[0].name, "quebrado.cbz");
        assert!(!view.problems[0].message.is_empty());

        // Procurar de novo não relê o que não mudou.
        w.core.folders.rescan(view.id);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(seen(), first);

        // Consertado, entra.
        std::fs::write(&broken, cbz_bytes(w.dir.path(), 80)).unwrap();
        wait_until("arquivo consertado entrar", || w.comic(&broken).is_some());
        wait_until("anotação do arquivo consertado sair", || seen().len() == 1);
        assert_eq!(w.view().problem_count, 0);
    }

    /// No Windows, um arquivo só na nuvem (atributo OFFLINE, como o OneDrive marca) não é lido.
    #[cfg(windows)]
    #[test]
    fn cloud_only_files_are_left_in_the_cloud() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW};
        let set = |path: &Path, attributes: u32| {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            assert_ne!(unsafe { SetFileAttributesW(wide.as_ptr(), attributes) }, 0, "atributo não aplicado");
        };
        let w = Watched::new();
        let file = w.root.join("nuvem.cbz");
        std::fs::write(&file, cbz_bytes(w.dir.path(), 90)).unwrap();
        set(&file, FILE_ATTRIBUTE_OFFLINE);
        w.add_folder();
        w.start();
        assert!(w.comic(&file).is_none());
        assert_eq!(w.view().cloud_only, 1);

        set(&file, FILE_ATTRIBUTE_NORMAL);
        w.core.folders.rescan(w.view().id);
        wait_until("arquivo baixado entrar", || w.comic(&file).is_some());
        // A contagem da tela sai no fim da rodada, um instante depois de a HQ entrar no banco.
        wait_until("contagem de arquivos na nuvem zerar", || w.view().cloud_only == 0);
    }
}

// ---------------------------------------------------------------------------
// Widgets do Android
// ---------------------------------------------------------------------------

#[test]
fn widgets_follow_the_files_being_read_and_keep_the_page_where_it_stopped() {
    use prancha_core::core::AppPaths;
    use prancha_core::widgets;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("dados");
    std::fs::create_dir_all(&data).unwrap();
    let paths = AppPaths::new(data.clone()).unwrap();
    assert!(widgets::refresh(&data).unwrap().is_empty());
    assert!(!widgets::folder(&paths).exists(), "sem banco, os widgets esperam o app abrir");

    let conn = db::open(&paths.db).unwrap();
    let mut ids = Vec::new();
    for (seed, name) in [(1, "Primeira #1.cbz"), (2, "Segunda.cbz")] {
        let file = make_cbz(&dir.path().join(name), &[("1.png", png(300, 400, seed)), ("2.png", png(300, 400, seed + 10)), ("3.png", png(300, 400, seed + 20))]);
        ids.push(import::process_one(&conn, &paths.covers, &file, DuplicatePolicy::Skip).comic_id.unwrap());
    }
    library::mark_opened(&conn, ids[0], 3).unwrap();
    library::save_progress(&conn, ids[0], 1, 3, 0.0).unwrap();

    assert!(widgets::refresh(&data).unwrap().is_empty(), "só obras das fontes têm capa para buscar");
    let shown = widgets::read(&paths);
    assert_eq!(shown.theme, "dark", "o padrão do app");
    assert_eq!(shown.reading.len(), 1);
    let work = &shown.reading[0];
    assert_eq!((work.work.as_str(), work.resume.as_str()), (format!("comic:{}", ids[0]).as_str(), format!("read:{}", ids[0]).as_str()));
    assert_eq!((work.page, work.pages), (2, 3));
    assert!(work.cover.as_ref().is_some_and(|cover| cover.is_file()));
    assert_eq!((shown.shelf.len(), shown.draw.len(), shown.moments.len()), (2, 2, 1));
    let panel = shown.panel.unwrap();
    assert!(panel.file.is_file());

    // Na mesma página, a imagem é a mesma; na seguinte, a anterior sai do disco.
    widgets::refresh(&data).unwrap();
    assert_eq!(widgets::read(&paths).panel.as_ref(), Some(&panel));
    library::save_progress(&conn, ids[0], 0, 3, 0.0).unwrap();
    widgets::refresh(&data).unwrap();
    let next = widgets::read(&paths).panel.unwrap();
    assert!(next.file.is_file() && next.file != panel.file && !panel.file.exists());

    // Um banco de outra versão fica para o app: os widgets continuam com o que tinham.
    let before = widgets::read(&paths);
    library::set_read_status(&conn, ids[0], "completed").unwrap();
    conn.pragma_update(None, "user_version", 9999).unwrap();
    widgets::refresh(&data).unwrap();
    assert_eq!(widgets::read(&paths), before);
}
