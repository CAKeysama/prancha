-- Pastas monitoradas (M06): arquivos novos nelas entram sozinhos na biblioteca.
-- Tirar uma pasta da lista só para de observar: as HQs dela continuam na biblioteca.
CREATE TABLE library_folders (
    id           INTEGER PRIMARY KEY,
    path         TEXT    NOT NULL UNIQUE,   -- caminho absoluto, como `import::canonical` devolve
    added_at     INTEGER NOT NULL,
    last_scan_at INTEGER                    -- fim da última procura completa
);

-- Arquivos das pastas monitoradas que não viraram HQ (conteúdo repetido ou arquivo que não abre).
-- `signature` é tamanho e data de modificação: enquanto não mudar, o arquivo não é lido de novo.
CREATE TABLE library_folder_skips (
    path      TEXT    PRIMARY KEY,
    signature TEXT    NOT NULL,
    status    TEXT    NOT NULL,             -- duplicate | failed
    message   TEXT,
    seen_at   INTEGER NOT NULL
);
