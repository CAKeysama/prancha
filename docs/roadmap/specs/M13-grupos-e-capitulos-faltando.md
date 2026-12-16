# M13. Grupos de tradução e capítulos faltando

| | |
|---|---|
| Identificador | M13 |
| Status | `TESTING` (versão 0.25.0) |
| Prioridade | P1 |
| Complexidade | M |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M13](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Em fontes como o MangaDex (pela ponte do Mihon), o mesmo capítulo aparece duas ou três vezes, uma por grupo de tradução, sem como saber de quem é cada um nem como esconder os outros. O leitor passa por todos ao seguir para o próximo, as contagens somam as repetições e o aviso de capítulo novo chega para cada grupo. Lacunas na numeração (capítulos que a fonte não tem) passam despercebidas.

## 2. O que já existe e deve ser preservado

- Os quatro estados de leitura por capítulo, o progresso e a sessão de leitura (`reading.rs`).
- A ordem de leitura informada pela fonte (`sort_order`) e "Marcar anteriores como lidos", que continua usando só ela.
- Os avisos de capítulos novos (deduplicados pelo id remoto) e o contador de novidades.
- O contrato das extensões WebAssembly (`prancha:source@1.0.0`), que não muda.

## 3. Como o Mihon resolve (referência)

Guarda o grupo (`scanlator`) em cada capítulo e uma lista de grupos excluídos por obra, que as contagens da biblioteca respeitam; o leitor pode pular duplicados; uma função conta capítulos faltando pela parte inteira dos números. Nada foi copiado: as regras abaixo são do Prancha.

## 4. Desenho

**Grupo.** Coluna `online_chapters.scanlator` (migração `0014_chapter_groups`). A ponte do Mihon pede `scanlator` ao Suwayomi; em branco vira "sem grupo". As extensões WebAssembly continuam sem grupo: acrescentar um campo ao `record chapter` quebraria as extensões já compiladas, então isso fica para uma versão nova da API (registrado em `docs/extensions/EXTENSION_API.md`).

**Esconder.** Tabela `series_hidden_groups (series_id, name)`, com `''` para "sem grupo". `series_set_hidden_groups` grava a lista inteira e recusa esconder todos os grupos com capítulos. Esconder não apaga nada: capítulo, progresso, estado, download e arquivo na biblioteca ficam; o capítulo só sai da lista da obra (`hidden`), das contagens (`chapterCount`, `chaptersRead`, "Continuar"), do contador de novidades, do aviso de capítulo novo e do próximo/anterior no leitor. Um capítulo escondido aberto de outro lugar (uma notificação antiga) ainda segue para o próximo à vista. A regra está numa expressão só, `sources::HIDDEN_SQL`.

**Tela da obra.** Com dois ou mais grupos (ou algum escondido), aparece a linha "Grupos:" com um botão por grupo (nome e quantidade de capítulos, `aria-pressed`); o último grupo à vista não pode ser escondido. Cada capítulo mostra o grupo na linha de detalhes. Um grupo escondido que sumiu da fonte continua na linha, para poder ser mostrado de novo.

**Capítulos faltando.** `missingChapters` (em `src/domain/online.ts`) usa os números dos capítulos à vista: só números (`12`, `12.5`; `Extra` não entra), pela parte inteira (o 16.5 não abre buraco), só entre o menor e o maior número da lista (nada "falta" antes do primeiro) e ignorando saltos de mais de 50, que costumam ser outra numeração (volume, temporada). A obra mostra "Faltam 2 capítulos (13–14)". No leitor, o começo do capítulo seguinte diz "A partir daqui: Capítulo 15 · Faltam 2 capítulos (13–14)"; para isso `chapter_open` devolve `number` e `nextNumber`.

## 5. Arquivos

`src-tauri/migrations/0014_chapter_groups.sql`, `src-tauri/src/db.rs`, `extensions/sources.rs` (`SourceChapter`, `HIDDEN_SQL`, `groups_of`, `set_hidden_groups`, `neighbors`, contagens), `extensions/suwayomi.rs`, `extensions/reading.rs`, `notifications.rs`, `commands.rs`, `lib.rs`; `src/domain/online.ts`, `src/domain/reader.ts`, `src/features/online/SeriesScreen.tsx`, `src/features/reader/ReaderScreen.tsx`, `src/services/api.ts`; `docs/extensions/EXTENSION_API.md`.

Sem dependência nova.

## 6. Critérios de aceitação

1. Esconder um grupo não apaga progresso nem estado de leitura.
2. O próximo capítulo e "Continuar" respeitam o filtro.
3. Capítulo novo de grupo escondido não conta como novidade nem gera aviso.
4. O capítulo 16.5 não conta como falta.
5. Obras com um grupo só não mostram o filtro.

## 7. Testes

Rust (`tests/extensions.rs`): obra com dois grupos intercalados e um capítulo sem grupo; esconder um grupo mantém o lido e a página guardada, tira os capítulos das contagens e do "Continuar", o próximo pula o grupo (inclusive partindo de um capítulo dele), capítulo novo do grupo escondido não conta nem entra no aviso, esconder todos é recusado e mostrar de novo devolve tudo; obra com um grupo só (ou nenhum) sem filtro. Unidade (`suwayomi.rs`): o grupo vindo da resposta real do Suwayomi, em branco e ausente. Vitest: o grupo na linha do capítulo, esconder pela linha de grupos, último grupo travado, "Faltam N capítulos" na obra e no começo do capítulo seguinte, as regras de números (decimais, `Extra`, saltos grandes).

Faltam: conferência visual no Windows com WebView2 e uma obra real do MangaDex com vários grupos.
