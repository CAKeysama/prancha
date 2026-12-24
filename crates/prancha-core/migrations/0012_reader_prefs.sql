-- Modo e direção de leitura escolhidos para uma HQ da biblioteca ou uma obra das fontes.
-- NULL segue o padrão das configurações (`reader.mode`, `reader.direction`).
-- reader_mode: 'single' | 'double' | 'vertical' | 'webtoon'. reader_direction: 'ltr' | 'rtl'.
-- A importação grava 'rtl' quando o ComicInfo diz Manga=YesAndRightToLeft; a escolha da pessoa vale mais.
ALTER TABLE comics ADD COLUMN reader_mode TEXT;
ALTER TABLE comics ADD COLUMN reader_direction TEXT;
ALTER TABLE online_series ADD COLUMN reader_direction TEXT;
