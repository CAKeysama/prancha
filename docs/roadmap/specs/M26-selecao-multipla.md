# M26. Seleção múltipla e ações em lote

| | |
|---|---|
| Identificador | M26 |
| Status | `TESTING` (versão 0.14.0) |
| Prioridade | P2 |
| Complexidade | M |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M26](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Na biblioteca, cada ação (favoritar, marcar como concluída, pôr numa coleção, remover) é feita item por item, pelo menu de cada cartão. Organizar uma biblioteca grande vira trabalho repetitivo.

## 2. O que já existe e deve ser preservado

- O clique simples abre o item; "Ler", "Continuar" e o menu de cada item continuam iguais.
- O menu de cada HQ ainda é o único lugar que manda o arquivo para a Lixeira.
- Marcar como lido à mão não vai para o MyAnimeList (só a conclusão no leitor vai).
- A tela inicial não tem seleção.

## 3. Como o Mihon resolve (referência)

Toque longo entra num modo de seleção; há selecionar intervalo, inverter e selecionar tudo, e as ações em lote mudam categoria, marcam lido, baixam, apagam e migram. Nada foi copiado: no desktop o Prancha segue o padrão do Explorador de Arquivos, sem modo de seleção explícito.

## 4. Desenho

**Seleção.** Nas listas da biblioteca (Minha biblioteca, Favoritos, Recentes, coleções), Ctrl+clique liga e desliga um item sem abri-lo; Shift+clique seleciona do último item marcado até o clicado (com Ctrl, junta ao que já estava); Ctrl+A seleciona tudo o que está à vista; Esc limpa. Cada cartão e linha tem uma caixa de seleção que aparece ao passar o mouse ou focar e fica à vista enquanto há seleção; com Shift, ela também junta o intervalo. A seleção vale só para o que está na tela: o intervalo segue a ordem da lista filtrada, e mudar a pesquisa ou os filtros recomeça a seleção. Ctrl+A e Esc não agem dentro de campos de texto nem com uma janela ou menu aberto.

**Barra.** Com algo selecionado, uma barra fixa no pé da lista mostra "N itens selecionados" e Favoritar, Marcar como concluída, Adicionar à coleção (menu com as coleções), Baixar capítulos (só com obras online na seleção) e, em "Mais", Remover dos favoritos, Marcar como não lida e Remover da biblioteca. Remover pede confirmação com a contagem.

**Backend.** Um comando só, `library_batch(selection, action)` (`src-tauri/src/batch.rs`), com `selection = { comics, series }` e `action` em `favorite`, `read`, `addToCollection`, `remove` e `download`. Tudo numa transação: um item que sumiu ou uma coleção apagada desfazem a ação inteira, e a mensagem diz "Nada foi alterado". Marcar como lido usa as mesmas regras da marcação manual (`library::set_read_status` e `reading::set_read_in`), então nada entra na fila do MyAnimeList. Remover tira do catálogo e mantém os arquivos no disco; as obras online saem da biblioteca como em "Remover da biblioteca" de cada obra (`sources::forget_series_in`). Capas e páginas em memória são limpas depois da gravação. Baixar põe na fila os capítulos das obras que ainda não estão na biblioteca, sem os de grupos escondidos.

## 5. Arquivos

`src-tauri/src/batch.rs` (novo), `lib.rs`, `commands.rs`, `extensions/reading.rs` (`set_read_in`), `extensions/sources.rs` (`set_series_read_in`, `forget_series_in`, `remove_if_unused` público); `src/domain/library-selection.ts` (novo), `src/features/library/selection.tsx` (novo), `src/features/library/BatchBar.tsx` (novo), `LibraryScreen.tsx`, `ComicItem.tsx`, `src/services/api.ts`.

Sem dependência nova e sem migração.

## 6. Critérios de aceitação

1. Ação em lote é tudo ou nada.
2. Marcar lido em lote não envia ao MyAnimeList.
3. Remover pede confirmação com a contagem.
4. Shift+clique depois de filtrar seleciona só os visíveis.

## 7. Testes

Rust: unidade de como as ações chegam da interface; em `tests/extensions.rs`, favoritar, pôr em coleção e marcar como lido e não lido HQs e uma obra juntas (com a fila do MyAnimeList vazia), um item inexistente e uma coleção apagada que não mudam nada, remover que mantém os arquivos e tira a obra da biblioteca, e baixar que deixa de fora o grupo escondido. Vitest: intervalo nos dois sentidos e com referência escondida, separação entre HQs e obras, mensagens; na tela, Ctrl+clique, filtro que recomeça a seleção, Shift+clique só entre os visíveis, Favoritar com a seleção certa, Esc, Ctrl+A dentro e fora da pesquisa, remover com confirmação e a tela inicial sem seleção.

Faltam: E2E e conferência visual no Windows com WebView2.

## 8. Desvios

- Remover em lote não oferece mandar os arquivos para a Lixeira: mover vários arquivos não cabe numa transação (um pode falhar no meio). Quem quer apagar o arquivo usa o menu de cada HQ.
- Baixar em lote põe os capítulos na fila numa passada só, mas a fila de downloads não é transacional: se um capítulo sumir no meio, os anteriores já ficam na fila.
