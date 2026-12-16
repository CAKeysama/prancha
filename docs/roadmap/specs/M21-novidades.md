# M21. Novidades em Notificações › Capítulos novos

| | |
|---|---|
| Identificador | M21 |
| Status | `TESTING` (versão 0.28.0) |
| Prioridade | P2 |
| Complexidade | M |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M21](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Capítulos novos aparecem como notificações agrupadas e na página de cada obra, mas não há uma lista única do que saiu para ler em sequência. Quem acompanha várias obras precisa abrir uma por uma.

## 2. O que já existe e deve ser preservado

- As notificações de capítulos novos, agrupadas e deduplicadas, continuam em "Todas as categorias", no sino e no Windows.
- Os quatro estados de leitura, a marcação manual (que não vai ao MyAnimeList) e a fila de downloads.
- Grupos de tradução escondidos (M13) não aparecem.

## 3. Como o Mihon resolve (referência)

A aba Atualizações lista os capítulos novos da biblioteca por dia, com filtros e ações em lote. Nada foi copiado: o Prancha não cria uma tela nova, transforma a categoria que já existe.

## 4. Desenho

**O que entra.** `extensions/chapter_feed.rs`: capítulos das obras da biblioteca (`IN_LIBRARY`) cujo `first_seen_at` é maior que o da primeira sincronização da obra (o histórico que já existia quando a obra foi guardada não é novidade), sem os de grupos escondidos, do mais recente para o mais antigo. Funciona também para o que chegou antes desta versão, porque `first_seen_at` já existia.

**Páginas.** `chapter_feed({ state, before, limit })` devolve `{ items, nextCursor }`. O cursor é o instante de chegada; os capítulos que chegaram juntos (a mesma sincronização) nunca ficam divididos entre duas páginas. `state` é `all`, `unread` ou `read`, pelo estado de leitura do capítulo.

**Tela.** Em Notificações, o filtro "Capítulos novos" mostra a lista de capítulos em vez dos avisos, por dia no fuso do computador ("Hoje", "Ontem", "domingo, 13 de dezembro"). O filtro de estado vira "Todos / Não lidos / Lidos" e vale para os capítulos. Cada linha tem a capa pequena (abre a obra), a obra, o capítulo, o grupo, a fonte e a hora, e as ações marcar como lido ou não lido, baixar (ou cancelar o download em curso) e Ler. Com "Não lidos", o capítulo marcado como lido sai da lista. J e K andam pelas linhas, Enter abre.

As colunas de um capítulo (`sources::chapter_columns`, `CHAPTER_JOINS`, `chapter_from_row`) saíram de `chapters_of` para a lista usar a mesma leitura, sem duplicar a regra de estado.

## 5. Arquivos

`src-tauri/src/extensions/chapter_feed.rs` (novo), `extensions/mod.rs`, `extensions/sources.rs`, `commands.rs`, `lib.rs`; `src/domain/chapter-feed.ts` (novo), `src/features/notifications/ChapterFeed.tsx` (novo), `NotificationsScreen.tsx`, `src/services/api.ts`.

Sem dependência nova e sem migração.

## 6. Critérios de aceitação

1. Agrupamento no fuso local.
2. Marcar lido manualmente não sincroniza com o MyAnimeList.
3. Com "só não lidos", o capítulo lido some.

## 7. Testes

Rust (`tests/extensions.rs`): a primeira sincronização não entra; o que chega depois aparece do mais recente ao mais antigo; grupo escondido e obra fora da biblioteca ficam de fora; marcar como lido à mão tira de "não lidos", põe em "lidos" e não enfileira nada para o MyAnimeList; páginas com limite 3 não dividem um lote de 2 capítulos. Vitest: rótulos de dia com 23h50 de ontem e 0h05 de hoje, outro ano, agrupamento e nome do capítulo; na tela, os grupos por dia, baixar, marcar como lido sem chamar o MyAnimeList, Ler, o filtro "Não lidos" que tira o capítulo lido, e J/K.

Faltam: E2E e conferência visual no Windows com WebView2.

## 8. Desvios

- Sem ações em lote nesta lista (o M26 cobre a biblioteca); as três ações por linha cobrem o fluxo de ler em sequência.
