# M15. Marcadores de página

| | |
|---|---|
| Identificador | M15 |
| Status | `TESTING` (versão 0.30.0) |
| Prioridade | P2 |
| Complexidade | P |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M15](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

O Prancha guarda onde a leitura parou, mas não deixa marcar páginas para voltar depois: uma cena favorita, uma página dupla para mostrar a alguém, o ponto onde começa um arco. Quem queria isso anotava o número da página fora do app.

## 2. O que já existe e deve ser preservado

- O progresso de leitura (`reading_progress`, `chapter_progress`) e os quatro estados de leitura: marcar uma página não muda progresso nem estado.
- O vínculo entre capítulo baixado e HQ (`online_chapters.comic_id`) e a religação de arquivos movidos, que mantém o id da HQ.
- Os atalhos configuráveis do leitor: os salvos antes do recurso continuam valendo, e o novo entra com o padrão.
- O backup (M01) copia o banco: os marcadores entram nele sem nada a mais.

## 3. Como o Mihon resolve (referência)

O Mihon marca capítulos inteiros (bookmark no capítulo), não páginas, e filtra a lista por eles. Nada foi copiado: o Prancha marca páginas, de HQs locais e de capítulos, e mostra os marcadores no índice, nos detalhes e na página da obra.

## 4. Desenho

**Banco.** Migração `0015_bookmarks`: tabela `bookmarks` com `comic_id` ou `chapter_id` (exatamente um, por `CHECK`), `page_index` e `created_at`. Índices únicos parciais impedem a mesma página duas vezes. Apagar a HQ ou o capítulo apaga os marcadores dele (`ON DELETE CASCADE`).

**Onde o marcador fica.** `bookmarks::resolve` troca a HQ que veio do download de um capítulo pelo próprio capítulo. Assim:

- marcar lendo online e depois baixar mantém o marcador, e marcar lendo o arquivo baixado marca o capítulo;
- excluir o arquivo baixado da biblioteca não apaga nada (o capítulo continua);
- religar um arquivo movido não apaga nada (o id da HQ é o mesmo);
- se a obra sai da biblioteca e o arquivo baixado fica, o gatilho `bookmarks_follow_download` passa os marcadores do capítulo para a HQ antes de o capítulo sumir.

**Comandos.** `bookmarks_list(target)`, `bookmark_toggle(target, pageIndex)` (devolve se a página ficou marcada), `bookmark_remove(id)` e `series_bookmarks(id)`, com `target` = `{ kind: "comic" | "chapter", id }`. Os marcadores de capítulos de grupos escondidos (M13) ficam fora da lista da obra, como os capítulos.

**Leitor.** Cada trecho da leitura (`ReaderChapter.bookmark`) diz onde guardar: a HQ, ou cada capítulo da sequência. A tecla B (ação `bookmark`, configurável) marca ou desmarca a página atual, contada dentro do capítulo, e um aviso confirma ("Página 12 marcada."). A barra superior ganha um botão pressionável com o mesmo efeito. O índice de páginas mostra o marcador nas miniaturas e, no topo, a lista das páginas marcadas, que levam direto a elas.

**Listas.** Nos detalhes da HQ e na página da obra, uma seção "Marcadores" aparece quando há algum: cada página abre a leitura nela (rotas `reader` e `chapter` com `page`), e o X apaga o marcador. Na obra, os marcadores vêm agrupados por capítulo. Abrir por um marcador não mexe no progresso até a leitura andar. Uma página que já não existe (arquivo trocado por outro menor) abre na última.

## 5. Arquivos

`src-tauri/migrations/0015_bookmarks.sql`, `src-tauri/src/bookmarks.rs` (novo), `db.rs`, `commands.rs`, `lib.rs`; `src/domain/bookmarks.ts` (novo), `domain/reader.ts`, `domain/online.ts`, `domain/shortcuts.ts`, `services/api.ts`, `app/navigation.tsx`, `app/App.tsx`, `features/reader/useBookmarks.ts` e `BookmarkList.tsx` (novos), `ReaderScreen.tsx`, `ReaderPanels.tsx`, `ChapterReaderScreen.tsx`, `features/library/DetailsScreen.tsx`, `features/online/SeriesScreen.tsx`.

Sem dependência nova.

## 6. Critérios de aceitação

1. O marcador sobrevive à religação do arquivo e ao download do capítulo.
2. B marca e, de novo, desmarca; o botão e o índice mostram o estado.
3. Um marcador nos detalhes ou na obra abre a leitura naquela página.
4. Marcar não muda progresso nem estado de leitura.

## 7. Testes

Rust: unidade da forma do alvo vinda da interface; em `tests/backend.rs`, marcar, desmarcar, página negativa recusada, HQ inexistente, religação, remover duas vezes e a HQ removida levando os marcadores; em `tests/extensions.rs`, o marcador do capítulo seguindo o download, a HQ baixada marcando o capítulo, a exclusão do arquivo, o gatilho quando a obra sai da biblioteca, e grupos escondidos fora da lista da obra. Vitest: regras puras (`tests/unit/bookmarks.test.ts`, incluindo o atalho novo nos atalhos salvos antes), a tecla B com botão e índice, a lista nos detalhes abrindo o leitor na página, e a lista da obra por capítulo com remover e abrir.

Faltam: E2E no Windows e conferência visual com WebView2.

## 8. Desvios

- Sem nota no marcador: a auditoria não pedia, e um campo de texto pede mais tela. A coluna pode entrar depois sem quebrar nada.
- Em página dupla, B marca a primeira página da dupla na ordem de leitura, não as duas.
- Quem já tinha posto B em outra ação continua com ela (a ação mais antiga vence) e pode escolher outra tecla para marcar em Atalhos de teclado, nas Configurações.
