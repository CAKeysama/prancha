-- Marcadores de página (M15). Um marcador aponta para uma HQ da biblioteca ou para um capítulo online, nunca os dois.
-- A HQ que veio do download de um capítulo marca o capítulo: assim o marcador sobrevive ao download, à exclusão do
-- arquivo baixado e à religação do arquivo (que mantém o id da HQ).
CREATE TABLE bookmarks (
    id         INTEGER PRIMARY KEY,
    comic_id   INTEGER REFERENCES comics(id) ON DELETE CASCADE,
    chapter_id INTEGER REFERENCES online_chapters(id) ON DELETE CASCADE,
    page_index INTEGER NOT NULL CHECK (page_index >= 0),
    created_at INTEGER NOT NULL,
    CHECK ((comic_id IS NULL) <> (chapter_id IS NULL))
);
CREATE UNIQUE INDEX idx_bookmarks_comic ON bookmarks(comic_id, page_index) WHERE comic_id IS NOT NULL;
CREATE UNIQUE INDEX idx_bookmarks_chapter ON bookmarks(chapter_id, page_index) WHERE chapter_id IS NOT NULL;

-- O capítulo sai do banco (a obra deixou a biblioteca) mas o arquivo baixado fica: os marcadores passam para a HQ.
CREATE TRIGGER bookmarks_follow_download BEFORE DELETE ON online_chapters
WHEN OLD.comic_id IS NOT NULL
BEGIN
    INSERT OR IGNORE INTO bookmarks (comic_id, page_index, created_at)
        SELECT OLD.comic_id, page_index, created_at FROM bookmarks WHERE chapter_id = OLD.id;
END;
