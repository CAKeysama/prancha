# M08. Pré-carregamento pela página atual

| | |
|---|---|
| Identificador | M08 |
| Status | `TESTING` (versão 0.23.0) |
| Prioridade | P1 |
| Complexidade | M |
| Depende de | M07 |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M08 e E5](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

O leitor pede ao WebView as duas próximas visões e a anterior, e o backend deixa 4 buscas de página por vez (`page_gate`), na ordem em que chegam. Uma página distante podia ocupar a vaga da que está na tela. Depois de um salto pela barra (da 3 para a 40), os pedidos das vizinhas antigas continuavam na fila na frente da página nova: a pessoa esperava páginas que não ia ver.

## 2. O que já existe e deve ser preservado

- No máximo 4 buscas de página ao mesmo tempo e o intervalo mínimo de cada fonte (`wait_turn`).
- `usePreload` cancela no WebView as vizinhas que deixaram de ser vizinhas e pede com `fetchPriority = "low"`.
- As páginas já gravadas no cache em disco (M07) não entram na fila.
- "Tentar de novo" numa página com erro.

## 3. Como o Mihon resolve (referência)

`HttpPageLoader` baixa a página escolhida sozinha, depois blocos de 5 em volta dela, e cancela o que saiu dos primeiros blocos ao trocar de página. O Prancha não copia o código: a fila daqui é escrita do zero e fica no backend, onde está a vaga disputada.

## 4. Desenho

**Fila por proximidade** (`extensions/page_queue.rs`, no lugar do `Gate` das páginas). Cada capítulo tem uma página em foco. Quando uma vaga abre, entra o pedido mais perto dela: a página em foco, depois as seguintes, e as anteriores valendo o dobro da distância. Sem foco, vale a ordem das páginas. Empates seguem a ordem de chegada.

**Quem desiste.** Quando o foco muda, os pedidos feitos antes da mudança que ficaram a mais de 4 páginas para trás ou 20 para frente saem da fila com `page_skipped` e nem chegam à fonte. Um pedido feito depois da última mudança nunca desiste: ele pode ter chegado antes do aviso do novo foco (a imagem da página 40 costuma ser pedida antes de o leitor avisar o salto). Pedidos que já estão na fonte terminam normalmente e ficam no cache em disco.

**Quem avisa o foco.** `open_chapter` marca a página onde a leitura começa. O leitor chama `chapter_focus` a cada página que passa (comando sem gravação).

**Mais páginas à frente nos capítulos online.** Como a fila atende a página na tela primeiro, o leitor de capítulos online pré-carrega 4 visões à frente em vez de 2 (`ReaderContent.preloadAhead`). As HQs da biblioteca não mudam.

**Imagem que falhou e depois chega.** Quando o visualizador recusa uma imagem e a segunda consulta do motivo a recebe sem erro, a página é pedida de novo uma vez antes de mostrar "Página indisponível". Isso cobre uma página da tela que a fila deixou para depois.

## 5. Arquivos

`src-tauri/src/extensions/page_queue.rs` (novo), `extensions/mod.rs`, `extensions/sources.rs` (`chapter_page`, `open_chapter`, `focus_page`), `core.rs` (`page_gate`), `commands.rs` (`chapter_focus`), `lib.rs`; `src/features/reader/ChapterReaderScreen.tsx`, `ReaderScreen.tsx`, `PageView.tsx`, `src/services/api.ts`.

Sem migração e sem dependência nova.

## 6. Critérios de aceitação

1. Abrir na página 30 entrega a 30 primeiro.
2. Depois de um salto da 3 para a 40, a 40 espera só uma busca em andamento, e as vizinhas antigas que ainda esperavam não chegam à fonte.
3. O intervalo mínimo da fonte e o limite de 4 buscas continuam valendo.

## 7. Testes

Unidade (`page_queue.rs`): ordem com foco (30, 31, 29, 33), salto com desistência, pedido feito depois do salto que não desiste, ordem sem foco. Integração (`tests/extensions.rs`, servidor com 250 ms de atraso): lendo a 3 com 10 pedidos, salto para a 40; 6 desistem, 4 terminam, só 5 pedidos chegam à fonte e o último é a 40 (cerca de 450 ms, contra cerca de 950 ms antes). Vitest: o leitor online avisa o foco ao abrir e ao virar e pré-carrega 4 páginas à frente e 1 atrás; a imagem recusada é pedida de novo uma vez antes do aviso.

## 8. Desvios

- O Mihon também limita o pré-carregamento do capítulo vizinho; aqui o próximo capítulo continua sendo aberto 5 páginas antes do fim, como antes.
- Os limites (4 para trás, 20 para frente) são constantes.

Faltam: o E2E e a conferência visual no Windows com WebView2.
