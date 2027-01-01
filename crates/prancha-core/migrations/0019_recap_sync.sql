-- O histórico de leitura entra na conta: uma conta, um Recap. Ver src/sync/history.rs e docs/SINCRONIZACAO.md.
-- Sem conta, nada muda: as leituras só ficam anotadas como não enviadas.

-- Quando a leitura passou para outra obra ou ganhou outro endereço de capítulo. 0: nunca.
ALTER TABLE reading_log ADD COLUMN moved_at INTEGER NOT NULL DEFAULT 0;
-- Quantas mudanças ainda não subiram. 0: a nuvem está em dia.
ALTER TABLE reading_log ADD COLUMN unsent INTEGER NOT NULL DEFAULT 1;
CREATE INDEX idx_reading_log_unsent ON reading_log(started_at) WHERE unsent > 0;

-- 'sessao-12' (migração 0018) se repete em dois aparelhos. Com a hora, só é igual quando é a mesma leitura, como nas
-- cópias de um backup.
UPDATE reading_log SET uid = uid || '-' || started_at WHERE uid LIKE 'sessao-%';

CREATE TRIGGER reading_log_grew AFTER UPDATE OF ended_at, active_ms, pages, page_count, finished, mode ON reading_log
WHEN (old.ended_at, old.active_ms, old.pages, old.page_count, old.finished, old.mode) IS NOT (new.ended_at, new.active_ms, new.pages, new.page_count, new.finished, new.mode)
     AND (SELECT applying FROM sync_state) = 0
BEGIN
    UPDATE reading_log SET unsent = unsent + 1 WHERE id = new.id;
END;
CREATE TRIGGER reading_log_moved AFTER UPDATE OF work_id, item_key ON reading_log
WHEN (old.work_id, old.item_key) IS NOT (new.work_id, new.item_key) AND (SELECT applying FROM sync_state) = 0
BEGIN
    UPDATE reading_log SET unsent = unsent + 1, moved_at = CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER) WHERE id = new.id;
END;

-- O último `seq` do histórico recebido da nuvem.
ALTER TABLE sync_state ADD COLUMN history_cursor INTEGER NOT NULL DEFAULT 0;

-- As obras do histórico como a nuvem informou, pela chave delas lá.
CREATE TABLE sync_history_works (
    key   TEXT PRIMARY KEY,
    data  TEXT NOT NULL                              -- JSON como a nuvem devolve
) WITHOUT ROWID;

-- Leituras que chegaram antes da ficha da obra.
CREATE TABLE sync_history_waiting (
    uid   TEXT PRIMARY KEY,
    work  TEXT NOT NULL,
    data  TEXT NOT NULL
) WITHOUT ROWID;

-- O que a pessoa apagou: as leituras da obra que começaram até gone_at. A chave de zeros é o histórico todo.
CREATE TABLE sync_history_gone (
    key      TEXT    PRIMARY KEY,
    gone_at  INTEGER NOT NULL,
    sent     INTEGER NOT NULL DEFAULT 0 CHECK (sent IN (0,1))
) WITHOUT ROWID;
