-- Histórico de leitura, para o Recap do ano. Datas em milissegundos Unix. Ver src/reading_log.rs.
--
-- Fica só neste aparelho. Não depende das obras, dos capítulos nem das HQs: tirar uma obra da biblioteca, trocar de
-- fonte ou apagar um arquivo não apaga o que já foi lido. `reading_sessions` continua sendo temporária (estado "Lendo").

-- A ficha da obra como era na última leitura.
-- work_key: ["série",extensão,fonte,obra] nas fontes, ["coleção",nome] nas HQs com série, ["arquivo",fingerprint] nas outras.
CREATE TABLE reading_works (
    id           INTEGER PRIMARY KEY,
    kind         TEXT    NOT NULL CHECK (kind IN ('series','comic')),
    work_key     TEXT    NOT NULL UNIQUE,
    title        TEXT    NOT NULL,
    author       TEXT,
    genres       TEXT    NOT NULL DEFAULT '[]',   -- JSON
    language     TEXT,
    source_name  TEXT,
    cover_url    TEXT,
    updated_at   INTEGER NOT NULL
);

-- Uma leitura: um capítulo (ou uma HQ) lido de uma vez. NULL é "não medido", nas leituras de antes desta tabela.
CREATE TABLE reading_log (
    id           INTEGER PRIMARY KEY,
    uid          TEXT    NOT NULL UNIQUE,         -- dado por quem mede: gravar de novo atualiza a mesma leitura
    work_id      INTEGER NOT NULL REFERENCES reading_works(id) ON DELETE CASCADE,
    item_key     TEXT    NOT NULL,                -- endereço do capítulo na fonte, ou fingerprint da HQ
    item_title   TEXT    NOT NULL,
    item_number  TEXT,
    started_at   INTEGER NOT NULL,
    ended_at     INTEGER NOT NULL,
    active_ms    INTEGER,                         -- tempo lendo, sem as pausas e sem a janela escondida
    pages        INTEGER,                         -- páginas diferentes que passaram pela tela
    page_count   INTEGER,
    finished     INTEGER NOT NULL DEFAULT 0 CHECK (finished IN (0,1)),
    mode         TEXT    CHECK (mode IN ('single','double','vertical','webtoon','guided')),
    platform     TEXT,                            -- windows, android, linux
    utc_offset   INTEGER                          -- minutos, para o dia e a hora de quem leu
);
CREATE INDEX idx_reading_log_work ON reading_log(work_id);
CREATE INDEX idx_reading_log_started ON reading_log(started_at);

-- O que ainda estava em reading_sessions, que guarda 180 dias.
INSERT INTO reading_works (kind, work_key, title, author, genres, language, source_name, cover_url, updated_at)
SELECT 'series', json_array('série', o.extension_id, o.source_id, o.remote_id), o.title, o.author, o.genres, o.language,
       (SELECT s.name FROM extension_sources s WHERE s.extension_id = o.extension_id AND s.source_id = o.source_id), o.cover_url, o.updated_at
  FROM online_series o
 WHERE EXISTS (SELECT 1 FROM reading_sessions r JOIN online_chapters c ON c.id = r.chapter_id WHERE c.series_id = o.id);
INSERT INTO reading_log (uid, work_id, item_key, item_title, item_number, started_at, ended_at, finished)
SELECT 'sessao-' || r.id, w.id, c.remote_id, c.title, c.number, r.started_at, max(r.started_at, coalesce(r.ended_at, r.last_activity_at)),
       coalesce(r.end_reason = 'completed', 0)
  FROM reading_sessions r
  JOIN online_chapters c ON c.id = r.chapter_id
  JOIN online_series o ON o.id = c.series_id
  JOIN reading_works w ON w.work_key = json_array('série', o.extension_id, o.source_id, o.remote_id);

-- O endereço de uma obra ou de um capítulo muda quando o número antigo do Suwayomi vira o endereço na fonte
-- (extensions/identity.rs): o histórico acompanha. Se a obra nova já tinha histórico, os dois se juntam.
CREATE TRIGGER reading_log_follows_series AFTER UPDATE OF extension_id, source_id, remote_id ON online_series
WHEN (OLD.extension_id, OLD.source_id, OLD.remote_id) <> (NEW.extension_id, NEW.source_id, NEW.remote_id)
BEGIN
    UPDATE reading_works SET work_key = json_array('série', NEW.extension_id, NEW.source_id, NEW.remote_id)
     WHERE work_key = json_array('série', OLD.extension_id, OLD.source_id, OLD.remote_id)
       AND NOT EXISTS (SELECT 1 FROM reading_works x WHERE x.work_key = json_array('série', NEW.extension_id, NEW.source_id, NEW.remote_id));
    UPDATE reading_log SET work_id = (SELECT x.id FROM reading_works x WHERE x.work_key = json_array('série', NEW.extension_id, NEW.source_id, NEW.remote_id))
     WHERE work_id = (SELECT x.id FROM reading_works x WHERE x.work_key = json_array('série', OLD.extension_id, OLD.source_id, OLD.remote_id));
    DELETE FROM reading_works WHERE work_key = json_array('série', OLD.extension_id, OLD.source_id, OLD.remote_id);
END;
CREATE TRIGGER reading_log_follows_chapter AFTER UPDATE OF remote_id ON online_chapters
WHEN OLD.remote_id <> NEW.remote_id
BEGIN
    UPDATE reading_log SET item_key = NEW.remote_id
     WHERE item_key = OLD.remote_id
       AND work_id = (SELECT w.id FROM reading_works w JOIN online_series o ON o.id = NEW.series_id
                       WHERE w.work_key = json_array('série', o.extension_id, o.source_id, o.remote_id));
END;
