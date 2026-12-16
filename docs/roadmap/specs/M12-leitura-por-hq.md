# M12. Modo e direção de leitura por HQ local

| | |
|---|---|
| Identificador | M12 (evolução de E6) |
| Status | `TESTING` (implementado com a recomendação da seção 8, confirmada pelo mantenedor em 2026-12-16) |
| Prioridade | P1 |
| Complexidade | P |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M12](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

- Obras online guardam o modo de exibição por obra (`online_series.reader_mode`, migração 0004; `saveMode` → `series_set_reader_mode` em `ChapterReaderScreen.tsx`). HQs locais não: em `ReaderScreen.tsx`, `chosenMode` é sempre `null` e trocar o modo no leitor muda o padrão global (`update("reader.mode", m)`).
- A direção (`reader.direction`) é só global, inclusive para obras online. Quem lê mangá e quadrinho ocidental alterna a direção à mão a cada troca.
- `formats/comicinfo.rs` não lê o campo `Manga` do ComicInfo, que diz quando a obra é da direita para a esquerda (`YesAndRightToLeft`).

## 2. O que já existe e deve ser preservado

- Detecção automática de páginas altas (`tall`) e `webtoonHint`, que escolhem `webtoon` quando a pessoa não escolheu nada.
- O modo por obra online e o comando `series_set_reader_mode`.
- Leitura Guiada: tem navegação própria e não é afetada.
- A sincronização do PR #53 decidiu sincronizar `reader_mode` por série; a direção por série deve seguir a mesma regra quando os dois se encontrarem (anotar no PR que chegar depois).

## 3. Como o Mihon resolve (referência)

`manga.user_reader_flags` guarda modo e orientação por obra, para qualquer obra; o padrão vem da fonte quando ela informa (`remote_reading_mode`). Desde 2026 o Mihon lê `Manga=YesAndRightToLeft` do ComicInfo das obras locais.

## 4. Desenho

**Banco (migração 0012):**

```sql
ALTER TABLE comics ADD COLUMN reader_mode TEXT;        -- NULL = segue o padrão global
ALTER TABLE comics ADD COLUMN reader_direction TEXT;   -- 'ltr' | 'rtl' | NULL
ALTER TABLE online_series ADD COLUMN reader_direction TEXT;
```

Conferir o número da migração contra os PRs em aberto antes de começar: o PR #53 também cria uma 0012. Quem entrar depois renumera.

**ComicInfo:** `ComicInfo` ganha `manga_rtl: bool` (verdadeiro só para `YesAndRightToLeft`, sem diferenciar maiúsculas). Na importação, se a HQ não tem direção escolhida e `manga_rtl` é verdadeiro, gravar `reader_direction = 'rtl'`. A importação não sobrescreve uma escolha da pessoa.

**Comandos:** `comic_set_reader_prefs(id, mode: Option<String>, direction: Option<String>)` e `series_set_reader_direction(id, direction)`. Validar os valores contra as listas fechadas de `ReaderMode` e `ReadingDirection`.

**Leitor (`ReaderScreen.tsx`):**

- `ReaderContent` ganha `chosenDirection` e `saveDirection`, como `chosenMode` e `saveMode`.
- HQ local passa `chosenMode = comic.reader_mode`, `chosenDirection = comic.reader_direction` e as duas funções de salvar.
- Direção efetiva: `chosenDirection ?? settings["reader.direction"]`.
- O atalho de inverter direção e o botão do painel passam a salvar na obra.
- No painel de configurações do leitor, abaixo de modo e direção, uma linha discreta: "Só nesta HQ · Usar como padrão" (o segundo grava o valor global).

**Detalhes da HQ:** mostrar "Leitura: da direita para a esquerda, página dupla" quando houver escolha própria, com "Voltar ao padrão".

## 5. Arquivos

`src-tauri/migrations/0012_reader_prefs.sql`, `src-tauri/src/db.rs` (lista de migrações), `src-tauri/src/formats/comicinfo.rs`, `src-tauri/src/import.rs`, `src-tauri/src/library.rs` (ler e gravar), `src-tauri/src/extensions/sources.rs` (direção por série), `src-tauri/src/commands.rs`, `src/features/reader/ReaderScreen.tsx`, `src/features/reader/ChapterReaderScreen.tsx`, `src/features/reader/ReaderPanels.tsx`, `src/features/library/DetailsScreen.tsx`, `src/services/api.ts`, `docs/ARCHITECTURE.md`.

## 6. Critérios de aceitação

1. Mudar o modo ou a direção numa HQ local vale só para ela; reabrir a HQ mantém a escolha; outra HQ segue o padrão.
2. "Usar como padrão" muda o global e não mexe nas escolhas por HQ.
3. CBZ com `Manga=YesAndRightToLeft` importado abre da direita para a esquerda sem a pessoa escolher.
4. Uma escolha manual vence o ComicInfo, inclusive depois de reimportar.
5. Obras online guardam direção por série, como já guardam o modo.
6. Detecção de páginas altas continua escolhendo `webtoon` quando não há escolha.

## 7. Testes

Rust: migração em banco com dados; `comicinfo::parse` com `YesAndRightToLeft`, `Yes`, `No`, ausente e caixa trocada; importação grava a direção só sem escolha prévia; comandos recusam valores fora da lista. Unitários (`reading-ui.test.tsx`): direção efetiva por HQ, atalho salva na obra, "Usar como padrão". E2E: abrir HQ de teste com ComicInfo de mangá e conferir a ordem das páginas. Validação visual no Windows: painel do leitor e detalhes da HQ.

## 8. Decisão de comportamento para o mantenedor

Hoje trocar o modo dentro de uma HQ local muda o padrão de todas. Com M12 passa a valer só para a HQ, com "Usar como padrão" ao lado. É a mudança que dá sentido ao item, e alinha o local ao que o online já faz. Alternativa: manter o comportamento atual e oferecer "Só nesta HQ" como opção. Recomendação: a primeira.
