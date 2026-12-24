# Backlog de implementação: evolução a partir do Mihon

Tarefas técnicas que saíram da [auditoria Mihon → Prancha](../audits/MIHON_COMPARISON.md). A ordem e as etapas estão no [roadmap](MIHON_EVOLUTION.md). Cada item vira um PR próprio.

## Como manter este arquivo

- Quem começa um item muda o status para `VALIDATING`, confere de novo os arquivos citados (o código pode ter mudado) e só então passa para `IN_PROGRESS`.
- O PR que entrega o item muda o status para `TESTING` e, depois do merge, para `COMPLETED`, com o número do PR e a versão.
- Uma decisão que muda prioridade ou escopo é registrada no item, com a data.
- Se o PR #51 (monorepo) entrar antes de um item, os caminhos mudam: `src-tauri/` e `src/` passam para `apps/desktop/` e parte do Rust para `crates/prancha-core/`. Conferir na etapa `VALIDATING`.

**Status permitidos:** `NOT_STARTED`, `VALIDATING`, `READY` (especificação pronta), `IN_PROGRESS`, `BLOCKED`, `TESTING`, `COMPLETED`.

**Estado atual** (o que o Prancha tem hoje): EXISTENTE, PARCIAL, AUSENTE. **Prioridade:** P0 a P3. **Complexidade:** P, M, G, GG.

## Resumo

| ID | Item | Estado atual | Prioridade | Complexidade | Depende de | Status |
|---|---|---|---|---|---|---|
| M02 | Observabilidade: logs, tela de falha, relatório (inclui A2) | PARCIAL | P0 | P | — | `TESTING` |
| M01 | Backup e restauração (inclui A7) | AUSENTE | P0 | M | M02 | `TESTING` |
| M03 | Downloads resilientes | PARCIAL | P1 | P | M02 | `TESTING` |
| M20 | AVIF na leitura online e nos downloads | PARCIAL | P1 | P | — | `TESTING` |
| M12 | Modo e direção de leitura por HQ local | PARCIAL | P1 | P | — | `TESTING` |
| M10 | Clique por zonas e arrastar com zoom | AUSENTE | P1 | P | — | `TESTING` |
| M18 | Aviso de atualização de extensões | PARCIAL | P2 | P | — | `TESTING` |
| M09 | Filtros, ordenação e pesquisa persistidos | PARCIAL | P1 | M | — | `TESTING` |
| M07 | Cache em disco das páginas online | PARCIAL | P1 | M | — | `TESTING` |
| M08 | Pré-carregamento pela página atual | PARCIAL | P1 | M | M07 | `TESTING` |
| M06 | Pastas monitoradas | AUSENTE | P1 | M | M02 | `TESTING` |
| M13 | Grupos de tradução e capítulos faltando | AUSENTE | P1 | M | — | `TESTING` |
| M24 | Aviso de obra parecida ao guardar | AUSENTE | P2 | P | — | `TESTING` |
| M26 | Seleção múltipla e ações em lote | AUSENTE | P2 | M | — | `TESTING` |
| M21 | Novidades na tela de notificações | PARCIAL | P2 | M | — | `TESTING` |
| E8 | Impressão digital das extensões Mihon no desktop | PARCIAL | P2 | M | PR #51 | `BLOCKED` |
| M11 | Ajustes de imagem no leitor | AUSENTE | P2 | M | M12 | `IN_PROGRESS` |
| M15 | Marcadores | AUSENTE | P2 | P | — | `TESTING` |
| M17 | Preferências e filtros das fontes | PARCIAL | P2 | M | — | `NOT_STARTED` |
| M30 | Integração com o Windows | AUSENTE | P2 | M | — | `NOT_STARTED` |
| A1 | Fila única de tarefas em segundo plano | AUSENTE | P1 | M | M02, M03 | `NOT_STARTED` |
| M04 | Verificação periódica e inteligente | PARCIAL | P1 | G | A1 | `NOT_STARTED` |
| M19 | Downloads automáticos e limpeza após ler | AUSENTE | P2 | M | M04 | `NOT_STARTED` |
| M16 | Migração entre fontes | AUSENTE | P2 | G | M24 | `TESTING` (0.17.0) |
| A5 | Dividir `commands.rs` por área | — | P3 | P | — | `NOT_STARTED` |
| A3 | Conexões SQLite só de leitura | — | P3 | M | medição | `NOT_STARTED` |
| A4 | Modelo unificado local e online | — | P2 | GG | M01 | `NOT_STARTED` |
| M05 | Séries locais e próximo volume | PARCIAL | P1 | G | A4 (ou versão reduzida) | `NOT_STARTED` |
| M14 | Histórico e estatísticas | PARCIAL | P2 | M | A4 | `NOT_STARTED` |
| M27 | Calendário de lançamentos | AUSENTE | P3 | M | M04, M21 | `NOT_STARTED` |
| M22 | AniList | AUSENTE | P3 | G | — | `NOT_STARTED` |
| M23 | Modo anônimo | AUSENTE | P3 | P | — | `NOT_STARTED` |
| M25 | Rolagem automática | AUSENTE | P3 | P | — | `NOT_STARTED` |
| M28 | Configurações em dois painéis | PARCIAL | P3 | P | — | `NOT_STARTED` |
| M29 | Salvar página, copiar e usar como capa | AUSENTE | P3 | P | — | `NOT_STARTED` |
| A6 | Cabeçalhos de cache no protocolo | EXISTENTE | — | — | — | `COMPLETED` (já existia; ver revalidação) |

E1–E12 (funcionalidades existentes que evoluem) estão distribuídas nos itens acima: E1 → M09, E2 → regras de coleção em M04 e M19, E3 → M04, E4 → M03, E5 → M07 e M08, E6 → M12, E7 → M16 e M24, E8 → item E8, E9 → item E9 abaixo, E10 → M21, E11 → M24 e M06, E12 → M10 e M28.

## Primeira sequência (especificações prontas)

### M02. Observabilidade

- **Descrição:** logger do backend em arquivo com rotação, registro de pânicos, limites de erro do React (raiz, tela, leitor), registro de erros da interface, relatório de diagnóstico copiável, aviso de sessão interrompida, grupo Diagnóstico nas configurações, filtro de dados pessoais.
- **Estado atual:** PARCIAL. 36 chamadas de log sem logger; sem limite de erro no React; a telemetria (opcional) já conta erros sem texto e saídas inesperadas.
- **Prioridade / complexidade:** P0 / P.
- **Dependências:** nenhuma.
- **Arquivos:** `src-tauri/Cargo.toml`, `src-tauri/src/diagnostics.rs` (novo), `lib.rs`, `commands.rs`, `extensions/sources.rs`; `src/components/ErrorBoundary.tsx` (novo), `src/services/diagnostics.ts` (novo), `src/services/api.ts`, `src/main.tsx`, `src/app/App.tsx`, `src/features/reader/PageView.tsx`, configurações; `docs/PRIVACIDADE.md`, `docs/ARCHITECTURE.md`.
- **Critérios de aceitação e testes:** [especificação, seções 8 e 9](specs/M02-observabilidade.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2). A conferência da rotação de arquivos fica para o E2E no Windows, como a especificação prevê.

### M01. Backup e restauração

- **Descrição:** cópias automáticas do banco antes de cada migração e diárias; backup portátil `.prancha-backup` (ZIP com manifesto e cópia limpa do banco); restauração validada, com prévia, cópia dos dados atuais e aplicação no reinício.
- **Estado atual:** AUSENTE.
- **Prioridade / complexidade:** P0 / M.
- **Dependências:** M02.
- **Arquivos:** `src-tauri/src/backup.rs` (novo), `db.rs`, `lib.rs`, `commands.rs`; configurações (Armazenamento); `src/services/api.ts`; `docs/PRIVACIDADE.md`, `docs/ARCHITECTURE.md`.
- **Critérios de aceitação e testes:** [especificação, seções 6 e 7](specs/M01-backup.md). Quatro decisões abertas na seção 9.
- **Status:** `TESTING` (versão 0.14.0; decisões da seção 9 confirmadas pelo mantenedor em 2026-12-15; falta o E2E e a conferência visual no Windows com WebView2).

### M03. Downloads resilientes

- **Descrição:** manter as páginas baixadas quando o download falha, até 3 tentativas por página só para erros transitórios, conferência de espaço em disco, páginas salvas visíveis na tela Downloads.
- **Estado atual:** PARCIAL. Retomada só depois de pausa; "tentar de novo" manual recomeça do zero.
- **Prioridade / complexidade:** P1 / P.
- **Dependências:** M02.
- **Arquivos:** `src-tauri/src/extensions/downloads.rs`, `net.rs` (`Retry-After`), `backup.rs` (espaço livre compartilhado; a feature de `windows-sys` já veio no M01), `src/features/online/DownloadsScreen.tsx`, `docs/ARCHITECTURE.md`, `docs/TEST_REPORT.md`.
- **Critérios de aceitação e testes:** [especificação, seções 6 e 7](specs/M03-downloads-resilientes.md).
- **Status:** `TESTING` (versão 0.14.0; falta rodar o E2E e a conferência visual no Windows com WebView2).

### M20. AVIF

- **Descrição:** reconhecer AVIF e validar pelas dimensões do cabeçalho, sem decodificar, na leitura online, no download e no CBZ.
- **Estado atual:** PARCIAL. HQs locais com AVIF já funcionam; online e download recusam.
- **Prioridade / complexidade:** P1 / P.
- **Dependências:** nenhuma.
- **Arquivos:** `src-tauri/src/extensions/downloads.rs`, `src-tauri/src/extensions/sources.rs`, `src-tauri/src/covers.rs` (`validate_page`, `avif_dimensions`), `docs/extensions/COMPATIBILITY.md`.
- **Critérios de aceitação e testes:** [especificação, seções 5 e 6](specs/M20-avif.md).
- **Status:** `TESTING` (versão 0.14.0; falta rodar o E2E e a conferência visual no Windows com WebView2).

### M12. Modo e direção por HQ local

- **Descrição:** modo e direção guardados por HQ local e direção por obra online; direção inicial vinda do ComicInfo (`Manga=YesAndRightToLeft`); "Usar como padrão" no painel do leitor.
- **Estado atual:** PARCIAL. Modo por obra só no online; direção só global.
- **Prioridade / complexidade:** P1 / P.
- **Dependências:** nenhuma. Coordenar o número da migração com o PR #53.
- **Arquivos:** migração 0012, `db.rs`, `formats/comicinfo.rs`, `import.rs`, `library.rs`, `extensions/sources.rs`, `commands.rs`; `ReaderScreen.tsx`, `ChapterReaderScreen.tsx`, `ReaderPanels.tsx`, `DetailsScreen.tsx`, `api.ts`.
- **Critérios de aceitação e testes:** [especificação, seções 6 e 7](specs/M12-leitura-por-hq.md). Decisão de comportamento na seção 8.
- **Status:** `TESTING` (versão 0.14.0, com a recomendação da seção 8, confirmada pelo mantenedor em 2026-12-16; falta o E2E e a conferência visual no Windows com WebView2).

### M10. Clique por zonas e arrastar com zoom

- **Descrição:** zonas laterais viram a página (respeitando a direção) e o centro alterna os controles, opção desligada por padrão; arrastar move a página com zoom; duplo clique alterna ajuste e 100%.
- **Estado atual:** AUSENTE.
- **Prioridade / complexidade:** P1 / P.
- **Dependências:** nenhuma (depois de M12, que mexe no mesmo painel).
- **Arquivos:** `src/domain/settings.ts`, `src/domain/settings-search.ts`, `src/features/reader/Views.tsx`, `ReaderScreen.tsx`, `ReaderPanels.tsx`, `SettingsScreen.tsx`.
- **Critérios de aceitação e testes:** [especificação, seções 6 e 7](specs/M10-zonas-de-clique.md). O que mudou na implementação está na seção 8.
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2, com mouse e touchpad).

## Etapa 1, restante

### M18. Aviso de atualização de extensões

- **Descrição:** notificação agrupada quando extensões instaladas têm versão nova, contador no item Extensões da navegação, "Atualizar todas".
- **Estado atual:** PARCIAL. `update_available` já é calculado em `extensions/repository.rs`; só aparece na tela Extensões. A notificação `update_available` existente é do app.
- **Prioridade / complexidade:** P2 / P. **Dependências:** nenhuma.
- **Arquivos:** `src-tauri/src/notifications.rs` (novo `Kind`), `extensions/repository.rs`, `src/features/online/ExtensionsScreen.tsx`, barra lateral.
- **Critérios de aceitação:** um aviso para N extensões; nada para extensões incompatíveis; "Atualizar todas" mantém a verificação de assinatura e isola a falha de uma extensão.
- **Testes:** Rust para o agrupamento e o filtro de incompatíveis; unitário do contador. Detalhes na [especificação](specs/M18-aviso-de-extensoes.md).
- **Status:** `TESTING` (versão 0.14.0; falta a conferência visual no Windows com WebView2). "Atualizar todas" deixa de fora, para a revisão uma a uma, as versões que pedem permissões novas.

## Etapa 2

### M09. Filtros, ordenação e pesquisa persistidos

- **Descrição:** filtros de três estados (incluir, excluir, ignorar), ordenação e filtro lembrados entre sessões, pesquisa com campos (`autor:`, `status:`, `-palavra`).
- **Estado atual:** PARCIAL. `list_comics` filtra só por inclusão; `filterMemory` em `LibraryScreen.tsx` guarda só na sessão.
- **Prioridade / complexidade:** P1 / M. **Dependências:** nenhuma.
- **Arquivos:** `src-tauri/src/library.rs`, `src/features/library/LibraryScreen.tsx`, `src/domain/types.ts`, `src/domain/settings.ts`, parser novo em `src/domain/`.
- **Critérios de aceitação:** excluir funciona em cada filtro; escolha sobrevive a reiniciar; campo desconhecido vira texto livre.
- **Testes:** parser por tabela; `list_comics` por combinação; biblioteca gerada de 20 mil itens com consulta abaixo de 100 ms (medido: 9 ms).
- **Especificação:** [M09-filtros-persistidos.md](specs/M09-filtros-persistidos.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2).

### M07. Cache em disco das páginas online

- **Descrição:** `cache/online/<capítulo>/<índice>` com validade de 24 h e limite de tamanho (padrão 1 GB); `chapter_page` lê do cache antes da rede; o download aproveita o cache.
- **Estado atual:** PARCIAL. O protocolo já manda `Cache-Control` (cache do WebView2 durante a sessão), mas nada fica em disco entre sessões nem serve o download.
- **Prioridade / complexidade:** P1 / M. **Dependências:** nenhuma (A6 já existia).
- **Arquivos:** `src-tauri/src/extensions/sources.rs`, `extensions/downloads.rs`, `pages.rs`, tela de armazenamento.
- **Critérios de aceitação:** segunda leitura e download depois de ler sem requisição; validade e limite respeitados; obra bloqueada apaga o cache dela.
- **Testes:** servidor local que conta pedidos; expiração; descarte do mais antigo.
- **Especificação:** [M07-cache-de-paginas-online.md](specs/M07-cache-de-paginas-online.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2).

### M08. Pré-carregamento pela página atual

- **Descrição:** carregar primeiro a página aberta e depois blocos a partir dela, cancelando pedidos longe da posição.
- **Estado atual:** PARCIAL. `usePreload` e vizinhos fixos em `ReaderScreen.tsx`; ordem do capítulo.
- **Prioridade / complexidade:** P1 / M. **Dependências:** M07.
- **Arquivos:** `src/features/reader/PageView.tsx`, `ReaderScreen.tsx`, `Views.tsx`, `src-tauri/src/extensions/sources.rs`.
- **Critérios de aceitação:** abrir na página 30 entrega a 30 primeiro; intervalo da fonte respeitado.
- **Testes:** servidor local com atraso; salto da 3 para a 40.
- **Especificação:** [M08-pre-carregamento.md](specs/M08-pre-carregamento.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2).

### M06. Pastas monitoradas

- **Descrição:** pastas da biblioteca observadas; arquivos novos entram sozinhos, movidos são religados, removidos ficam ausentes.
- **Estado atual:** AUSENTE (limitação 2 de `docs/IMPLEMENTATION_PLAN.md`). A importação já tem fila, deduplicação e religação.
- **Prioridade / complexidade:** P1 / M. **Dependências:** M02. Dependência nova `notify` (justificar no PR).
- **Arquivos:** `src-tauri/src/import.rs`, módulo novo de observação, migração `library_folders`, configurações.
- **Critérios de aceitação:** arquivo copiado aos poucos só entra completo; pasta de rede desconectada não marca tudo como ausente; arquivo do OneDrive só na nuvem não é baixado à força.
- **Testes:** [especificação, seção 8](specs/M06-pastas-monitoradas.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2, com uma pasta do OneDrive e uma de rede reais).

### M13. Grupos de tradução e capítulos faltando

- **Descrição:** mostrar, filtrar e esconder grupos; apontar lacunas na numeração.
- **Estado atual:** AUSENTE. `online_chapters` não tem grupo; `suwayomi.rs` descarta o campo.
- **Prioridade / complexidade:** P1 / M. **Dependências:** nenhuma; muda a API de extensões (campo opcional).
- **Arquivos:** WIT e `extensions/runtime.rs`, `extensions/suwayomi.rs`, migração, `extensions/sources.rs`, `extensions/reading.rs`, `src/features/online/SeriesScreen.tsx`, `docs/extensions/EXTENSION_API.md`.
- **Critérios de aceitação:** esconder um grupo não apaga progresso; próximo capítulo respeita o filtro; capítulo 16.5 não conta como falta.
- **Testes:** [especificação, seção 7](specs/M13-grupos-e-capitulos-faltando.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2, com uma obra real de vários grupos). Desvio: o grupo vem só da ponte do Mihon; o contrato WebAssembly não muda, porque um campo novo no `record chapter` quebraria as extensões compiladas.

### M24. Aviso de obra parecida ao guardar

- **Descrição:** ao guardar obra online, avisar se já existe na biblioteca por título normalizado ou id do MyAnimeList.
- **Estado atual:** AUSENTE para obras online (a importação local já trata duplicatas por impressão BLAKE3).
- **Prioridade / complexidade:** P2 / P. **Dependências:** nenhuma.
- **Arquivos:** `src-tauri/src/extensions/sources.rs`, `src/features/online/SeriesScreen.tsx`.
- **Critérios de aceitação:** título vazio não casa com tudo; o aviso nunca bloqueia.
- **Testes:** caixa diferente, id MAL igual com títulos diferentes. Detalhes na [especificação, seção 7](specs/M24-obra-parecida.md).
- **Status:** `TESTING` (versão 0.14.0; falta a conferência visual no Windows com WebView2). O aviso fica na página da obra, não num diálogo ao guardar, e também aponta HQs locais da mesma série.

### M26. Seleção múltipla e ações em lote

- **Descrição:** Ctrl+clique, Shift+clique, Ctrl+A e Esc na biblioteca; barra de ações com coleção, favorito, marcar lido, baixar, remover.
- **Estado atual:** AUSENTE.
- **Prioridade / complexidade:** P2 / M. **Dependências:** nenhuma.
- **Arquivos:** `src/features/library/LibraryScreen.tsx`, `ComicItem.tsx`, comandos em lote em `commands.rs` e `library.rs`.
- **Critérios de aceitação:** ação em lote é tudo ou nada; marcar lido em lote não envia ao MyAnimeList; remover pede confirmação com a contagem.
- **Testes:** Shift+clique depois de filtrar seleciona só os visíveis. Detalhes na [especificação, seção 7](specs/M26-selecao-multipla.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2). Desvios: remover em lote não manda arquivos para a Lixeira, e baixar em lote não é transacional (seção 8 da especificação).

### M21. Novidades na tela de notificações

- **Descrição:** Notificações › Capítulos vira lista por dia com abrir, marcar lido e baixar, e filtro "só não lidos".
- **Estado atual:** PARCIAL. Notificações agrupadas e deduplicadas já existem e são preservadas.
- **Prioridade / complexidade:** P2 / M. **Dependências:** nenhuma.
- **Arquivos:** `src-tauri/src/notifications.rs`, `src/features/notifications/NotificationsScreen.tsx`.
- **Critérios de aceitação:** agrupamento no fuso local; marcar lido manualmente não sincroniza com o MAL.
- **Testes:** os da auditoria (M21). Detalhes na [especificação, seção 7](specs/M21-novidades.md).
- **Status:** `TESTING` (versão 0.14.0; falta o E2E e a conferência visual no Windows com WebView2). Sem ações em lote nesta lista.

### E8. Impressão digital das extensões Mihon no desktop

- **Descrição:** guardar a impressão do certificado da extensão Mihon na primeira instalação e bloquear com aviso se mudar numa atualização (o PR #51 já faz isso no Android).
- **Estado atual:** PARCIAL. Extensões próprias têm Ed25519 (preservar); pela ponte Suwayomi não há checagem (ADR 0002).
- **Prioridade / complexidade:** P2 / M. **Dependências:** PR #51.
- **Arquivos:** `src-tauri/src/extensions/suwayomi.rs`, `extensions/install.rs`, `ExtensionsScreen.tsx`, ADR novo.
- **Critérios de aceitação:** certificado diferente bloqueado com explicação; primeira instalação pede confiança uma vez.
- **Testes:** pacote assinado com outra chave.
- **Status:** `BLOCKED` até o PR #51 ser mesclado: a leitura do certificado das extensões Mihon está no código do Android desse PR, e duplicá-la no desktop antes dele criaria duas versões da mesma regra.

### M11, M15, M17, M30

| ID | Descrição | Estado atual | Arquivos principais | Critério de aceitação central | Status |
|---|---|---|---|---|---|
| M11 | Painel "Imagem" no leitor: fundo, cortar margens, dividir páginas largas, brilho, tons de cinza, inverter | AUSENTE | `PageView.tsx`, `ReaderPanels.tsx`, comando de análise de margens | Filtros não afetam capas nem a Leitura Guiada | `IN_PROGRESS` (parte 1, fundo e filtros, em `TESTING` na 0.14.0; [especificação](specs/M11-ajustes-de-imagem.md)) |
| M15 | Marcadores por página (tecla B) | AUSENTE | migração `bookmarks`, leitor, detalhes | Marcador sobrevive à religação do arquivo e ao download do capítulo | `TESTING` (0.14.0; [especificação](specs/M15-marcadores.md)) |
| M17 | Filtros das fontes no Explorar e preferências das fontes Mihon | PARCIAL | `ExploreScreen.tsx`, `extensions/suwayomi.rs` | Cada tipo de filtro vai e volta pela ponte; valores inválidos recusados | `NOT_STARTED` |
| M30 | Associação de arquivos, instância única, `prancha://` com confirmação, Jump List | AUSENTE | `tauri.conf.json`, `lib.rs`, plugins oficiais | Dois cliques num CBZ abrem no Prancha aberto ou fechado | `NOT_STARTED` |

## Etapa 3

### A1. Fila única de tarefas em segundo plano

- **Descrição:** tabela `jobs` (tipo, estado, tentativas, próxima execução, último erro), executor com limite de concorrência e prioridade baixa, eventos de progresso.
- **Estado atual:** downloads, verificação e fila do MAL têm laços próprios.
- **Prioridade / complexidade:** P1 / M. **Dependências:** M02, M03.
- **Arquivos:** módulo novo, `extensions/downloads.rs`, `lib.rs`.
- **Critérios de aceitação:** downloads rodam pela fila sem perder nenhum comportamento de M03; tarefas sobrevivem a reiniciar. Migrar o MAL só quando ele for tocado.
- **Testes:** os de downloads continuam passando sem mudança.
- **Status:** `NOT_STARTED`.

### M04. Verificação periódica e inteligente

- **Descrição:** verificar a biblioteca com o app aberto a cada N horas, com intervalo por obra estimado pelo histórico de lançamentos e restrições (concluídas, não começadas, fora da janela), e lista de falhas.
- **Estado atual:** PARCIAL. `check_library` roda só na abertura; cadência por fonte e parada por falhas são boas e ficam.
- **Prioridade / complexidade:** P1 / G. **Dependências:** A1. Algoritmo adaptado do Mihon: exige atribuição (seção 9 da auditoria).
- **Arquivos:** `extensions/sources.rs`, `schedule.rs` novo, migração (`next_check_at`, `check_interval_days`), `lib.rs`, configurações.
- **Critérios de aceitação:** obra semanal não é consultada a cada hora; obra em hiato cai para o intervalo máximo; uso de CPU e rede medido e baixo.
- **Testes:** casos do `FetchIntervalTest` do Mihon como tabela; relógio simulado.
- **Status:** `NOT_STARTED`.

### M19, M16, A5, A3

| ID | Descrição | Dependências | Critério central | Status |
|---|---|---|---|---|
| M19 | Baixar capítulos novos por coleção ou obra (desligado por padrão) e apagar depois de ler com atraso | M04 | Nunca apaga arquivo importado nem capítulo com marcador | `NOT_STARTED` |
| M16 | "Trocar fonte" com busca por similaridade e cópia de estado por número de capítulo | M24 | Migração não envia nada ao MAL; falha no meio não deixa estado misto | `TESTING` (0.17.0; uma obra por vez, sem lote) |
| A5 | Dividir `commands.rs` (1.643 linhas) por área quando um PR já tocar o arquivo | — | Nenhuma mudança de comportamento | `NOT_STARTED` |
| A3 | Conexões só de leitura ao lado do `Mutex<Connection>` | Medição da espera no mutex | Só fazer se a medição mostrar espera relevante | `NOT_STARTED` |

## Etapa 4

| ID | Descrição | Dependências | Critério central | Status |
|---|---|---|---|---|
| A4 | Modelo unificado de obra e capítulo para local e online, em passos (views SQL primeiro) | M01 | Histórico e marcadores funcionam igual nos dois tipos | `NOT_STARTED` |
| M05 | Séries locais e "próximo volume" | A4, ou versão reduzida sem A4 | Fim do volume 1 abre o 2 | `NOT_STARTED` |
| M14 | Histórico e estatísticas locais | A4 | Remover do histórico não apaga progresso; nada é enviado | `NOT_STARTED` |
| M27 | Calendário de lançamentos dentro de Novidades | M04, M21 | Obras em hiato ficam fora | `NOT_STARTED` |
| M22 | AniList com as mesmas regras do MAL | — | Só envia na conclusão no leitor, nunca diminui, nunca conclui | `NOT_STARTED` |
| M23 | Modo anônimo | — | Nenhuma sessão nem envio ao MAL com ele ligado | `NOT_STARTED` |
| M25 | Rolagem automática no modo contínuo | — | Pausa ao interagir | `NOT_STARTED` |
| M28 | Configurações em dois painéis no desktop | — | Resultado da pesquisa abre o painel certo | `NOT_STARTED` |
| M29 | Copiar, salvar e usar página como capa | — | Capa trocada sobrevive à reindexação | `NOT_STARTED` |
| E9 | Estado da fila do MyAnimeList em Configurações | — | Item com falha mostra o motivo; reenviar segue as mesmas regras | `NOT_STARTED` |

## Itens fora do plano

Ver a seção 7 da auditoria ("O que NÃO devemos implementar"): bloqueio por biometria, instaladores de pacote do Android, contorno automático do Cloudflare, extensões APK carregadas direto, os 13 serviços de acompanhamento de uma vez, compatibilidade com o backup do Mihon, DNS sobre HTTPS, interactors e telas novas para cada recurso.

Em 16/12/2026 o mantenedor decidiu implementar dois deles, por causa dos bloqueios de verificação anti-robô nas fontes:

| ID | Descrição | Status |
|---|---|---|
| X01 | Passagem automática da verificação anti-robô (Cloudflare) para as fontes do Mihon, pelo navegador do sistema numa janela fora da tela | `TESTING` (0.14.0; [especificação](specs/X01-verificacao-automatica.md)) |
| X02 | DNS sobre HTTPS para as fontes (extensões próprias, servidor das fontes do Mihon por um túnel local e janelas de verificação), AdGuard, Cloudflare ou Google | `TESTING` (0.14.0; [especificação](specs/X02-dns-sobre-https.md)) |
