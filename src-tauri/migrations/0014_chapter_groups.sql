-- Grupos de tradução dos capítulos online (M13).
-- `scanlator` vem da fonte (pela ponte do Mihon); NULL quando a fonte não informa.
ALTER TABLE online_chapters ADD COLUMN scanlator TEXT;

-- Grupos escondidos numa obra. '' é "sem grupo". Esconder não apaga capítulo, progresso nem estado de leitura:
-- os capítulos só saem da lista, das contagens, do próximo capítulo e dos avisos de capítulo novo.
CREATE TABLE series_hidden_groups (
    series_id INTEGER NOT NULL REFERENCES online_series(id) ON DELETE CASCADE,
    name      TEXT    NOT NULL,
    PRIMARY KEY (series_id, name)
);
