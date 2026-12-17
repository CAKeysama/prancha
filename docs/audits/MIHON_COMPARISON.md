# Auditoria Mihon → Prancha

Comparação técnica entre o [Mihon](https://github.com/mihonapp/mihon) (Android, Apache-2.0) e o Prancha, feita para orientar a evolução do Prancha. Este arquivo guarda o relatório original na íntegra e as correções encontradas na revalidação. O plano que saiu dele está em [MIHON_EVOLUTION.md](../roadmap/MIHON_EVOLUTION.md) e as tarefas em [IMPLEMENTATION_BACKLOG.md](../roadmap/IMPLEMENTATION_BACKLOG.md).

| | |
|---|---|
| Data da auditoria | 14/12/2026 |
| Prancha analisado | `main` 0.13.0, commit `09a0d5c` (PR #55); PRs em rascunho #51, #53 e #54 lidos onde mudam uma recomendação |
| Mihon analisado | `main` em 12/12/2026, commit `2cf5477` (depois da v0.21.3) |
| Método | Leitura de código, documentação e CHANGELOG. Nenhum dos dois apps foi executado e nada foi medido. |
| Revalidação | 14/12/2026, mesmo commit do Prancha (nenhum PR novo entrou na `main` desde a auditoria) |

## Como ler

- Identificadores: **M01–M30** são melhorias de funcionalidade, **A1–A7** mudanças de arquitetura e **E1–E12** funcionalidades que o Prancha já tem e podem evoluir.
- Evidência: **[código]** foi conferido no arquivo citado, **[doc]** vem de documentação ou CHANGELOG, **[hipótese]** ainda precisa de teste ou medição.
- O relatório original está mais abaixo sem cortes. Onde a revalidação encontrou um erro, a correção está na tabela a seguir e vale sobre o texto original.

## Revalidação de 14/12/2026

Estado do repositório no momento da revalidação: branch `main` em `09a0d5c`, árvore limpa, versão 0.13.0. Os PRs #51, #53 e #54 continuam em rascunho e sem commits novos desde 29/11/2026. Todos os caminhos, funções e constantes citados no catálogo foram procurados de novo no código; os que não aparecem na tabela continuam corretos.

| Item | O que o relatório diz | O que o código mostra | Efeito |
|---|---|---|---|
| A6, M07, matriz (cache de páginas online) | `protocol.rs` não manda `Cache-Control` | Manda em todas as imagens: capas locais `public, max-age=31536000, immutable`, capas online `public, max-age=3600`, páginas locais e online `private, max-age=3600` (`src-tauri/src/protocol.rs`, funções `cover`, `online_cover`, `page`, `online_page`) **[código]** | A6 sai do plano: já existe. M07 continua válido (o cache do WebView2 não sobrevive a reiniciar nem serve o download), mas não depende mais de A6. |
| M20 (AVIF) | Leitura online "provavelmente funciona"; só download falha | A leitura online também falha: `sources::chapter_page` chama `downloads::fetch_page`, que recusa o que `image_extension` não reconhece **[código]**. Já HQs locais com páginas AVIF funcionam: `formats/mod.rs` aceita `avif` e `pages.rs` serve `image/avif` **[código]** | Impacto maior que o previsto; a correção fica restrita ao caminho online e ao download. |
| M20 (biblioteca) | "Ligar o recurso `avif` do `image`, que traz decodificador nativo" | No `image` 0.25.10 o recurso `avif` é só o codificador (ravif); decodificar pede `avif-native`, que traz `dav1d` em C. `image::guess_format` já reconhece AVIF pela assinatura sem recurso nenhum **[código]** | Proposta revista: reconhecer pelo cabeçalho e ler as dimensões da caixa `ispe`, sem dependência nova. |
| M02 (observabilidade) | Não menciona o que já existe | `src/services/telemetry.ts` já instala ouvintes de `error` e `unhandledrejection` (só contam, sem texto, e só com consentimento); `telemetry.rs` detecta saída inesperada pela chave `telemetry.running`, só com a telemetria ligada; `updates.rs` já grava `updates.log` **[código]** | M02 precisa conviver com esses mecanismos, sem duplicar nem mudar a telemetria. |
| M03 (downloads) | "Não há nova tentativa" | Não há nova tentativa **automática**; a manual existe (`downloads::retry`, comando `download_retry`) e a documentação (`docs/ARCHITECTURE.md`, `docs/TEST_REPORT.md`) registra que ela recomeça do zero **[código] [doc]** | Sem mudança de escopo; a especificação parte do botão existente. |
| M12 (modo por HQ local) | Direção pode vir do ComicInfo (`Manga=YesAndRightToLeft`) | `formats/comicinfo.rs` não lê o campo `Manga` hoje **[código]**; a detecção automática de páginas altas (`tall`) já vale para HQs locais | M12 inclui ler esse campo; a detecção automática continua como está. |
| M02 (contagem) | 36 chamadas de log | Confirmado: 32 `log::warn!`, 3 `log::info!`, 1 `log::error!` **[código]** | Nenhum. |

### Prioridades depois da revalidação

- **M20** sobe em importância dentro da etapa 1: hoje uma fonte que entrega AVIF não abre nem para ler.
- **A6** sai do roadmap. A etapa 2 passa a ter M07 sem dependência.
- O restante das prioridades e dependências continua como no relatório. A sequência inicial definida pelo mantenedor (M02, M01, M03, M20, M12, M10) é coerente com as dependências: M01 usa o log de M02, M03 usa o log de M02 e os demais são independentes.

## Relatório original

> Texto da auditoria como entregue em 14/12/2026, sem edições além do nível dos títulos e da troca do nome do mantenedor por "o mantenedor". Para a situação atual de cada item, use o backlog.


Relatório de 14/12/2026, gerado com Claude Code a pedido do mantenedor.

### Escopo e método

Esta auditoria compara o código atual dos dois projetos, lido arquivo a arquivo. Nada foi alterado no Prancha: o Mihon foi clonado em `/tmp/audit/mihon`, fora do repositório, e no Prancha só houve leitura e `git fetch`.

| Projeto | Versão analisada | Tamanho |
| --- | --- | --- |
| Mihon | `main` em 2026-12-12 (commit `2cf5477`, depois da v0.21.3), com a API de fontes tachiyomix 1.7 | 937 arquivos Kotlin em 13 módulos Gradle, 22 migrações SQLDelight |
| Prancha | `main` em 0.13.0 (commit `09a0d5c`, PR #55), árvore limpa | 70 arquivos TS/TSX de app (16,4 mil linhas), 48 arquivos Rust (19,3 mil linhas), 11 migrações |
| Prancha, em rascunho | PR #51 (Android + monorepo `apps/` e `crates/`), PR #53 (conta e sincronização), PR #54 (menus compactos no celular) | considerados só onde mudam uma recomendação |

**Legenda de evidência**, usada em todo o relatório:

- **\[código\]** confirmado lendo o arquivo citado.
- **\[doc\]** tirado de documentação, ADR ou CHANGELOG.
- **\[hipótese\]** inferência ou recomendação que ainda precisa de medição ou teste.

O que não foi possível: rodar os dois aplicativos (o contêiner é Linux, sem Android nem WebView2), medir memória ou desempenho e ler issues do GitHub do Mihon, porque a rede só libera hosts de código. Por isso, toda afirmação sobre desempenho vem marcada como hipótese.

Caminhos do Mihon partem da raiz do repositório. `app/.../tachiyomi/` abrevia `app/src/main/java/eu/kanade/tachiyomi/`, e `domain/.../` abrevia `domain/src/main/java/`.

### 1. Resumo executivo

O Prancha já supera o Mihon em segurança de extensões, testes, leitura guiada e cuidado com o estado de leitura. O Mihon é muito mais maduro em tudo que roda sozinho, sem a pessoa olhar: atualização da biblioteca, downloads, cache de páginas online e backup. As maiores oportunidades estão aí, não em telas novas.

#### O que mais chamou atenção no Mihon

- **Agendamento que aprende o ritmo de cada obra.** `ReleaseSchedule` e `ReleasePattern` reconhecem lançamentos a cada N dias, em dias fixos da semana e em lotes, e espaçam as consultas quando a obra entra em hiato. A atualização pula obras concluídas, não começadas, com capítulos não lidos ou fora da janela prevista **\[código\]**.
- **Downloads que não perdem trabalho.** Cada página fica em `<capítulo>_tmp/` até o fim, cada imagem é tentada 3 vezes com espera de 2, 4 e 8 s, o download retoma pelo cabeçalho `Range` (HTTP 206) e confere 200 MB livres antes de começar **\[código\]**.
- **Backup com evolução de formato.** Protobuf com números de campo fixos e comentários sobre campos abandonados, gzip, 4 cópias automáticas, validação que lista fontes e rastreadores ausentes antes de restaurar e mesclagem que nunca perde leitura (`read = a || b`, `lastPageRead = max`) **\[código\]**.
- **Maturidade visível no CHANGELOG:** dezenas de correções sobre downloads pausados que duplicavam páginas, atualizações que ignoravam restrições e restaurações que perdiam obras **\[doc\]**.

#### Onde o Prancha já está melhor

- **Extensões isoladas** em WebAssembly com combustível, memória limitada, rede só pelos hosts declarados e Ed25519 no índice e em cada pacote. O Mihon confia na assinatura do APK e roda o código com as permissões do app **\[código\]**.
- **Testes:** 351 testes Rust, 337 de unidade e 47 E2E no app real. O Mihon tem 10 arquivos de teste no repositório inteiro **\[código\]**.
- **Estado de leitura online** com sessão, início efetivo, conclusão por evidência de leitura e recuperação após queda (ADR 0003). O Mihon marca lido por página e grava histórico por capítulo **\[código\]**.
- **Notificações** com deduplicação por chave de evento, agrupamento e retenção; **fila do MyAnimeList** persistente com tentativas; **importação local** com impressão digital BLAKE3 e relocalização de arquivos movidos. O Mihon não tem nada equivalente para arquivos locais **\[código\]**.
- **Leitura Guiada**, que o Mihon não tem.

#### Onde o Prancha tem lacunas relevantes

- **Não há backup nem exportação.** Uma pasta de dados perdida leva biblioteca, progresso, coleções e notas da Leitura Guiada. A migração 0010 já apagou dados de forma irreversível.
- **Os logs do backend se perdem.** Há 36 chamadas `log::warn!` e nenhum logger instalado, e a interface não tem `ErrorBoundary`.
- **Um download que falha apaga o que já baixou** (`finish` remove a pasta temporária), sem nova tentativa automática.
- **Páginas online não ficam em disco**, então voltar ou baixar depois de ler busca tudo de novo.
- **HQs locais são arquivos soltos:** sem agrupamento por série nem "próximo volume" no fim da leitura.

#### As 10 melhorias mais importantes

| # | Melhoria | Prioridade | Complexidade |
| --- | --- | --- | --- |
| 1 | Backup e restauração, com cópia automática antes de cada migração | P0 | M |
| 2 | Registro de erros em arquivo e tela de falha com "copiar relatório" | P0 | P |
| 3 | Downloads que mantêm as páginas na falha, tentam de novo e conferem o disco | P1 | P |
| 4 | Páginas AVIF online e baixadas (hoje recusadas como "não é uma imagem") | P1 | P |
| 5 | Verificação periódica da biblioteca com restrições e intervalo inteligente | P1 | G |
| 6 | Séries locais: volumes do mesmo título agrupados e "próximo volume" no leitor | P1 | G |
| 7 | Cache em disco das páginas online e pré-carregamento pela página atual | P1 | M |
| 8 | Grupos de tradução: mostrar, filtrar e pular capítulos repetidos | P1 | M |
| 9 | Filtros, ordenações e pesquisa com campos, persistidos por coleção | P1 | M |
| 10 | Leitor: clique por zonas, arrastar com zoom e modo de leitura por HQ local | P1 | P |

Os detalhes, evidências e testes de cada uma estão no [catálogo](#4-catalogo-completo-de-melhorias).

### 2. Arquitetura do Mihon

O Mihon é um app Android em Kotlin e Jetpack Compose dividido em 13 módulos Gradle, com regras de negócio em interactors pequenos, persistência em SQLDelight e todo trabalho demorado em workers do WorkManager. A arquivos locais ele trata como mais uma fonte (`LocalSource`), o que dá à biblioteca, ao leitor e aos downloads um modelo só **\[código\]**.

#### Módulos

| Módulo | Responsabilidade | Peças centrais |
| --- | --- | --- |
| `app` (634 arquivos) | Telas, ViewModels, workers, downloads, leitor, rastreadores, backup | `ui/reader/ReaderViewModel.kt`, `data/download/Downloader.kt`, `data/library/LibraryUpdateWorker.kt` |
| `domain` (126) | Modelos e interactors sem Android | `FetchInterval`, `ReleaseSchedule`, `LibrarySearchParser`, `MissingChapters`, `FilterChaptersForDownload` |
| `data` (27 + 12 `.sq`) | Repositórios sobre SQLDelight, views SQL | `view/libraryView.sq`, `RestoreRepositoryImpl.kt` |
| `source-api` (19) | Contrato das extensões | `CatalogueSource`, `HttpSource`, `ConfigurableSource`, `Filter` |
| `source-local` (7) | Pastas e arquivos como uma fonte | `LocalSource.kt`, ComicInfo no nível da obra e do capítulo |
| `core/common`, `core/archive` | Rede (OkHttp, DoH, Cloudflare), imagens, arquivos compactados via libarchive | `CloudflareInterceptor`, `RateLimitInterceptor`, `ImageUtil` |
| `core/metro`, `core/navigation` | Injeção de dependência (Metro), navegação (Navigation3), configurações em dois painéis | `TwoPaneSettingsScene.kt` |
| `presentation-core`, `presentation-widget`, `i18n`, `icons`, `telemetry` | Componentes Compose, widget da tela inicial, traduções (Moko), ícones | — |

#### Como os dados fluem

```mermaid
flowchart LR
  UI[Telas Compose] -->|eventos| VM[ViewModel com StateFlow]
  VM -->|chama| IT[Interactors do domain]
  IT --> RP[Repositórios em data]
  RP --> DB[(SQLite via SQLDelight)]
  DB -->|Flow reativo| RP --> IT --> VM --> UI
  IT --> SM[SourceManager]
  SM --> EXT[Extensões APK]
  SM --> LOC[LocalSource]
  WM[WorkManager] --> LU[LibraryUpdateWorker]
  WM --> DW[DownloadWorker]
  WM --> BK[BackupCreateWorker]
  LU --> IT
  DW --> DL[Downloader] --> SM
```

A tela nunca consulta o banco: observa `Flow`s que o SQLDelight reemite a cada escrita, então a biblioteca se atualiza sozinha quando um worker grava capítulos novos **\[código\]**. O Prancha chega ao mesmo efeito por eventos (`library:changed`) e pelo `query-cache` com revalidação.

#### Atualização da biblioteca

```mermaid
flowchart TD
  A[Agendamento periódico ou pedido manual] --> B{Restrições do aparelho: Wi-Fi, carregando}
  B -->|não| Z[Reagenda]
  B -->|sim| C[Obras das categorias incluídas e não excluídas]
  C --> D{Pula: conclusão, não lidos, não começada, fora da janela prevista, buscar uma vez}
  D --> E[Agrupa por fonte, maiores primeiro, até 5 fontes ao mesmo tempo]
  E --> F[Uma obra por vez em cada fonte: detalhes e capítulos]
  F --> G[FetchInterval recalcula a próxima data]
  F --> H[FilterChaptersForDownload decide o que baixar]
  F --> I[Falhas viram um arquivo de erros agrupado por motivo e fonte]
```

#### Downloads

```mermaid
flowchart TD
  Q[Fila persistida em DownloadStore] --> S[Até N fontes em paralelo]
  S --> C[Por fonte, capítulos na ordem da fila dividindo M vagas de página]
  C --> D{200 MB livres?}
  D -->|não| ERR[Erro com mensagem]
  D -->|sim| T[Pasta capitulo_tmp]
  T --> P[Cada página: copia do cache do leitor ou baixa com Range e 3 tentativas]
  P --> V{Todas as páginas?}
  V -->|não| ERR
  V -->|sim| X[ComicInfo.xml, CBZ ou pasta, renomeia, registra no DownloadCache]
```

#### Decisões que valem estudar

- **Flags em bits por obra e por categoria** (`LibrarySort`, `user_chapter_flags`, `user_reader_flags`): ordenação, filtros de capítulos e modo de leitura ficam numa coluna inteira por obra, sem tabelas extras **\[código\]**.
- **View SQL da biblioteca** (`libraryView.sq`) calcula total, lidos, último envio, última leitura e marcadores numa consulta, com comentário sobre qual junção é cara e por quê **\[código\]**.
- **`StubSource`**: uma obra cuja extensão foi removida continua na biblioteca com o nome da fonte, em vez de sumir **\[código\]**.
- **Mensagens de falha agrupadas** num arquivo que a pessoa pode abrir, por motivo e por fonte (`writeErrorFile`) **\[código\]**.
- **Comentários só sobre o porquê**, regra do `AGENTS.md`, o que torna o código legível como especificação. O Prancha segue a mesma linha.

### 3. Matriz comparativa de funcionalidades

Dos 51 itens comparados, o Prancha tem 15 existentes, 18 parciais e 17 ausentes; 1 não se aplica. Na coluna Prancha, o estado vem primeiro. Na coluna Desktop, A a D seguem a classificação pedida: A aproveita o conceito, B muda a interface, C exige outra técnica, D não faz sentido. Os códigos M01 a M30 apontam para o catálogo.

| Área | Funcionalidade | Mihon | Prancha | Diferenças | Oportunidade e benefício | Desktop |
| --- | --- | --- | --- | --- | --- | --- |
| Biblioteca | Agrupamento | Categorias com ordenação e exibição por categoria, abas | EXISTENTE: coleções N:N para HQs e obras | Prancha não tem ordenação ou filtro por coleção | Ordenação e filtros lembrados por coleção (M09) | B |
| Biblioteca | Filtros | Tri-estado: baixado, não lido, começado, marcado, concluído, por rastreador, intervalo próprio | PARCIAL: texto, estado, favoritos, formato, coleção; memória só da sessão | Sem filtro de novidades, origem, fonte, MAL; nada persiste | Filtros tri-estado persistidos (M09) | B |
| Biblioteca | Ordenação | 10 modos, incluindo não lidos, último capítulo, data de busca, aleatório | PARCIAL: título, adição, abertura, progresso | Faltam não lidos, novidades, última atualização | Ordenar por novidades e atualização (M09) | A |
| Biblioteca | Pesquisa | Sintaxe com campos, comparações, E/OU/NÃO (`LibrarySearchParser`) | PARCIAL: termos sem acento em `search_text` com `LIKE` | Sem campos nem exclusão | `autor:`, `tag:`, `-termo`, `nao_lidos>0` (M09) | A |
| Biblioteca | Grade e lista | Grade compacta, confortável, só capa, lista; colunas por orientação | EXISTENTE: grade e lista virtualizadas, 3 tamanhos, densidade | Equivalentes | Nenhuma relevante | — |
| Biblioteca | Indicadores | Não lidos, baixados, local, idioma | PARCIAL: progresso, novidades de obras, ausente | Sem indicador de baixado ou fonte | Selo de origem e de baixado (M09) | A |
| Biblioteca | Ações em lote | Seleção múltipla: categorias, lido, baixar, remover | AUSENTE na biblioteca (existe nos capítulos de uma obra) | — | Seleção com Ctrl/Shift e ações em lote (M26) | B |
| Biblioteca | Séries locais | Pasta da obra com capítulos, ComicInfo em dois níveis | AUSENTE: cada arquivo é um item | Volumes de uma série ficam soltos | Agrupar por pasta ou `Series` do ComicInfo (M05) | C |
| Biblioteca | Pastas monitoradas | `LocalSource` relê a pasta a cada atualização | AUSENTE (limitação 2 do plano) | — | Observar pastas com o sistema de arquivos do Windows (M06) | C |
| Biblioteca | Duplicatas | Por título e por rastreador ao adicionar obra online | PARCIAL: completa para arquivos (BLAKE3), ausente entre obras online | Prancha melhor para arquivos | Aviso de obra parecida ao guardar (M24) | A |
| Biblioteca | Arquivos movidos | Não se aplica | EXISTENTE: relocalização por impressão digital | Implementação superior no Prancha | Preservar | — |
| Biblioteca | Edição de metadados | Capa própria e notas | EXISTENTE: campos editáveis com origem manual ou extraída | Prancha superior | Preservar | — |
| Novidades | Verificação de capítulos | Worker periódico, restrições, intervalo previsto por obra | PARCIAL: só na abertura do app, pula as consultadas há 15 min | Sem repetição, sem restrições, sem previsão | Verificação periódica inteligente (M04) | C |
| Novidades | Tela de novidades | Lista cronológica de capítulos novos | PARCIAL: central de notificações e contadores | Notificação some ao ler; sem lista por data | Aba Novidades na biblioteca (M21) | B |
| Novidades | Calendário previsto | Tela Upcoming por data prevista | AUSENTE | Depende da previsão | Calendário (M27) | B |
| Fontes | Isolamento | Sem isolamento; confia na assinatura do APK | EXISTENTE: WebAssembly sem WASI, combustível, memória, hosts | Prancha superior | Preservar | — |
| Fontes | Repositórios e confiança | Chave do repositório e confiança manual por versão | EXISTENTE: chave fixada, índice e pacote Ed25519 | Prancha superior nas próprias; Mihon via Suwayomi sem conferência de pacote | Conferir certificado do `.jar` no desktop como o PR #51 faz no Android | A |
| Fontes | Atualização de extensões | Busca e conta atualizações, notifica | PARCIAL: atualização manual | Sem aviso | Selo e notificação de atualização (M18) | A |
| Fontes | Preferências e login | `ConfigurableSource` com tela própria | AUSENTE (documentado) | Fontes que pedem conta não funcionam | Preferências pelo GraphQL do Suwayomi (M17) | B |
| Fontes | Filtros da fonte | `FilterList` com grupo, seleção, ordenação, tri-estado | PARCIAL: só `kind` | Pesquisa avançada da fonte inacessível | Painel de filtros (M17) | B |
| Fontes | Pesquisa global | Todas as fontes, fixadas primeiro | EXISTENTE: Explorar por fonte, cache de 15 min, 3 consultas | Equivalentes | Nenhuma relevante | — |
| Fontes | Migração entre fontes | Busca por similaridade, copia leitura, coleções, rastreio | AUSENTE | Fonte morta prende a obra | Migração (M16) | B |
| Fontes | Fonte removida | `StubSource` mantém a obra | EXISTENTE: obra e capítulos ficam | Equivalentes | — | — |
| Fontes | Anti-robô | WebView resolve e devolve cookies | EXISTENTE: janela anônima, cookies para o Suwayomi | Equivalentes | — | — |
| Leitor | Modos | Paginado LTR, RTL, vertical, tira contínua, tira com espaço | EXISTENTE: única, dupla, vertical, webtoon | Prancha tem página dupla nativa | — | — |
| Leitor | Modo por obra | Por obra, em bits | PARCIAL: só obras online (`online_series.reader_mode`) | HQ local sempre global | Modo e direção por HQ (M12) | A |
| Leitor | Navegação | Zonas de toque configuráveis, teclas de volume | PARCIAL: botões laterais, teclado, roda | Sem clique na página | Clique por zonas e arrastar (M10) | B |
| Leitor | Ajustes de imagem | Cortar bordas, dividir dupla, girar, brilho, filtro de cor, cinza, inverter, fundo automático | AUSENTE | — | Ajustes (M11) | C |
| Leitor | Pré-carregamento online | Página atual primeiro, blocos rolantes, cancela o resto | PARCIAL: 2 visões à frente e 1 atrás; 3 páginas no modo contínuo | Sem prioridade nem cancelamento no backend | Fila priorizada (M08) | C |
| Leitor | Cache de páginas online | Disco, 1 dia (`ChapterCache`) | AUSENTE: nada em disco, sem `Cache-Control` | Voltar busca de novo | Cache em disco (M07) | C |
| Leitor | Transição de capítulo | Página de transição com capítulos faltando | PARCIAL: separador "A partir daqui" no contínuo | Sem aviso de lacuna | Aviso de capítulos faltando (M13) | A |
| Leitor | Rolagem automática | Velocidade ajustável | AUSENTE | — | (M25) | A |
| Leitor | Leitura Guiada | Não existe | EXISTENTE | Prancha superior | Preservar | — |
| Leitor | Salvar página e usar como capa | Salvar, compartilhar, copiar, definir capa | AUSENTE | — | (M29) | A |
| Downloads | Fila persistente | `DownloadStore` | EXISTENTE: `chapter_downloads` no SQLite | Equivalentes | — | — |
| Downloads | Paralelismo | Fontes e páginas configuráveis (5 e 5) | PARCIAL: 3 trabalhadores, 1 por fonte, páginas em sequência | Mais lento em capítulos longos | Páginas em paralelo, respeitando o intervalo (M03) | A |
| Downloads | Retomada e tentativas | Páginas ficam na falha, 3 tentativas, `Range` | PARCIAL: retoma só depois de pausar; na falha apaga tudo | Perde trabalho | (M03) | A |
| Downloads | Espaço em disco | 200 MB mínimos | AUSENTE | Falha no meio da escrita | (M03) | A |
| Downloads | Integridade | Conta páginas | EXISTENTE: decodifica cada imagem, valida o CBZ | Prancha superior | Preservar | — |
| Downloads | Automáticos | Novos capítulos, próximos N ao ler, remover após ler | AUSENTE | — | (M19) | A |
| Progresso | Estados | Lido, página, marcador | EXISTENTE: 4 estados, sessão, novidade separada | Prancha superior | Preservar | — |
| Progresso | Histórico e tempo | Histórico por capítulo com duração, estatísticas | PARCIAL: `reading_sessions` guarda início e fim, sem tela | Dado já existe | Histórico e estatísticas (M14) | B |
| Progresso | Marcadores | Por capítulo | AUSENTE | — | (M15) | A |
| Rastreadores | Serviços | 13, incluindo AniList, Kitsu, MangaUpdates, Komga, Kavita | PARCIAL: só MyAnimeList, fila persistente | Prancha melhor em fila | AniList e MangaUpdates (M22) | A |
| Backup | Backup e restauração | Protobuf gzip, opções, automático, validação, mesclagem | AUSENTE | Risco de perda total | (M01) | C |
| Segurança | Bloqueio do app | Biometria, tela segura | NÃO APLICÁVEL | Pouco valor no desktop | Não implementar | D |
| Segurança | Modo anônimo | Global e por fonte | AUSENTE | — | (M23) | A |
| Estabilidade | Falhas e logs | Tela de falha, exportar logs | AUSENTE: logs descartados, sem `ErrorBoundary` | — | (M02) | C |
| Interface | Pesquisa nas configurações | `SettingsSearchScreen` | EXISTENTE: `settings-search.ts` | Equivalentes | — | — |
| Interface | Telas largas | Configurações em dois painéis | PARCIAL: menu lateral, configurações em coluna | — | Dois painéis em janelas largas (M28) | B |
| Sistema | Associação de arquivos e instância única | Intents do Android | AUSENTE: sem `fileAssociations` | Abrir .cbz pelo Explorer não usa o Prancha | (M30) | C |

### 4. Catálogo completo de melhorias

São 30 melhorias: 2 P0, 11 P1, 11 P2 e 6 P3. Cada uma diz se envolve reimplementar uma ideia, adaptar um algoritmo, adotar uma biblioteca ou incorporar código. Nenhuma pede copiar código do Mihon; as que adaptam algoritmo estão marcadas para atribuição (seção 9).

| Código | Melhoria | Prioridade | Complexidade | Valor (1–5) | Reuso |
| --- | --- | --- | --- | --- | --- |
| M01 | Backup e restauração | P0 | M | 5 | Reimplementar ideia |
| M02 | Registro de erros e tela de falha | P0 | P | 4 | Adotar biblioteca (`tauri-plugin-log`) |
| M03 | Downloads resilientes | P1 | P | 4 | Reimplementar ideia |
| M04 | Verificação periódica e inteligente de capítulos | P1 | G | 4 | Adaptar algoritmo |
| M05 | Séries locais e próximo volume | P1 | G | 5 | Reimplementar ideia |
| M06 | Pastas monitoradas | P1 | M | 4 | Adotar biblioteca (`notify`) |
| M07 | Cache em disco das páginas online | P1 | M | 4 | Reimplementar ideia |
| M08 | Pré-carregamento online pela página atual | P1 | M | 3 | Adaptar algoritmo |
| M09 | Filtros, ordenação e pesquisa avançada persistidos | P1 | M | 4 | Adaptar algoritmo |
| M10 | Clique por zonas e arrastar com zoom | P1 | P | 4 | Reimplementar ideia |
| M11 | Ajustes de imagem no leitor | P2 | M | 3 | Reimplementar ideia |
| M12 | Modo de leitura por HQ local | P1 | P | 3 | Reimplementar ideia |
| M13 | Grupos de tradução e capítulos faltando | P1 | M | 4 | Reimplementar ideia |
| M14 | Histórico e estatísticas de leitura | P2 | M | 3 | Reimplementar ideia |
| M15 | Marcadores | P2 | P | 2 | Reimplementar ideia |
| M16 | Migração entre fontes | P2 | G | 3 | Adaptar algoritmo |
| M17 | Preferências, login e filtros das fontes | P2 | M | 3 | Reimplementar ideia |
| M18 | Aviso de atualização de extensões | P2 | P | 3 | Reimplementar ideia |
| M19 | Downloads automáticos e limpeza após ler | P2 | M | 3 | Reimplementar ideia |
| M20 | AVIF em páginas online e baixadas | P1 | P | 3 | Adotar biblioteca |
| M21 | Aba Novidades | P2 | M | 3 | Reimplementar ideia |
| M22 | AniList e MangaUpdates | P3 | G | 2 | Reimplementar ideia |
| M23 | Modo anônimo | P3 | P | 2 | Reimplementar ideia |
| M24 | Aviso de obra parecida ao guardar | P2 | P | 2 | Reimplementar ideia |
| M25 | Rolagem automática | P3 | P | 2 | Reimplementar ideia |
| M26 | Seleção múltipla e ações em lote | P2 | M | 3 | Reimplementar ideia |
| M27 | Calendário de lançamentos previstos | P3 | M | 2 | Depende de M04 |
| M28 | Configurações em dois painéis | P3 | P | 2 | Reimplementar ideia |
| M29 | Salvar página, copiar e usar como capa | P3 | P | 2 | Reimplementar ideia |
| M30 | Integração com o Windows | P2 | M | 3 | Adotar plugins oficiais do Tauri |

#### M01. Backup e restauração

**Problema atual:** o Prancha não tem backup, restauração nem exportação. Perder ou corromper a pasta de dados apaga biblioteca, progresso, coleções, correções da Leitura Guiada, vínculos do MyAnimeList e repositórios aprovados. As migrações são irreversíveis (a 0010 apagou classificações por desenho).

**Como o Mihon resolve:** um arquivo protobuf comprimido com gzip, de campos numerados que nunca são reaproveitados (os abandonados ficam comentados). A pessoa escolhe o que entra. Um worker faz cópias automáticas e guarda as 4 mais novas. Antes de restaurar, um validador lê só os metadados e lista fontes e rastreadores que faltam. A restauração mescla sem perder leitura: `read = a || b`, `lastPageRead = max`, histórico com a leitura mais recente e a duração somada.

**Evidência no Mihon:** `app/.../tachiyomi/data/backup/models/Backup.kt` e `BackupManga.kt` (`@ProtoNumber`); `create/BackupCreator.kt` (`MAX_AUTO_BACKUPS = 4`, gzip); `create/BackupOptions.kt` (10 opções, `privateSettings` desligada por padrão); `BackupFileValidator.kt`; `BackupDecoder.kt` (detecta gzip pelos bytes `0x1f8b`); `data/src/main/java/tachiyomi/data/backup/RestoreRepositoryImpl.kt`, linhas 183–185 e 267–285 **\[código\]**.

**Situação no Prancha:** ausente. Só existe a sincronização na nuvem do PR #53 (rascunho), que cobre apenas conteúdo online e não arquivos, coleções de HQs locais nem Leitura Guiada **\[código\]**.

**Proposta para o Prancha:** dois níveis. (1) Cópia de segurança do banco com `VACUUM INTO` antes de cada migração e uma vez por dia, mantendo as 4 mais novas em `backups/`. (2) Backup portátil `.prancha-backup`: um ZIP com `manifest.json` (versão do formato, versão do app, contagens) e JSON por entidade, identificando HQs locais pela impressão digital BLAKE3 e caminho, e obras online pela chave estável do PR #53 (`sync_key`). A restauração mostra o que falta antes de começar: extensões, repositórios, arquivos não encontrados. Mescla como o Mihon: concluído vence, posição maior vence, data de leitura mais recente vence.

**Adaptação desktop:** Configurações › Armazenamento ganha "Fazer backup agora", "Restaurar…" com o seletor nativo e a lista das cópias automáticas com data. Arrastar um `.prancha-backup` para a janela oferece restaurar. Tokens do MyAnimeList nunca entram no arquivo: são selados com DPAPI e não servem em outra máquina.

**Impacto técnico:** novo módulo Rust `backup.rs`, dois comandos IPC (`backup_create`, `backup_restore` com prévia), hook em `db::open` para a cópia pré-migração, uma tela nas configurações. Sem migração de banco.

**Impacto para o usuário:** trocar de computador, reinstalar o Windows ou recuperar de um banco corrompido sem perder anos de leitura.

**Complexidade:** M. **Prioridade:** P0. **Reuso:** reimplementar a ideia; formato próprio, não compatível com o do Mihon.

**Testes necessários:** ida e volta (criar, apagar o banco, restaurar, comparar todas as tabelas); restauração sobre banco com dados (regras de mesclagem); arquivo de versão futura recusado com mensagem; arquivo truncado recusado sem escrever nada; HQ local cujo arquivo mudou de pasta relocalizada pela impressão; E2E com encerramento forçado no meio da restauração (transação única).

**Riscos:** um formato mal versionado vira dívida eterna; por isso campos novos só podem ser opcionais. Restaurar não pode apagar o que a pessoa leu depois do backup.

#### M02. Registro de erros e tela de falha

**Problema atual:** o backend tem 36 chamadas `log::warn!`/`log::error!` e nenhum logger instalado, então tudo se perde. A interface não tem `ErrorBoundary`: um erro de renderização deixa a janela em branco. Só as atualizações gravam `updates.log`.

**Como o Mihon resolve:** `GlobalExceptionHandler` captura a falha e abre `CrashActivity`, que mostra o erro e permite exportar o log com dados do aparelho (`CrashLogUtil`). A atualização da biblioteca grava um arquivo de erros agrupado por motivo e por fonte e oferece abri-lo na notificação.

**Evidência no Mihon:** `app/.../tachiyomi/crash/GlobalExceptionHandler.kt`, `CrashActivity.kt`, `util/CrashLogUtil.kt`; `data/library/LibraryUpdateWorker.kt`, `writeErrorFile`, linhas 403–430 **\[código\]**.

**Situação no Prancha:** `src-tauri/src/lib.rs` não registra logger; `Cargo.toml` não tem `tauri-plugin-log`, `env_logger` nem equivalente; `src/app/App.tsx` não tem limite de erro **\[código\]**. A telemetria conta falhas, mas só com consentimento e sem texto.

**Proposta para o Prancha:** `tauri-plugin-log` (oficial) gravando em `logs/prancha.log` na pasta de dados, com rotação (5 arquivos de 2 MB) e nível `info`. Um `ErrorBoundary` na raiz e outro em volta do leitor, com "Recarregar" e "Copiar relatório" (versão, sistema, últimas 200 linhas do log, sem caminhos de arquivos da pessoa). Em Configurações › Geral, "Abrir pasta de logs". A verificação da biblioteca passa a guardar as falhas por fonte, acessíveis pela notificação que já existe.

**Adaptação desktop:** o relatório vai para a área de transferência, pronto para colar numa issue. Nada é enviado sozinho.

**Impacto técnico:** dependência nova (plugin oficial), inicialização em `lib.rs`, um componente React, um comando para abrir a pasta. Sem banco.

**Impacto para o usuário:** uma falha deixa de ser tela branca e passa a ter caminho de saída; relatos de problema chegam com informação.

**Complexidade:** P. **Prioridade:** P0. **Reuso:** adotar biblioteca.

**Testes necessários:** unidade do `ErrorBoundary` com componente que lança; teste Rust de que a rotação respeita o limite; E2E que força um erro e confere o botão de copiar; conferir que nenhum título de obra ou caminho entra no relatório.

**Riscos:** logs com caminhos e títulos são dados pessoais; o nível padrão e o relatório precisam filtrar isso, seguindo `docs/PRIVACIDADE.md`.

#### M03. Downloads resilientes

**Problema atual:** quando um download falha, `finish` apaga a pasta temporária e todas as páginas já baixadas; só a pausa preserva. Não há nova tentativa automática por página: uma falha momentânea derruba o capítulo inteiro. As páginas de um capítulo são baixadas uma a uma, e não há conferência de espaço livre.

**Como o Mihon resolve:** a pasta `<capítulo>_tmp` sobrevive a erros, e a próxima tentativa só baixa o que falta. Cada imagem tem 3 tentativas com espera de 2, 4 e 8 s; o arquivo parcial continua pelo cabeçalho `Range` quando o servidor responde 206. Um capítulo começa só com 200 MB livres. Se o capítulo já está no lugar final, o download é dado como concluído em vez de baixar uma segunda cópia. Páginas de um capítulo dividem até 5 vagas por fonte, e o capítulo seguinte começa quando todas as páginas do atual já têm vaga.

**Evidência no Mihon:** `app/.../tachiyomi/data/download/Downloader.kt`: `downloadChapter` (linhas 413–524), `downloadImage` com `retryWhen` (576–612), `MIN_DISK_SPACE` (fim do arquivo), `launchSourceJob` (282–310); CHANGELOG "Fixed duplicate page files and failed downloads after pausing and resuming downloads" **\[código\] \[doc\]**.

**Situação no Prancha:** `src-tauri/src/extensions/downloads.rs`: `finish` remove `temp` em `Intent::Run` com erro (linhas 251–254); `download` percorre as páginas em sequência (linhas 557–580); `existing_pages` já sabe retomar **\[código\]**. A documentação admite: "Um download que falha recomeça do zero" **\[doc\]**.

**Proposta para o Prancha:** (1) manter `temp` também na falha, apagando só no cancelamento, no sucesso e na limpeza de início para downloads que não existem mais; (2) até 3 tentativas por página com espera exponencial, sem repetir erros que não mudam (404, imagem inválida, obra bloqueada); (3) conferir espaço livre antes de começar e antes de montar o CBZ; (4) baixar 2 a 4 páginas ao mesmo tempo dentro do capítulo, sempre passando por `wait_turn`, que já garante o intervalo da fonte; (5) falha automática só depois de esgotar as tentativas, com a página que falhou na mensagem.

**Adaptação desktop:** na tela Downloads, "Tentar de novo" passa a mostrar quantas páginas já estão salvas.

**Impacto técnico:** só `downloads.rs` e a tela Downloads. Sem migração; `pages_done` já existe.

**Impacto para o usuário:** capítulos longos de webtoon (100+ páginas) deixam de recomeçar do zero por um erro de rede.

**Complexidade:** P. **Prioridade:** P1. **Reuso:** reimplementar a ideia.

**Testes necessários:** servidor local que falha a página 7 duas vezes e depois responde (conclui sem intervenção); que falha sempre (falha com a página na mensagem e mantém 1–6 em disco); nova tentativa baixa só o que falta; disco cheio simulado; intervalo mínimo da fonte respeitado com páginas paralelas.

**Riscos:** paralelismo pode irritar sites com limite; por isso ele fica abaixo de `min-interval-ms`, que continua mandando.

#### M04. Verificação periódica e inteligente de capítulos

**Problema atual:** desde a 0.13.0, `check_library` consulta a biblioteca online uma vez, 10 s depois da abertura, pulando quem foi consultado há 15 minutos. Com o app aberto por horas, nada mais é verificado. Toda obra é consultada, inclusive concluídas ou abandonadas, o que custa tempo e pesa nos sites.

**Como o Mihon resolve:** um worker periódico (12 h a 7 dias) com restrições do aparelho e da obra. Por padrão pula obras concluídas, com capítulos não lidos, não começadas e fora da janela prevista. `ReleaseSchedule` estima o padrão de lançamento (a cada N dias, dias da semana, lotes), tolera atrasos medidos, reconhece pausas anteriores e espaça as consultas em hiato, até no máximo 28 dias. Fontes com mais obras começam primeiro, até 5 em paralelo, uma obra de cada vez por fonte. O resultado vai para a notificação, e os erros para um arquivo.

**Evidência no Mihon:** `app/.../tachiyomi/data/library/LibraryUpdateWorker.kt` (`addMangaToQueue`, linhas 168–240; `updateChapterList`, 251–339); `domain/.../tachiyomi/domain/manga/interactor/FetchInterval.kt`, `ReleaseSchedule.kt`, `ReleasePattern.kt`; `domain/.../library/service/LibraryPreferences.kt` (restrições padrão); teste `FetchIntervalTest.kt`; CHANGELOG "Predict the next library update from release patterns" e "Use median to determine smart update interval" **\[código\] \[doc\]**.

**Situação no Prancha:** `src-tauri/src/extensions/sources.rs`, `check_library` e `library_to_check` (linhas 1106–1200): 2 fontes, uma obra por vez, 1,5 s de intervalo, desiste após 3 falhas seguidas **\[código\]**. A cadência por fonte e a parada por falhas são boas e ficam.

**Proposta para o Prancha:** (1) repetir `check_library` a cada N horas com o app aberto (padrão 12 h; opções 6, 12, 24 h e "só ao abrir"); (2) restrições, ligadas por padrão: pular obras com status Concluída na fonte e obras sem nenhum capítulo começado; opcional: pular obras com não lidos; (3) colunas `next_check_at` e `check_interval_days` em `online_series`, calculadas por uma versão em Rust do algoritmo de padrões, com o limite de 28 dias; (4) em Configurações, incluir ou excluir coleções da verificação; (5) obras acompanhadas sempre entram.

**Adaptação desktop:** o computador não tem Wi-Fi medido nem bateria como regra; vale pausar em modo economia de energia do Windows e não verificar com o leitor aberto em tela cheia. Sem serviço em segundo plano: só enquanto o Prancha está aberto (ver M30 para a bandeja).

**Impacto técnico:** migração com duas colunas, um módulo `schedule.rs`, um temporizador na thread que já existe, três configurações. A notificação e o agrupamento por fonte já estão prontos.

**Impacto para o usuário:** capítulos novos aparecem sem reabrir o app, com menos consultas inúteis e menos risco de bloqueio por site.

**Complexidade:** G. **Prioridade:** P1. **Reuso:** adaptar o algoritmo de `ReleaseSchedule`/`ReleasePattern` (Apache-2.0): reescrita em Rust com cabeçalho de atribuição.

**Testes necessários:** portar os casos de `FetchIntervalTest` como tabela; obra semanal às terças, quinzenal, em lotes, em hiato de 3 meses; relógio simulado no temporizador; restrições pulando o que devem pular; interrupção ao desligar o plugin online.

**Riscos:** previsão errada atrasa um capítulo; por isso abrir a obra continua consultando na hora e o limite é 28 dias.

#### M05. Séries locais e próximo volume

**Problema atual:** cada arquivo importado é um item da biblioteca. Quem tem 100 volumes de uma série vê 100 capas; ao terminar o volume 3, o leitor fica parado ou volta à biblioteca (`reader.end`), sem oferecer o volume 4. As obras online já têm capítulos, ordem e próximo; as locais não.

**Como o Mihon resolve:** `LocalSource` trata cada pasta como uma obra e cada arquivo ou subpasta como capítulo, lê `ComicInfo.xml` no nível da obra e de cada capítulo e copia o da primeira para a obra quando falta. O leitor encadeia capítulos e mostra a transição.

**Evidência no Mihon:** `source-local/src/main/kotlin/tachiyomi/source/local/LocalSource.kt` (`getMangaDetails`, linhas 162–227; `getChapterList`, 291 em diante) **\[código\]**.

**Situação no Prancha:** `comics` tem `series`, `volume` e `issue_number`, extraídos do ComicInfo e editáveis, mas a biblioteca não agrupa por eles; `DetailsScreen.tsx` só mostra a série como texto; `ReaderScreen.tsx` encadeia capítulos apenas em `ChapterReaderScreen` (online) **\[código\]**.

**Proposta para o Prancha:** uma visão "Séries" que agrupa HQs por `series` do ComicInfo e, sem ele, pela pasta, ordenando por `volume`, `issue_number` e nome natural. A página da série lista os volumes com estado de leitura, como a de uma obra online. No fim de um volume, o leitor oferece o próximo e, com "Avançar", continua direto. A pessoa pode separar ou juntar séries à mão. O agrupamento é uma visão: nada muda nos arquivos.

**Adaptação desktop:** grade com uma capa por série, contagem de volumes e progresso; lista expansível com volumes em linhas; teclas `]` e `[` para próximo e anterior volume.

**Impacto técnico:** tabela `local_series` (id, título, chave de agrupamento, origem manual ou automática) e `comics.series_id`; consultas da biblioteca; nova rota; `ReaderContent` ganha próximo e anterior para HQs locais. Ver arquitetura A4 para o caminho longo.

**Impacto para o usuário:** a biblioteca passa a se comportar como coleção de séries, o caso mais comum de quem lê mangá em arquivos.

**Complexidade:** G. **Prioridade:** P1. **Reuso:** reimplementar a ideia.

**Testes necessários:** agrupamento por ComicInfo, por pasta e misto; volumes "Vol. 2" antes de "Vol. 10" (`NATSORT`); série com volume ausente; separar e juntar manualmente sobrevivem à reimportação; E2E do fim do volume 1 abrindo o 2.

**Riscos:** agrupamento automático errado irrita; precisa ser fácil de corrigir e poder ser desligado.

#### M06. Pastas monitoradas

**Problema atual:** importar é sempre manual; arquivos novos numa pasta já importada não aparecem. O plano de implementação lista isso como limitação 2.

**Como o Mihon resolve:** a fonte local relê a pasta configurada a cada navegação e a cada atualização da biblioteca. No Android não há observação de arquivos confiável, então ele reconsulta.

**Evidência no Mihon:** `LocalSource.kt`, `getSearchManga` (linhas 87–150), com `LocalSourceFileSystem.kt` **\[código\]**.

**Situação no Prancha:** `docs/IMPLEMENTATION_PLAN.md`, seção 5, item 2 **\[doc\]**; `import.rs` já tem fila, deduplicação e relocalização **\[código\]**.

**Proposta para o Prancha:** Configurações › Biblioteca › "Pastas da biblioteca": a pessoa adiciona pastas; o Prancha as varre ao abrir e observa mudanças com o crate `notify` (ReadDirectoryChangesW no Windows), esperando o arquivo parar de crescer antes de importar. Arquivo removido vira "ausente", como hoje. Tudo passa pela fila de importação existente.

**Adaptação desktop:** é o fluxo natural de quem baixa arquivos ou sincroniza pastas com OneDrive; sem diálogo a cada arquivo, só uma notificação agrupada "12 HQs novas em Mangás".

**Impacto técnico:** tabela `library_folders`, uma thread observadora, um comando para listar e remover pastas. Dependência `notify` (CC0/Artistic-2.0, compatível).

**Impacto para o usuário:** a biblioteca se mantém sozinha.

**Complexidade:** M. **Prioridade:** P1. **Reuso:** adotar biblioteca.

**Testes necessários:** arquivo copiado aos poucos só entra quando completo; renomear dentro da pasta relocaliza; remover marca ausente; pasta de rede desconectada não marca tudo como ausente de uma vez; pasta OneDrive com arquivos só na nuvem ("sob demanda") não dispara download de tudo.

**Riscos:** OneDrive com arquivos sob demanda pode baixar gigabytes ao ler para gerar capa; detectar o atributo `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` e adiar.

#### M07. Cache em disco das páginas online

**Problema atual:** `chapter_page` busca cada página na fonte e não grava nada ("Nada fica gravado em disco"). As respostas de `prancha://` não têm `Cache-Control`. Voltar algumas páginas, reabrir o capítulo ou baixá-lo depois de ler refaz todas as requisições.

**Como o Mihon resolve:** `ChapterCache` guarda em disco, por 1 dia, a lista de páginas e cada imagem. O leitor consulta o cache antes da rede, e o `Downloader` copia do cache em vez de baixar de novo (`copyImageFromCache`). Em 2026 o Mihon trocou o limite por tamanho por tempo: "Keep online chapters cached for a day instead of up to a size limit".

**Evidência no Mihon:** `app/src/main/java/mihon/data/cache/ChapterCache.kt`; `ui/reader/loader/HttpPageLoader.kt`, `getPages` e `requeueIfNeeded`; `data/download/Downloader.kt`, `copyImageFromCache` (linhas 621–634); teste `TtlDiskCacheTest.kt` **\[código\] \[doc\]**.

**Situação no Prancha:** `src-tauri/src/extensions/sources.rs`, `chapter_page` (linhas 974–1000); `ChapterPages` guarda só a lista de até 8 capítulos em memória; `src-tauri/src/protocol.rs`, `base` sem cabeçalhos de cache **\[código\]**.

**Proposta para o Prancha:** `cache/online/<capítulo>/<índice>` com validade de 24 h e limite de tamanho (padrão 1 GB, descarte do mais antigo), usando o mesmo esquema de nomes por índice de `pages.rs`. `chapter_page` lê do cache antes da rede; `downloads::download` copia do cache antes de pedir à fonte. O protocolo envia `Cache-Control: private, max-age=86400` para páginas e capas, que não mudam por endereço.

**Adaptação desktop:** o disco de um computador comporta 1 GB sem esforço; a pessoa vê o tamanho em Armazenamento e limpa com um botão, como o cache de páginas de CBR.

**Impacto técnico:** `sources.rs`, `downloads.rs`, `protocol.rs`, `pages.rs` (generalizar o descarte), tela de armazenamento.

**Impacto para o usuário:** voltar páginas é instantâneo, e baixar um capítulo já lido não gasta rede nem pesa no site.

**Complexidade:** M. **Prioridade:** P1. **Reuso:** reimplementar a ideia.

**Testes necessários:** segunda leitura sem requisição (servidor local conta pedidos); download depois de ler sem requisição; validade expirada busca de novo; limite de tamanho descarta o mais antigo; obra bloqueada pelo filtro de menores apaga o cache dela.

**Riscos:** endereços de página que expiram; o cache é pela posição no capítulo, não pelo endereço, e a lista é refeita quando a página falha, como hoje.

#### M08. Pré-carregamento online pela página atual

**Problema atual:** o leitor pede ao navegador as próximas 2 visões e a anterior (`usePreload`), com `fetchPriority = "low"`; no modo contínuo, só monta 3 páginas além da última visível. No backend, `page_gate` deixa 4 requisições por vez sem ordem: uma página distante pode ocupar a vaga da página que a pessoa está olhando. Saltar pela barra deixa pedidos antigos ocupando a fila.

**Como o Mihon resolve:** `HttpPageLoader` baixa a página escolhida sozinha no primeiro bloco, depois blocos de 5 em volta dela, e cancela o que saiu dos 3 primeiros blocos ao trocar de página. Um capítulo vizinho só baixa páginas perto do ponto de leitura. O CHANGELOG registra "Download the page being read first in online chapters" e "Fix online pages sometimes never loading after jumping away and back".

**Evidência no Mihon:** `app/.../tachiyomi/ui/reader/loader/HttpPageLoader.kt`, `onPageSelected` e `loadPage` (linhas 60–118) **\[código\] \[doc\]**.

**Situação no Prancha:** `src/features/reader/PageView.tsx`, `usePreload` (linhas 150–199); `ReaderScreen.tsx`, `neighbors` (linhas 312–317); `Views.tsx`, janela `current - 2 … last + 3` no modo contínuo; `src-tauri/src/extensions/sources.rs`, `chapter_page` com `page_gate` **\[código\]**.

**Proposta para o Prancha:** o leitor informa ao backend a página atual (`chapter_focus(id, índice)`). O backend mantém, por capítulo, uma fila com prioridade por distância à página atual, baixa para o cache de M07 e cancela o que ficou longe. O protocolo continua servindo do cache. No contínuo/webtoon, a janela de antecipação passa a ser medida em altura de tela (duas telas à frente), não em número de páginas.

**Adaptação desktop:** a roda do mouse e Page Down avançam rápido em webtoons; antecipar por altura evita faixas em branco numa tela de 1440 px.

**Impacto técnico:** depende de M07; um comando IPC novo; `chapter_page` vira leitura do cache com espera; ajuste em `Views.tsx`.

**Impacto para o usuário:** a página na tela sempre chega primeiro, mesmo depois de saltar.

**Complexidade:** M. **Prioridade:** P1. **Reuso:** adaptar a estratégia de blocos rolantes.

**Testes necessários:** servidor local com atraso; saltar da 3 para a 40 e medir que a 40 chega antes das 4–10; cancelamento libera vagas; o intervalo mínimo da fonte continua valendo.

**Riscos:** mais complexidade no caminho mais sensível do leitor online; fazer depois de M07, com medição antes e depois **\[hipótese\]**.

#### M09. Filtros, ordenação e pesquisa avançada persistidos

**Problema atual:** a biblioteca filtra por texto, estado, favoritos, formato e coleção, e ordena por título, adição, abertura e progresso. Os filtros ficam em `filterMemory`, um `Map` em memória que some ao fechar o app. Não há filtro por novidades, origem (arquivo ou online), fonte, baixado ou vínculo com o MyAnimeList, nem ordenação por capítulos novos ou última atualização. A pesquisa só busca termos soltos.

**Como o Mihon resolve:** filtros tri-estado (incluir, excluir, ignorar) para baixado, não lido, começado, marcado, concluído e por rastreador; 10 ordenações; ordenação e exibição guardadas por categoria em bits. A pesquisa tem uma gramática própria: campos (`author:`, `genre:`, `source:`, `lang:`), comparações (`unread>0`, `added<…`), `OR`, negação e parênteses, com lexer, parser e árvore em módulos separados.

**Evidência no Mihon:** `domain/.../mihon/domain/library/model/search/LibrarySearchLexer.kt`, `LibrarySearchParser.kt`, `LibrarySearchAst.kt` (enums `MangaField` e `ComparisonField`); `domain/.../tachiyomi/domain/library/model/LibrarySortMode.kt`; `LibraryPreferences.kt` (`filterDownloaded`, `filterUnread`, `filterStarted`, `filterTracking`) **\[código\]**.

**Situação no Prancha:** `src/features/library/LibraryScreen.tsx` (`filterMemory`, linhas 168–205); `src-tauri/src/library.rs`, `list_comics` (linhas 218–278); `src/domain/types.ts`, `SortKey`; obras online filtradas no cliente por `seriesMatches` **\[código\]**.

**Proposta para o Prancha:** (1) gravar filtros e ordenação nas configurações, por tela e por coleção; (2) filtros novos como chips tri-estado: "Com novidades", "Arquivo / Online", "Baixado", "No MyAnimeList", por fonte e por tag; (3) ordenações novas: capítulos novos, última atualização da fonte, aleatório; (4) pesquisa com campos em português e inglês (`autor:`, `tag:`, `fonte:`, `-termo`, `novos>0`), sem parênteses na primeira versão. Um texto sem campos continua funcionando como hoje.

**Adaptação desktop:** filtros numa barra de chips acima da grade, não num painel inferior; `Ctrl+F` foca a pesquisa; uma dica discreta lista os campos ao digitar `:`.

**Impacto técnico:** novas chaves de configuração; `LibraryQuery` cresce; `list_comics` e `series_library` ganham cláusulas; um parser pequeno em `src/domain/` com testes. O índice `search_text` continua servindo o texto livre.

**Impacto para o usuário:** bibliotecas de milhares de itens ficam navegáveis sem rolar.

**Complexidade:** M. **Prioridade:** P1. **Reuso:** adaptar a ideia da gramática; parser próprio em TypeScript.

**Testes necessários:** parser por tabela (campo, negação, termo com espaço entre aspas, campo desconhecido vira texto); filtros combinados contra uma biblioteca de 20 mil itens gerada (consulta < 100 ms) **\[hipótese de meta\]**; persistência entre reinícios.

**Riscos:** excesso de opções contraria "personalização sem excesso"; manter os chips padrão poucos e o resto na pesquisa.

#### M10. Clique por zonas e arrastar com zoom

**Problema atual:** no leitor paginado, virar a página exige teclado, roda ou os botões laterais que aparecem com os controles. Clicar na página não faz nada; com zoom, mover a imagem depende das barras de rolagem.

**Como o Mihon resolve:** layouts de toque (L, Kindle, bordas, direita e esquerda) dividem a tela em zonas de próxima, anterior e menu, com inversão configurável e uma sobreposição que ensina as zonas na primeira leitura.

**Evidência no Mihon:** `app/.../tachiyomi/ui/reader/viewer/ViewerNavigation.kt` e `viewer/navigation/*.kt` (5 layouts); `ReaderPreferences.kt`, `navigationModePager`, `pagerNavInverted`, `showNavigationOverlayNewUser` **\[código\]**.

**Situação no Prancha:** `src/features/reader/ReaderScreen.tsx`, `SideButton` (linhas 74–90 e 613–614); `Views.tsx` trata só roda e `Ctrl` **\[código\]**.

**Proposta para o Prancha:** clique no terço esquerdo e no direito vira a página (respeitando a direção), no centro mostra ou esconde os controles. Com zoom acima do ajuste, arrastar move a imagem, e o clique só vira a página se o mouse não se moveu. Duplo clique alterna entre ajuste e 100%. Uma configuração liga ou desliga as zonas.

**Adaptação desktop:** o cursor muda para seta nas zonas laterais; nenhuma sobreposição permanente, só a dica de controles que já existe.

**Impacto técnico:** `Views.tsx` e `ReaderScreen.tsx`; uma configuração. O ciclo de leitura (`step`) continua valendo para o clique.

**Impacto para o usuário:** ler com uma mão no mouse, sem teclado, como em qualquer leitor de PDF.

**Complexidade:** P. **Prioridade:** P1. **Reuso:** reimplementar a ideia.

**Testes necessários:** unidade da função que traduz posição em ação (LTR, RTL, zonas desligadas); clique depois de arrastar não vira página; E2E com clique no terço direito avançando e concluindo o capítulo.

**Riscos:** conflito com a Leitura Guiada, que tem cliques próprios: as zonas ficam desligadas nela.

#### M11. Ajustes de imagem no leitor

**Problema atual:** o leitor não corta bordas, não divide páginas duplas digitalizadas juntas, não gira, não ajusta brilho nem cor e usa fundo fixo.

**Como o Mihon resolve:** cortar bordas (paginado e tira separados), dividir página dupla com inversão, girar para caber, brilho próprio, filtro de cor com modos de mistura, tons de cinza, cores invertidas e fundo automático escolhido pelas bordas da página (`chooseBackground`). Desde 2026, os filtros só atingem páginas, não as de transição e erro.

**Evidência no Mihon:** `ReaderPreferences.kt` (regiões "Split two-page spread" e "Color filter"); `core/common/.../util/system/ImageUtil.kt` (`isWideImage`, `splitInHalf`, `rotateImage`, `chooseBackground`); `ui/reader/viewer/PageImageProcessing.kt` **\[código\]**; CHANGELOG "Apply the reader's grayscale and inverted colors to pages only" **\[doc\]**.

**Situação no Prancha:** ausente; páginas largas já ficam sozinhas na página dupla (`buildSpreads`, `isWide`) **\[código\]**.

**Proposta para o Prancha:** um painel "Imagem" no leitor com: fundo (escuro, claro, automático), cortar margens brancas, dividir páginas largas em duas (na ordem da direção), brilho, tons de cinza e inverter. Filtros via CSS `filter` no `<img>`; corte e divisão calculados uma vez no backend com o crate `image` sobre a miniatura reduzida e aplicados como recorte CSS, sem reencodar a página.

**Adaptação desktop:** "brilho" no desktop é mais útil como "escurecer" para leitura noturna; um atalho alterna o fundo.

**Impacto técnico:** comando para analisar margens (com cache por página), `PageView` com `object-view-box` ou `clip-path`, configurações por HQ (ver M12).

**Impacto para o usuário:** digitalizações com margens grandes ocupam a tela inteira; páginas duplas antigas ficam legíveis no modo de página única.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** detecção de margens em imagens geradas (branca, preta, com ruído); divisão respeita RTL; filtros não afetam capas nem a Leitura Guiada; desempenho com página de 30 000 px.

**Riscos:** cortar borda errado esconde texto; detecção conservadora e desligada por padrão.

#### M12. Modo de leitura por HQ local

**Problema atual:** obras online guardam o modo em `online_series.reader_mode`; HQs locais sempre usam o modo global. Quem lê mangá (RTL, página dupla) e comics (LTR) precisa trocar a cada abertura.

**Como o Mihon resolve:** `user_reader_flags` guarda modo e orientação por obra, e o leitor usa o padrão global só quando a obra não tem um. Tem também modo de leitura sugerido pela fonte (`remote_reading_mode`).

**Evidência no Mihon:** `data/src/main/sqldelight/tachiyomi/data/manga.sq` (`user_reader_flags`, `remote_reading_mode`); `ui/reader/setting/ReadingMode.kt` **\[código\]**.

**Situação no Prancha:** `src-tauri/migrations/0004_online_reading.sql` (só `online_series`); `src/domain/reader.ts`, `webtoonHint` (por gênero e número de páginas, só online) **\[código\]**.

**Proposta para o Prancha:** colunas `reader_mode`, `reader_direction` e `reader_fit` em `comics` (nulas = global) e direção também em `online_series`. A direção pode vir do ComicInfo (`Manga=YesAndRightToLeft`), que o Mihon passou a ler em 2026. Trocar no leitor pergunta uma vez: "Só nesta HQ" ou "Para todas". Na série local (M05), o modo vale para todos os volumes.

**Adaptação desktop:** mesma interação do painel de configurações do leitor, com um seletor "Aplicar a".

**Impacto técnico:** migração pequena; `formats/comicinfo.rs` lê o campo `Manga`; `ReaderScreen` resolve o efetivo.

**Impacto para o usuário:** cada HQ abre do jeito certo.

**Complexidade:** P. **Prioridade:** P1. **Reuso:** reimplementar a ideia.

**Testes necessários:** ComicInfo com `Manga=YesAndRightToLeft` abre RTL; troca local não muda o global; restaurar progresso não troca modo.

**Riscos:** nenhum relevante.

#### M13. Grupos de tradução e capítulos faltando

**Problema atual:** o contrato de capítulo do Prancha não tem grupo de tradução (`chapter`: id, título, número, data, ordem). Em fontes como MangaDex via Suwayomi, o mesmo capítulo aparece duas ou três vezes, uma por grupo, sem como distinguir, filtrar ou pular. Lacunas na numeração também passam despercebidas.

**Como o Mihon resolve:** `remote_scanlators` por capítulo; `excluded_scanlator` por obra, que a view da biblioteca já respeita nas contagens; "pular duplicados" no leitor e no download antecipado; contagem de capítulos faltando e aviso na transição (`MissingChapters`). Em 2026 passou a permitir excluir capítulos sem grupo.

**Evidência no Mihon:** `data/.../tachiyomi/data/chapter.sq`, `excluded_scanlator.sq`, `view/libraryView.sq`; `ReaderViewModel.kt` (`skipDupe`, linhas 239–290); `domain/.../chapter/service/MissingChapters.kt` com `MissingChaptersTest.kt` **\[código\]**.

**Situação no Prancha:** `docs/extensions/EXTENSION_API.md`, tipo `chapter`; `src-tauri/src/extensions/suwayomi.rs`, `to_chapter` (descarta o grupo); `migrations/0003_extensions.sql`, `online_chapters` sem coluna de grupo **\[código\] \[doc\]**.

**Proposta para o Prancha:** (1) campo opcional `scanlators` no contrato WIT (versão menor da API, compatível) e preenchido no Suwayomi; (2) coluna em `online_chapters` e tabela `series_hidden_groups`; (3) na página da obra, filtro de grupos e "preferir este grupo", que esconde capítulos de mesmo número de outros grupos; (4) contadores de novidades e o próximo capítulo ignoram os escondidos; (5) aviso discreto "Faltam 2 capítulos (13–14)" na lista e no fim do capítulo.

**Adaptação desktop:** coluna "Grupo" na lista de capítulos, que em janela larga cabe sem custo; filtro num menu de cabeçalho da coluna.

**Impacto técnico:** WIT e `runtime.rs` (campo opcional), `suwayomi.rs`, migração, `sources.rs`, `reading.rs` (`previous_ids` e próximo capítulo), `SeriesScreen.tsx`.

**Impacto para o usuário:** lista de capítulos limpa e leitura contínua sem repetir capítulos.

**Complexidade:** M. **Prioridade:** P1. **Reuso:** reimplementar a ideia.

**Testes necessários:** obra com dois grupos e capítulos intercalados; esconder um grupo não apaga progresso; contadores respeitam o filtro; lacuna com capítulos decimais (16.5) não conta como falta, como no teste do Mihon.

**Riscos:** mudar o contrato de extensões exige versão e compatibilidade com extensões antigas; o campo é opcional.

#### M14. Histórico e estatísticas de leitura

**Problema atual:** "Recentes" lista HQs por última abertura; não há histórico por capítulo, tempo de leitura nem estatísticas. `reading_sessions` já registra início, última atividade e fim de cada sessão de capítulo online, mas nada mostra isso.

**Como o Mihon resolve:** `history` por capítulo com `read_at` e `read_duration`, acumulada por um cronômetro no leitor que pausa fora do app; tela de histórico com "retomar" e "remover"; tela de estatísticas (obras, concluídas, tempo total, capítulos lidos, baixados, nota média nos rastreadores).

**Evidência no Mihon:** `data/.../history.sq`; `ReaderViewModel.kt` (`restartReadTimer`, `flushReadTimer`, linhas 732–760); `presentation/more/stats/data/StatsData.kt`; `domain/.../history/interactor/GetTotalReadDuration.kt` **\[código\]**.

**Situação no Prancha:** `migrations/0007_reading_state.sql`, `reading_sessions` só para capítulos online; HQs locais guardam `last_opened_at` **\[código\]**.

**Proposta para o Prancha:** estender as sessões às HQs locais e somar a duração ativa (a última atividade já é atualizada a cada minuto). Uma tela "Histórico" agrupada por dia, com retomar e remover. Um painel de estatísticas em Início ou no histórico: tempo lido por semana, HQs e capítulos concluídos, séries em andamento. Tudo local.

**Adaptação desktop:** a tela larga comporta histórico e um gráfico de semanas lado a lado; o histórico é pesquisável.

**Impacto técnico:** migração para `reading_sessions` aceitar `comic_id`; consultas agregadas; uma tela.

**Impacto para o usuário:** saber o que leu e quando, e voltar a algo lido semanas atrás.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** duração ignora tempo com a janela oculta; sessões recuperadas após queda não inflam o total; remover do histórico não apaga progresso.

**Riscos:** privacidade: o histórico fica local e entra no backup só se a pessoa escolher.

#### M15. Marcadores

**Problema atual:** não há como marcar um capítulo ou uma página para voltar depois.

**Como o Mihon resolve:** `user_bookmark` por capítulo, filtro de marcados na obra e na biblioteca, contagem na view da biblioteca.

**Evidência no Mihon:** `chapter.sq` (`user_bookmark`), `ReaderViewModel.kt` (linhas 803–817), `libraryView.sq` (`bookmarkCount`) **\[código\]**.

**Situação no Prancha:** ausente **\[código\]**.

**Proposta para o Prancha:** marcador por página, que é mais útil no desktop do que por capítulo: tecla `B` no leitor, lista de marcadores no índice de páginas e na página da HQ ou obra, com miniatura.

**Adaptação desktop:** atalho de teclado e uma faixa nas miniaturas do índice.

**Impacto técnico:** tabela `bookmarks` (HQ ou capítulo, página, nota opcional); duas telas tocadas.

**Impacto para o usuário:** guardar uma página favorita ou uma referência.

**Complexidade:** P. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** marcador sobrevive a relocalização do arquivo e ao download do capítulo online (passa do capítulo para a HQ).

**Riscos:** nenhum relevante.

#### M16. Migração entre fontes

**Problema atual:** quando uma fonte morre ou piora, a obra fica presa a ela. Para trocar, a pessoa procura a obra em outra fonte e perde progresso, coleções e vínculo com o MyAnimeList.

**Como o Mihon resolve:** a pessoa escolhe obras e fontes de destino. Uma busca inteligente procura cada título nas fontes, limpa o título (remove texto entre colchetes, referências de capítulo) e escolhe o melhor resultado por Levenshtein normalizado acima de um limiar. A migração copia lidos por número de capítulo, marcadores, categorias, rastreio, capa própria e notas, e pode apagar os downloads antigos.

**Evidência no Mihon:** `app/src/main/java/mihon/domain/migration/usecases/MigrateMangaUseCase.kt` (linhas 48–138); `mihon/feature/migration/list/search/BaseSmartSearchEngine.kt` (usa `com.aallam.similarity.NormalizedLevenshtein`); `MigrationFlag.kt` **\[código\]**.

**Situação no Prancha:** ausente; `searchAcrossSources(title)` em `ExploreScreen.tsx` já pesquisa um título em todas as fontes **\[código\]**.

**Proposta para o Prancha:** "Trocar fonte…" na página da obra: mostra os resultados de `searchAcrossSources` ordenados por similaridade, a pessoa confirma o par, e o Prancha copia estado por número de capítulo (lido, posição quando o número coincide), favoritos, coleções, acompanhamento e vínculo MAL. Capítulos já baixados continuam na biblioteca como arquivos. Migração em lote numa segunda fase.

**Adaptação desktop:** comparação lado a lado (obra atual e candidata: capa, título, número de capítulos, último capítulo) cabe numa janela larga e reduz erro.

**Impacto técnico:** comando de migração numa transação; função de similaridade (crate `strsim`, MIT); chave estável do PR #53 se atualiza.

**Impacto para o usuário:** obras sobrevivem ao fim de uma fonte.

**Complexidade:** G. **Prioridade:** P2. **Reuso:** adaptar o algoritmo de limpeza de título e limiar; adotar `strsim`.

**Testes necessários:** migração preserva lidos por número com capítulos decimais; obra com títulos diferentes entre fontes; falha no meio não deixa estado misto; MAL não recebe envio por causa da migração (regra do projeto: só conclusão no leitor sincroniza).

**Riscos:** pareamento errado mistura obras; sempre com confirmação.

#### M17. Preferências, login e filtros das fontes

**Problema atual:** fontes do Mihon que pedem configuração (idioma, domínio espelho, qualidade de imagem) ou login funcionam no Prancha só com os valores padrão. Os filtros de busca das fontes também não aparecem: o Explorar pesquisa só por texto.

**Como o Mihon resolve:** uma fonte pode implementar `ConfigurableSource` e expor uma tela de preferências gerada a partir das preferências que ela declara. `getFilterList()` devolve uma lista tipada (texto, caixa, tri-estado, seleção, ordenação, grupo) e a interface monta o painel de filtros a partir dela.

**Evidência no Mihon:** `source-api/src/main/kotlin/eu/kanade/tachiyomi/source/ConfigurableSource.kt`; `source-api/.../source/model/Filter.kt`; `app/.../presentation/browse/ExtensionDetailsScreen.kt` e `BrowseSourceToolbar.kt` **\[código\]**.

**Situação no Prancha:** parcial. `docs/extensions/COMPATIBILITY.md` registra que extensões Mihon não têm login nem preferências; `EXTENSION_API.md` aceita `filters`, mas só `kind` é usado **\[doc\]**. A ponte Suwayomi expõe preferências e filtros por GraphQL **\[hipótese: confirmar na versão v2.4.2366\]**.

**Proposta para o Prancha:** primeiro, painel de filtros no Explorar quando a fonte declara filtros (montado a partir do tipo do filtro, sem código por fonte). Depois, um item "Preferências da fonte" no menu da fonte para as que declaram preferências. Login por WebView só se o trabalho do Android confirmar um caminho seguro para cookies.

**Adaptação desktop:** filtros num painel lateral recolhível, aplicados com Enter; preferências numa caixa de diálogo, não numa tela nova.

**Impacto técnico:** tipos de filtro no contrato com a ponte; validação no Rust antes de repassar valores; nenhuma mudança no isolamento WASM das extensões próprias.

**Impacto para o usuário:** busca por gênero, status e ordem nas fontes que oferecem isso; fontes com espelho voltam a funcionar quando o domínio padrão cai.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** reimplementar a ideia (o modelo de filtros já faz parte da API vendorizada no PR #51).

**Testes necessários:** cada tipo de filtro ida e volta pela ponte; valores inválidos rejeitados; fonte sem filtros não mostra painel; preferência persiste após reiniciar a ponte.

**Riscos:** a ponte pode mudar o esquema GraphQL entre versões; prender a versão e testar a cada atualização.

#### M18. Aviso de atualização de extensões

**Problema atual:** o Prancha sabe que existe versão nova de uma extensão (`update_available` em `extensions/repository.rs`), mas só mostra isso dentro da tela Extensões. A notificação `update_available` existente é da atualização do próprio app.

**Como o Mihon resolve:** ao consultar os repositórios, conta as extensões com atualização e publica uma notificação; a aba Extensões mostra um contador.

**Evidência no Mihon:** `app/.../extension/api/ExtensionUpdateNotifier.kt`; `ExtensionManager.kt` **\[código\]**.

**Situação no Prancha:** parcial; detecção existe, aviso não **\[código\]**.

**Proposta para o Prancha:** um tipo novo de notificação "extensões com atualização", agrupado (um aviso para N extensões), no sistema de notificações que já deduplica, mais um número discreto no item Extensões da navegação. "Atualizar todas" com um botão só, mantendo as verificações de assinatura.

**Adaptação desktop:** o contador cabe na barra lateral; a notificação nativa do Windows é opcional e desligada por padrão.

**Impacto técnico:** um `Kind` novo em `notifications.rs` e uma checagem periódica que reaproveita a consulta de repositórios.

**Impacto para o usuário:** fontes quebradas são corrigidas sem a pessoa precisar lembrar de abrir Extensões.

**Complexidade:** P. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** aviso único para várias extensões; nada é publicado para extensão incompatível; "atualizar todas" isola a falha de assinatura de uma extensão das demais.

**Riscos:** baixo.

#### M19. Downloads automáticos e limpeza após ler

**Problema atual:** baixar capítulos novos é sempre manual, e capítulos lidos continuam ocupando disco até a pessoa apagar.

**Como o Mihon resolve:** após a atualização da biblioteca, `FilterChaptersForDownload` decide o que baixar: só obras favoritas, por categoria incluída ou excluída, e opcionalmente só capítulos cujo número ainda não foi lido. `autoDownloadWhileReading` baixa os próximos N ao ler. `removeAfterReadSlots` apaga o capítulo lido N capítulos depois, com opção de preservar os marcados.

**Evidência no Mihon:** `domain/src/main/java/mihon/domain/chapter/interactor/FilterChaptersForDownload.kt` (linhas 31–60); `domain/.../download/service/DownloadPreferences.kt`; `ReaderViewModel.kt` **\[código\]**.

**Situação no Prancha:** ausente **\[código\]**.

**Proposta para o Prancha:** opção por coleção ou por obra "baixar capítulos novos" (desligada por padrão), executada pela fila existente depois de M04; opção global "apagar capítulo baixado depois de lido" com atraso de N capítulos, sem tocar em arquivos que a pessoa importou.

**Adaptação desktop:** limite de espaço em vez de restrição de rede móvel; respeitar a checagem de disco de M03.

**Impacto técnico:** regra de seleção pura e testável; ligação entre verificação de capítulos e fila de downloads.

**Impacto para o usuário:** leitura offline pronta sem esforço e disco sob controle.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** só obras marcadas baixam; capítulo com número já lido é ignorado; limpeza nunca apaga arquivo importado nem capítulo com marcador; nada acontece com a opção desligada.

**Riscos:** consumo de disco inesperado; mostrar o total previsto ao ligar.

#### M20. Páginas AVIF em leitura online e downloads

**Problema atual:** `image_extension` em `extensions/downloads.rs` reconhece só png, jpg, webp, gif e bmp, e o crate `image` não tem o recurso `avif` ligado. Fontes que entregam AVIF falham com "não é uma imagem" no download e na validação.

**Como o Mihon resolve:** `ImageUtil` detecta o tipo pelos primeiros bytes, incluindo AVIF, HEIF e JPEG XL, e usa decodificadores nativos.

**Evidência no Mihon:** `core/common/.../util/system/ImageUtil.kt` **\[código\]**.

**Situação no Prancha:** parcial; o WebView2 exibe AVIF, então a leitura online provavelmente funciona e só download e validação falham **\[hipótese: confirmar com uma fonte AVIF real\]**.

**Proposta para o Prancha:** reconhecer AVIF pela assinatura `ftypavif`; na validação, aceitar pelo cabeçalho e dimensões, ou ligar o recurso `avif` do `image` (que traz decodificador nativo). JPEG XL fica para quando o WebView2 exibir por padrão.

**Adaptação desktop:** nenhuma.

**Impacto técnico:** pequeno se a validação aceitar o cabeçalho; maior se decodificar (dependência nativa no build do Windows).

**Impacto para o usuário:** obras dessas fontes deixam de falhar ao baixar.

**Complexidade:** P. **Prioridade:** P1. **Reuso:** nada a copiar; é detecção de formato.

**Testes necessários:** amostra AVIF passa no download e entra no CBZ; arquivo truncado é recusado; ComicInfo e ordem das páginas mantidos.

**Riscos:** leitores externos de CBZ podem não abrir AVIF; dizer isso no texto da opção.

#### M21. Aba Novidades

**Problema atual:** capítulos novos aparecem como notificações e na página de cada obra, mas não há uma lista única do que saiu para ler em sequência.

**Como o Mihon resolve:** a aba Atualizações lista capítulos novos da biblioteca agrupados por dia, com filtros (não lidos, baixados, iniciados, marcados) e ações em lote (baixar, marcar lido, apagar).

**Evidência no Mihon:** `app/.../presentation/updates/UpdatesScreen.kt`, `UpdatesFilterDialog.kt`; `ui/updates/UpdatesViewModel.kt`; view SQL `updatesView` **\[código\]**.

**Situação no Prancha:** parcial; notificações de capítulos novos com agrupamento existem (`notifications.rs`, `NotificationsScreen.tsx`) **\[código\]**.

**Proposta para o Prancha:** em vez de uma tela nova, transformar Notificações › Capítulos numa lista por dia com "abrir", "marcar lido" e "baixar", e filtro "só não lidos". Ver também a seção de funcionalidades existentes.

**Adaptação desktop:** lista densa com atalhos (J/K para navegar, Enter para abrir).

**Impacto técnico:** consulta nova sobre capítulos online com data de descoberta; reaproveita componentes de notificação.

**Impacto para o usuário:** acompanhar várias obras vira um fluxo só.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** agrupamento por dia no fuso local; capítulo lido some com o filtro ligado; ação em lote respeita a regra do MAL (marcar lido manualmente não sincroniza).

**Riscos:** duplicar a tela de notificações; por isso a proposta é evoluir a existente.

#### M22. AniList e MangaUpdates

**Problema atual:** o Prancha só acompanha pelo MyAnimeList.

**Como o Mihon resolve:** 13 serviços de acompanhamento atrás de uma interface `Tracker` comum; alguns (Kavita, Komga, Suwayomi) são "enhanced" e sincronizam progresso dos dois lados.

**Evidência no Mihon:** `app/.../data/track/anilist/Anilist.kt`, `mangaupdates/MangaUpdates.kt`, `kavita/Kavita.kt`; `TrackChapter`, `DelayedTrackingStore` **\[código\]**.

**Situação no Prancha:** parcial; MAL com fila persistente e regras próprias **\[código\]**.

**Proposta para o Prancha:** extrair do módulo `mal/` o que é genérico (fila, regras de quando enviar) e acrescentar AniList, o pedido mais comum. MangaUpdates depois, se houver demanda. As regras do projeto valem para todos: enviar só na conclusão de capítulo no leitor, nunca ao abrir, nunca marcar como concluída, nunca diminuir o progresso.

**Adaptação desktop:** login pelo mesmo fluxo de loopback local do MAL.

**Impacto técnico:** interface comum em Rust; cofre de tokens por serviço; testes de fila por serviço.

**Impacto para o usuário:** quem usa AniList não precisa de outro app.

**Complexidade:** G. **Prioridade:** P3. **Reuso:** reimplementar a ideia; as APIs são públicas.

**Testes necessários:** as mesmas regras do MAL repetidas por serviço; falha num serviço não bloqueia o outro.

**Riscos:** mais credenciais e mais APIs para manter; não trazer os 13 de uma vez (ver seção 7).

#### M23. Modo anônimo

**Problema atual:** toda leitura grava histórico, sessão e posição, e pode enviar progresso ao MAL.

**Como o Mihon resolve:** um interruptor global de modo anônimo pausa o histórico enquanto ligado, com um aviso fixo no topo.

**Evidência no Mihon:** `core/common/.../core/security/SecurityPreferences.kt`; `app/.../presentation/components/Banners.kt`; `MoreScreen.kt` **\[código\]**.

**Situação no Prancha:** ausente **\[código\]**.

**Proposta para o Prancha:** interruptor no menu com faixa discreta enquanto ativo; não grava `reading_sessions` nem histórico e não enfileira MAL. Decidir com o mantenedor se a posição por capítulo continua sendo gravada (recomendo que sim, sem histórico).

**Adaptação desktop:** atalho de teclado opcional.

**Impacto técnico:** um parâmetro que passa pelos comandos de progresso.

**Impacto para o usuário:** privacidade em leituras pontuais, alinhada ao princípio do projeto.

**Complexidade:** P. **Prioridade:** P3. **Reuso:** reimplementar a ideia.

**Testes necessários:** nenhuma sessão nem envio MAL com o modo ligado; desligar volta ao normal; o estado não sobrevive a reiniciar o app, a menos que se decida o contrário.

**Riscos:** baixo.

#### M24. Aviso de obra parecida ao guardar

**Problema atual:** ao guardar uma obra online que já está na biblioteca por outra fonte, ou já existe como arquivo local, o Prancha não avisa. A biblioteca acumula cópias e o progresso fica dividido.

**Como o Mihon resolve:** ao adicionar aos favoritos, consulta obras da biblioteca com o mesmo título (sem diferenciar maiúsculas) ou com o mesmo identificador remoto num serviço de acompanhamento, e mostra um diálogo com as candidatas, número de capítulos e a opção de migrar em vez de duplicar.

**Evidência no Mihon:** `domain/src/main/java/tachiyomi/domain/manga/interactor/GetDuplicateLibraryManga.kt`; consulta `getDuplicateLibraryManga` em `data/src/main/sqldelight/tachiyomi/data/manga.sq` (linhas 128–170, usa `manga_track` com `remote_id` igual) **\[código\]**.

**Situação no Prancha:** parcial; a importação de arquivos detecta duplicatas por impressão digital, mas guardar obra online não compara com o que existe **\[código\]**.

**Proposta para o Prancha:** ao guardar, procurar na biblioteca por título normalizado e pelo id do MAL quando houver vínculo. Se achar, mostrar "Você já tem esta obra em…" com "Abrir existente", "Guardar mesmo assim" e, depois de M16, "Trocar fonte".

**Adaptação desktop:** aviso em linha no botão Guardar, sem modal, quando houver uma única candidata.

**Impacto técnico:** uma consulta nova e normalização de título compartilhada com M16.

**Impacto para o usuário:** menos cópias, progresso num lugar só.

**Complexidade:** P. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** mesmo título em caixa diferente encontra; título vazio não casa com tudo (o Mihon tem esse cuidado explícito); mesmo id MAL com títulos diferentes encontra.

**Riscos:** falsos positivos em títulos genéricos; o aviso nunca bloqueia.

#### M25. Rolagem automática

**Problema atual:** no modo contínuo a pessoa rola manualmente o tempo todo.

**Como o Mihon resolve:** opção de rolagem automática no leitor com intervalo configurável (padrão de 8 segundos por tela).

**Evidência no Mihon:** `app/.../ui/reader/setting/ReaderPreferences.kt` (linhas 207–209, `autoScroll` e `autoScrollInterval`); `ReaderActivity.kt` **\[código\]**.

**Situação no Prancha:** ausente **\[código\]**.

**Proposta para o Prancha:** só no modo contínuo: tecla para ligar e desligar, velocidade em pixels por segundo ajustável com + e −, pausa ao mexer o mouse ou rolar, para no fim do capítulo.

**Adaptação desktop:** rolagem suave por `requestAnimationFrame` em vez de saltos por tela; a velocidade aparece por um segundo ao mudar.

**Impacto técnico:** pequeno, isolado no leitor contínuo.

**Impacto para o usuário:** leitura de webtoon sem as mãos, no monitor.

**Complexidade:** P. **Prioridade:** P3. **Reuso:** reimplementar a ideia.

**Testes necessários:** pausa ao interagir; não passa do fim; não conta progresso de páginas puladas mais rápido do que o normal.

**Riscos:** baixo.

#### M26. Seleção múltipla e ações em lote

**Problema atual:** na biblioteca e nas listas de capítulos cada ação é feita item por item.

**Como o Mihon resolve:** toque longo entra em seleção; selecionar intervalo, inverter, selecionar tudo; ações em lote: mudar categoria, marcar lido ou não lido, baixar, apagar, migrar.

**Evidência no Mihon:** `app/.../ui/library/LibraryViewModel.kt` e `LibraryTab.kt`; `presentation/updates/UpdatesUiItem.kt` **\[código\]**.

**Situação no Prancha:** ausente na biblioteca (`LibraryScreen.tsx`) **\[código\]**; listas de capítulos da obra online têm ações por capítulo **\[hipótese: confirmar se já há "marcar anteriores"\]**.

**Proposta para o Prancha:** seleção com Ctrl+clique e Shift+clique, Ctrl+A, Esc para sair; barra de ações aparece só com itens selecionados: adicionar a coleção, favoritar, marcar lido, baixar, remover.

**Adaptação desktop:** o padrão do Explorador de Arquivos, que a pessoa já conhece; nada de modo de seleção explícito.

**Impacto técnico:** estado de seleção na tela; comandos em lote no Rust numa transação.

**Impacto para o usuário:** organizar biblioteca grande deixa de ser tarefa repetitiva.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** reimplementar a ideia.

**Testes necessários:** Shift+clique depois de filtrar seleciona só os visíveis; ação em lote é tudo ou nada; marcar lido em lote não envia ao MAL.

**Riscos:** apagar em lote; pedir confirmação com o número de itens.

#### M27. Calendário de lançamentos

**Problema atual:** não há como ver quando uma obra deve ter capítulo novo.

**Como o Mihon resolve:** a tela Próximos mostra um calendário mensal com as datas previstas, calculadas pelo intervalo de cada obra.

**Evidência no Mihon:** `app/src/main/java/mihon/feature/upcoming/UpcomingScreen.kt`, `UpcomingScreenContent.kt` **\[código\]**.

**Situação no Prancha:** ausente **\[código\]**.

**Proposta para o Prancha:** depois de M04 existir, uma visão "Próximos" dentro de Novidades (M21), não uma tela nova, listando por data a previsão de cada obra acompanhada, com a ressalva de que é estimativa.

**Adaptação desktop:** lista por semana é mais útil que grade de mês numa janela que pode ser estreita.

**Impacto técnico:** pequeno depois de M04 (os dados já existem).

**Impacto para o usuário:** saber o que esperar sem abrir cada obra.

**Complexidade:** M. **Prioridade:** P3. **Reuso:** reimplementar a ideia.

**Testes necessários:** obra em hiato não aparece com data; previsão muda quando sai capítulo.

**Riscos:** depende inteiramente de M04.

#### M28. Configurações em dois painéis

**Problema atual:** Configurações já tem busca, mas em janela larga a lista de categorias e o conteúdo não aparecem lado a lado em todas as telas **\[hipótese: conferir a disposição atual em 1920 px\]**.

**Como o Mihon resolve:** em tela larga, `TwoPaneSettingsScene` mostra categorias à esquerda e a categoria aberta à direita.

**Evidência no Mihon:** `core/navigation/src/main/kotlin/mihon/core/navigation/TwoPaneSettingsScene.kt` (linha 33, usa `isTabletUi`) **\[código\]**.

**Situação no Prancha:** parcial; busca nas configurações existe (`src/domain/settings-search.ts`) **\[código\]**; o PR #54 usa lista de categorias com tela por categoria no celular **\[código\]**.

**Proposta para o Prancha:** no desktop, sempre dois painéis; abaixo de uma largura, o comportamento do PR #54.

**Adaptação desktop:** o padrão das Configurações do Windows 11.

**Impacto técnico:** só layout.

**Impacto para o usuário:** menos cliques e menos rolagem.

**Complexidade:** P. **Prioridade:** P3. **Reuso:** reimplementar a ideia.

**Testes necessários:** resultado da busca abre a categoria certa no painel direito; navegação por teclado entre painéis.

**Riscos:** baixo.

#### M29. Salvar página, copiar e usar como capa

**Problema atual:** no leitor não dá para salvar ou copiar a página atual nem usá-la como capa da obra.

**Como o Mihon resolve:** menu da página com salvar, compartilhar, copiar e "definir como capa".

**Evidência no Mihon:** `app/.../ui/reader/ReaderViewModel.kt` (`saveImage` na linha 947, `shareImage` na 994, `setAsCover` na 1024); `data/saver/ImageSaver` **\[código\]**.

**Situação no Prancha:** ausente; a edição de metadados permite trocar capa por arquivo **\[código\]**.

**Proposta para o Prancha:** clique direito na página do leitor com "Copiar imagem" (Ctrl+C), "Salvar como…" e "Usar como capa". O app hoje remove o menu de contexto em toda parte (PR #45), então este seria um menu próprio do leitor.

**Adaptação desktop:** área de transferência e diálogo de salvar nativos.

**Impacto técnico:** pequeno; capa reaproveita o caminho da edição de metadados.

**Impacto para o usuário:** gestos comuns de desktop passam a funcionar.

**Complexidade:** P. **Prioridade:** P3. **Reuso:** reimplementar a ideia.

**Testes necessários:** página dupla copia a página sob o cursor; capa trocada sobrevive à reindexação.

**Riscos:** baixo.

#### M30. Integração com o Windows

**Problema atual:** o Prancha não se registra para abrir CBZ, CBR ou PDF pelo Explorador, uma segunda instância abre outra janela, e não há bandeja para tarefas em segundo plano (`tauri.conf.json` sem `fileAssociations`; nenhuma dependência de instância única ou bandeja).

**Como o Mihon resolve:** no Android, filtros de intenção recebem links de repositório (`tachiyomi://add-repo`, `mihon://extension-store`) e arquivos de backup para restaurar; `DeepLinkActivity` trata pesquisa vinda de fora.

**Evidência no Mihon:** `app/src/main/AndroidManifest.xml` (linhas 64–95); `app/.../ui/deeplink/DeepLinkActivity.kt` **\[código\]**.

**Situação no Prancha:** ausente **\[código\]**.

**Proposta para o Prancha:** associação de arquivos opcional no instalador; instância única que repassa o arquivo à janela aberta; esquema `prancha://` para adicionar repositório com confirmação; bandeja só quando M04 rodar com a janela fechada; Jump List com "Continuar lendo".

**Adaptação desktop:** é a parte do item que só faz sentido no desktop; o conceito do Mihon é "o app recebe coisas de fora".

**Impacto técnico:** plugins oficiais do Tauri (instância única, deep link); mudança no instalador.

**Impacto para o usuário:** dois cliques num CBZ abrem no Prancha.

**Complexidade:** M. **Prioridade:** P2. **Reuso:** adotar plugins oficiais do Tauri (MIT/Apache).

**Testes necessários:** abrir arquivo com o app fechado e aberto; link de repositório sempre pede confirmação; desinstalar remove a associação.

**Riscos:** esquema de URL é entrada externa; validar e nunca instalar sem confirmação.

### 4B. Funcionalidades existentes no Prancha que merecem evoluir com base no Mihon

Esta seção compara o que o Prancha **já tem** com a versão madura da mesma funcionalidade no Mihon. A categoria entre colchetes segue a classificação pedida: A paridade funcional, B experiência, C técnica, D robustez, E personalização, F desempenho, G implementação superior no Prancha. Onde a coluna G aparece, a recomendação é manter o desenho do Prancha.

#### E1. Filtros, ordenação e pesquisa da biblioteca \[B, E\]

- **O que o Prancha faz:** `list_comics` em `src-tauri/src/library.rs` filtra por texto, status, favoritos, formato, coleção e "já aberto"; ordena por título, adição, abertura, progresso e progresso recente. A tela guarda o filtro só na memória da sessão (`filterMemory` em `LibraryScreen.tsx`).
- **Como o Mihon faz:** filtros de três estados (incluir, excluir, ignorar) para baixado, não lido, iniciado, marcado, concluído e por serviço de acompanhamento; dez ordenações; ordenação por categoria; pesquisa com gramática de campos (`LibrarySearch` com Lexer, Parser e AST).
- **Diferenças:** o Prancha não exclui (só inclui), não lembra entre sessões e a pesquisa é só texto livre.
- **O que aproveitar:** filtro de três estados, persistência, e um subconjunto pequeno da gramática (`autor:`, `status:`, `-palavra`).
- **Adaptação desktop:** chips clicáveis com clique direito para excluir; a pesquisa mostra os campos aceitos ao digitar `:`.
- **Arquivos a mudar:** `src-tauri/src/library.rs`, `src/features/library/LibraryScreen.tsx`, `src/domain/settings.ts`.
- **Benefício:** achar obras numa biblioteca grande sem rolar.
- **Complexidade e prioridade:** M, P1 (é o M09).
- **Como testar:** testes de `list_comics` para cada combinação incluir/excluir; filtro sobrevive a reiniciar; pesquisa com campo inválido cai em texto livre.

#### E2. Coleções \[E\]

- **O que o Prancha faz:** coleções manuais (`CollectionsScreen.tsx`, `ComicCollectionView.tsx`) que agrupam HQs.
- **Como o Mihon faz:** categorias também são unidade de regra: incluir ou excluir da atualização da biblioteca, do download automático e da exclusão após ler; ordenação e exibição por categoria.
- **Diferenças:** no Prancha a coleção é só agrupamento.
- **O que aproveitar:** usar a coleção como alvo das regras de M04 (verificar ou não) e M19 (baixar novos), em vez de criar outra entidade.
- **Adaptação desktop:** as regras ficam num painel "Regras desta coleção", não numa tela nova.
- **Arquivos a mudar:** tabela de coleções (migração com colunas opcionais), `CollectionsScreen.tsx`.
- **Benefício:** controlar dezenas de obras de uma vez.
- **Complexidade e prioridade:** P, P2 (depende de M04 ou M19).
- **Como testar:** obra em duas coleções com regras opostas segue a regra mais restritiva; remover a coleção remove a regra.

#### E3. Verificação de capítulos novos \[D, F\]

- **O que o Prancha faz:** `check_library` em `extensions/sources.rs` roda só na abertura do app, 10 s depois, para obras não verificadas há 15 min, 2 fontes em paralelo, 1,5 s entre pedidos, desiste depois de 3 falhas.
- **Como o Mihon faz:** trabalho periódico com restrições (não lidas, concluídas, fora do período previsto), intervalo por obra estimado pelo histórico de lançamentos, até 5 fontes em paralelo, arquivo de erros para a pessoa ver.
- **Diferenças:** o Prancha não verifica com o app aberto por horas nem adapta a frequência; falhas não ficam visíveis.
- **O que aproveitar:** intervalo por obra (M04) e lista de falhas da última verificação.
- **Adaptação desktop:** rodar com o app aberto a cada N horas; com a janela fechada só se M30 trouxer bandeja; nunca pesar na máquina (prioridade baixa).
- **Arquivos a mudar:** `extensions/sources.rs`, `lib.rs` (thread de início), migração com `next_check_at`.
- **Benefício:** capítulos aparecem sem reiniciar o app e com menos pedidos às fontes.
- **Complexidade e prioridade:** G, P1 (é o M04).
- **Como testar:** relógio simulado; obra semanal não é verificada a cada hora; obra parada há meses cai para o máximo.

#### E4. Downloads \[D\]

- **O que o Prancha faz:** `extensions/downloads.rs` com 3 trabalhadores, 1 por fonte, páginas em sequência, retomada por páginas existentes, validação de cada imagem e CBZ determinístico.
- **Como o Mihon faz:** 5 fontes e 5 páginas em paralelo, pasta temporária preservada em erro, 3 tentativas com espera 2/4/8 s, retomada por HTTP Range, aborta abaixo de 200 MB livres.
- **Diferenças:** no Prancha uma falha apaga o temporário (só a pausa preserva) e não há nova tentativa nem checagem de disco.
- **O que aproveitar:** preservar o temporário, tentativas com espera, checagem de disco. Paralelismo por página só depois de medir.
- **Adaptação desktop:** a mensagem de disco cheio aponta a pasta e oferece mudar o destino.
- **Arquivos a mudar:** `extensions/downloads.rs`.
- **Benefício:** download que cai no meio não recomeça do zero.
- **Complexidade e prioridade:** P, P1 (é o M03).
- **Como testar:** servidor de teste que falha na página 5 e depois responde; disco simulado cheio.
- **Onde o Prancha é melhor \[G\]:** validação de cada imagem e CBZ determinístico com ComicInfo; manter.

#### E5. Pré-carregamento e cache de páginas online \[F\]

- **O que o Prancha faz:** `usePreload` em `PageView.tsx` com prioridade baixa e decodificação; vizinhos = próximos 2 pares e o anterior; cache só em memória de 8 capítulos (`ChapterPages`); nada vai para o disco.
- **Como o Mihon faz:** carrega a página atual primeiro e depois blocos de 5 a partir dela, cancela os que ficaram longe, e guarda páginas em disco por um dia.
- **Diferenças:** o Prancha baixa na ordem do capítulo, não a partir de onde a pessoa está; voltar a um capítulo depois de reiniciar baixa tudo de novo.
- **O que aproveitar:** ordem a partir da página atual (M08) e cache em disco com limite (M07).
- **Adaptação desktop:** limite de cache em GB nas configurações; banda larga fixa permite blocos maiores.
- **Arquivos a mudar:** `extensions/sources.rs`, `protocol.rs`, `src/features/reader/PageView.tsx`, `ReaderScreen.tsx`.
- **Benefício:** página aberta aparece antes; menos tráfego.
- **Complexidade e prioridade:** M, P1.
- **Como testar:** abrir no meio do capítulo e medir qual página chega primeiro; cache respeita limite e validade.

#### E6. Modo de leitura por obra \[A\]

- **O que o Prancha faz:** `set_reader_mode` guarda modo por obra só para séries online (`online_series.reader_mode`).
- **Como o Mihon faz:** modo e orientação por obra para qualquer obra, inclusive locais; padrão vindo da fonte quando ela informa.
- **Diferenças:** HQs locais usam só o padrão global.
- **O que aproveitar:** o mesmo campo para HQs locais, com padrão vindo de `Manga=YesAndRightToLeft` do ComicInfo.
- **Adaptação desktop:** troca rápida por tecla no leitor, lembrada para a obra.
- **Arquivos a mudar:** migração em `comics`, `library.rs`, leitor.
- **Benefício:** mangá local abre da direita para a esquerda sem ajustar toda vez.
- **Complexidade e prioridade:** P, P1 (é o M12).
- **Como testar:** ComicInfo com e sem a marca; escolha manual vence a do arquivo.

#### E7. Explorar e pesquisa em várias fontes \[B, F\]

- **O que o Prancha faz:** `explore-store.ts` guarda resultados por pesquisa e fonte por 15 min, refaz falhas depois de 1 min e limita a 3 fontes ao mesmo tempo; `searchAcrossSources` pesquisa um título em todas.
- **Como o Mihon faz:** pesquisa global com fontes fixadas primeiro, filtro "só com resultados", e a mesma busca alimenta a migração.
- **Diferenças:** pequenas; o Prancha já tem cache e limite de concorrência.
- **O que aproveitar:** fontes fixadas e "esconder fontes sem resultado"; reuso da busca na migração (M16) e no aviso de duplicata (M24).
- **Adaptação desktop:** resultados em colunas por fonte numa janela larga.
- **Arquivos a mudar:** `ExploreScreen.tsx`, `explore-store.ts`.
- **Benefício:** menos ruído na pesquisa global.
- **Complexidade e prioridade:** P, P3.
- **Como testar:** fonte fixada aparece primeiro; esconder vazias não some com fontes que ainda carregam.
- **Onde o Prancha é melhor \[G\]:** cache com validade e nova tentativa automática; manter.

#### E8. Extensões e repositórios \[D\]

- **O que o Prancha faz:** extensões próprias em WASM isolado com assinatura Ed25519; extensões Mihon pela ponte Suwayomi, sem checagem de assinatura do pacote (ADR 0002); detecção de atualização no catálogo.
- **Como o Mihon faz:** confiança por pacote, versão e hash; impressão digital do certificado; aviso de conteúdo; notificação de atualizações; só aceita a versão de biblioteca 1.6 (\`SUPPORTED\_LIB\_VERSIONS\` em \`ExtensionLoader.kt\`, linha 54).
- **Diferenças:** pelo lado Mihon, o Prancha confia em qualquer pacote do repositório que a pessoa adicionou.
- **O que aproveitar:** registrar a impressão digital do certificado na primeira instalação e avisar se mudar (o PR #51 já faz isso no Android); aviso de atualização (M18).
- **Adaptação desktop:** diálogo de confiança uma vez por extensão, não a cada atualização.
- **Arquivos a mudar:** `extensions/suwayomi.rs`, `extensions/install.rs`, `ExtensionsScreen.tsx`.
- **Benefício:** repositório comprometido não troca uma extensão em silêncio.
- **Complexidade e prioridade:** M, P2.
- **Como testar:** pacote com certificado diferente na atualização é bloqueado com aviso.
- **Onde o Prancha é melhor \[G\]:** isolamento WASM e assinatura Ed25519 das extensões próprias; manter.

#### E9. MyAnimeList \[D, G\]

- **O que o Prancha faz:** fila persistente `mal_sync_queue` com tentativas e espera; envia só na conclusão no leitor; nunca diminui nem conclui.
- **Como o Mihon faz:** `DelayedTrackingStore` guarda envios que falharam e um trabalho os reenvia; `SyncChapterProgressWithTrack` traz o progresso do serviço para os capítulos locais (só em serviços "enhanced").
- **Diferenças:** o Prancha é mais conservador e isso é decisão do projeto.
- **O que aproveitar:** só a tela de estado da fila (o que está pendente, última falha). Nada de sincronia de volta sem pedido explícito.
- **Adaptação desktop:** linha de estado em Configurações › MyAnimeList.
- **Arquivos a mudar:** `src-tauri/src/mal/mod.rs`, `src/features/mal/`.
- **Benefício:** a pessoa entende por que algo não chegou ao MAL.
- **Complexidade e prioridade:** P, P3.
- **Como testar:** item com falha aparece com motivo; reenviar manualmente segue as mesmas regras.

#### E10. Notificações de capítulos \[B\]

- **O que o Prancha faz:** `notifications.rs` agrupa por obra em janela de tempo, deduplica e respeita preferência por tipo; tela própria.
- **Como o Mihon faz:** notificação resumida e aba Atualizações com lista por dia e ações em lote.
- **Diferenças:** o Prancha avisa bem, mas não dá um lugar para agir sobre os capítulos novos.
- **O que aproveitar:** a lista por dia com ações (M21) dentro da tela de notificações.
- **Adaptação desktop:** atalhos J/K e Enter.
- **Arquivos a mudar:** `notifications.rs`, `src/features/notifications/NotificationsScreen.tsx`.
- **Benefício:** ler o que saiu sem procurar obra por obra.
- **Complexidade e prioridade:** M, P2.
- **Como testar:** os mesmos de M21.
- **Onde o Prancha é melhor \[G\]:** deduplicação com chave de grupo e janela; manter.

#### E11. Importação e duplicatas \[B\]

- **O que o Prancha faz:** `import.rs` com política de duplicatas (`library.duplicates`), resultado por arquivo (adicionado, religado, duplicado, ignorado, falhou) e religação por impressão digital quando o arquivo muda de lugar.
- **Como o Mihon faz:** fonte local que lê pastas; duplicatas detectadas só entre obras da biblioteca por título e acompanhamento.
- **Diferenças:** o Prancha está à frente em arquivos; falta o mesmo cuidado na obra online (M24) e pastas monitoradas (M06).
- **O que aproveitar:** a consulta por título e id de acompanhamento para obras online.
- **Adaptação desktop:** já é desktop.
- **Arquivos a mudar:** `import.rs` (só se M06), comando de guardar série online.
- **Benefício:** uma obra, um progresso.
- **Complexidade e prioridade:** P, P2.
- **Como testar:** os de M24.
- **Onde o Prancha é melhor \[G\]:** religação por impressão digital; manter.

#### E12. Configurações e atalhos \[B, E\]

- **O que o Prancha faz:** configurações no SQLite, busca (`settings-search.ts`), atalhos configuráveis (`src/domain/shortcuts.ts`).
- **Como o Mihon faz:** preferências separadas por área, dois painéis em tela larga, layouts de toque configuráveis no leitor.
- **Diferenças:** o Prancha já tem busca e atalhos; falta dois painéis (M28) e zonas de clique (M10).
- **O que aproveitar:** as zonas de navegação do leitor como opção, não como padrão.
- **Adaptação desktop:** mouse e teclado continuam primeiro; zonas são para quem lê só com o mouse.
- **Arquivos a mudar:** `src/features/settings/SettingsScreen.tsx`, `src/features/reader/Views.tsx`.
- **Benefício:** menos cliques para achar uma opção e virar página.
- **Complexidade e prioridade:** P, P3 (P1 para as zonas de clique, M10).
- **Como testar:** busca abre o painel certo; zona de clique respeita direção da leitura.
- **Onde o Prancha é melhor \[G\]:** atalhos configuráveis e busca nas configurações; manter.

### 5. Melhorias de arquitetura

O Mihon tem uma arquitetura em camadas (domínio com interactors, dados com SQLDelight, trabalhos com WorkManager, injeção de dependências). Copiar esse formato inteiro para o Prancha seria refatoração sem retorno: o Prancha é menor, tem mais testes (351 em Rust, 337 unitários e 47 E2E contra 10 arquivos de teste no Mihon) e migrações transacionais. As mudanças abaixo são as que destravam itens do catálogo ou reduzem risco real.

| # | Mudança | O que destrava | Custo | Benefício | Recomendação |
| --- | --- | --- | --- | --- | --- |
| A1 | Fila única de tarefas em segundo plano: tabela `jobs` (tipo, estado, tentativas, próxima execução, último erro), um executor com limite de concorrência e eventos de progresso. Equivale ao papel do WorkManager. | M03, M04, M19, M06; hoje downloads, verificação e fila do MAL têm cada um seu laço | M | Um lugar para tentativas, espera, prioridade baixa e "o que está rodando" | Fazer antes de M04. Migrar downloads e MAL só quando forem tocados. |
| A2 | Observabilidade: logger real (36 chamadas `log::` hoje não vão a lugar nenhum), arquivo com rotação, ErrorBoundary no React, relatório copiável. | M02 e diagnóstico de tudo o mais | P | Bugs relatados com contexto | Fazer primeiro. |
| A3 | Conexões SQLite só de leitura ao lado da conexão única `Mutex<Connection>` em `core.rs`. | Telas que leem enquanto um download ou verificação escreve | M | Menos espera em biblioteca grande | **Hipótese.** Os bloqueios já são soltos durante a rede. Medir tempo de espera do mutex antes de mexer. |
| A4 | Modelo unificado de obra e capítulo para local e online (a ideia do `LocalSource` do Mihon). | M05, M12, M14, M15 sem duplicar cada recurso em duas tabelas | GG | Histórico, marcadores e modo por obra uma vez só | Longo prazo. Fazer em passos (views SQL primeiro), não numa reescrita. |
| A5 | Dividir `commands.rs` (1.643 linhas) por área: biblioteca, leitor, online, MAL, configurações. | Revisão de PR e conflitos entre threads de trabalho | P | Menos conflitos de merge | Fazer quando um PR já for mexer no arquivo. Sem adotar interactors. |
| A6 | Cabeçalhos de cache no protocolo `prancha://` (`protocol.rs` não manda `Cache-Control`). | M07 e capas | P | O WebView2 reaproveita imagens | Fazer junto com M07. |
| A7 | Formato de backup versionado em que campos novos são sempre opcionais (o princípio do `@ProtoNumber` do Mihon, em JSON). | M01 e compatibilidade entre versões | P | Backups antigos continuam restauráveis | Fazer com M01. |

**O que não mudar:** migrações com `user_version` em transação, configurações no SQLite (o Mihon usa SharedPreferences fora do banco, o que complica o backup), isolamento WASM das extensões próprias e o modelo de quatro estados de leitura (ADR 0003). Nesses pontos o Prancha está à frente \[G\].

### 6. Roadmap em quatro etapas

Sem datas: cada etapa termina quando os critérios dos itens dela estiverem cumpridos. Dentro de uma etapa a ordem da tabela é a recomendada. Cada item vira um PR próprio, com versão e CHANGELOG conforme o CONTRIBUTING.

```mermaid
flowchart LR
  M02[M02 Logs] --> M03[M03 Downloads resilientes]
  M01[M01 Backup] --> A4[A4 Modelo unificado]
  A1[A1 Fila de tarefas] --> M04[M04 Verificação inteligente]
  M03 --> A1
  M04 --> M19[M19 Downloads automáticos]
  M04 --> M27[M27 Calendário]
  M04 --> M30b[M30 Bandeja]
  A6[A6 Cache HTTP] --> M07[M07 Cache em disco]
  M07 --> M08[M08 Pré-carregamento]
  M24[M24 Aviso de duplicata] --> M16[M16 Migração]
  M21[M21 Novidades] --> M27
  A4 --> M05[M05 Séries locais]
  A4 --> M14[M14 Histórico e estatísticas]
```

#### Etapa 1. Quick wins

Mudanças pequenas que reduzem risco ou resolvem falhas que a pessoa já sente.

| Ordem | Item | Depende de | Prioridade | Complexidade | Critério de conclusão |
| --- | --- | --- | --- | --- | --- |
| 1 | M02 Logs e tela de falha (A2) | nada | P0 | P | Arquivo de log com rotação no diretório do app; erro de render mostra tela com "copiar relatório"; nenhum token ou caminho pessoal no relatório |
| 2 | M01 Backup e restauração (com A7) | M02 | P0 | M | Cópia automática antes de toda migração e diária (mantém 4); exportar e importar `.prancha-backup` restaura biblioteca, progresso e coleções numa instalação limpa; teste de ida e volta no CI |
| 3 | M03 Downloads resilientes | M02 | P1 | P | Falha no meio preserva páginas; 3 tentativas com espera; aborta com mensagem clara abaixo do espaço mínimo |
| 4 | M20 AVIF | nada | P1 | P | Capítulo AVIF baixa e abre; teste com amostra no repositório |
| 5 | M12 Modo por HQ local | nada | P1 | P | ComicInfo com `Manga=YesAndRightToLeft` abre da direita para a esquerda; escolha manual persiste |
| 6 | M10 Clique por zonas e arrastar | nada | P1 | P | Zonas desligadas por padrão; com elas ligadas, clique vira página na direção certa; arrastar move página ampliada |
| 7 | M18 Aviso de atualização de extensões | nada | P2 | P | Um aviso agrupado e contador na navegação |

#### Etapa 2. Evolução de funcionalidades

O que muda o uso diário, sem mexer na estrutura.

| Ordem | Item | Depende de | Prioridade | Complexidade | Critério de conclusão |
| --- | --- | --- | --- | --- | --- |
| 1 | M09 Filtros, ordenação e pesquisa persistidos (E1) | nada | P1 | M | Incluir e excluir por filtro; escolha sobrevive a reiniciar; pesquisa aceita `autor:` e `-palavra` |
| 2 | M07 Cache em disco com A6 | nada | P1 | M | Reabrir capítulo depois de reiniciar não baixa de novo dentro da validade; limite respeitado |
| 3 | M08 Pré-carregamento pela página atual | M07 | P1 | M | Abrir na página 30 entrega a 30 primeiro; pedidos longe da posição são cancelados |
| 4 | M06 Pastas monitoradas | M02 | P1 | M | Arquivo novo na pasta aparece sem importar; arquivo de nuvem não baixado não é forçado a baixar |
| 5 | M13 Grupos de tradução e capítulos faltando | nada | P1 | M | Lista filtra por grupo; buracos na numeração aparecem |
| 6 | M24 Aviso de obra parecida | nada | P2 | P | Guardar obra repetida mostra o aviso; título vazio não casa |
| 7 | M26 Seleção múltipla | nada | P2 | M | Ctrl/Shift+clique e ações em lote transacionais |
| 8 | M21 Novidades na tela de notificações (E10) | nada | P2 | M | Lista por dia com abrir, marcar lido e baixar |
| 9 | E8 Impressão digital das extensões Mihon | PR #51 | P2 | M | Certificado diferente na atualização é bloqueado com aviso |
| 10 | M11 Ajustes de imagem, M15 Marcadores, M17 Filtros das fontes, M30 Integração com o Windows | nada | P2 | P a M | Critérios de cada item no catálogo |

#### Etapa 3. Evolução arquitetural

Estrutura que destrava a automação.

| Ordem | Item | Depende de | Prioridade | Complexidade | Critério de conclusão |
| --- | --- | --- | --- | --- | --- |
| 1 | A1 Fila única de tarefas | M02, M03 | P1 | M | Downloads rodam pela fila com tentativas e prioridade baixa; tarefas sobrevivem a reiniciar |
| 2 | M04 Verificação periódica inteligente (E3) | A1 | P1 | G | Verifica com o app aberto; intervalo por obra; falhas listadas; uso de CPU e rede medido e baixo |
| 3 | M19 Downloads automáticos e limpeza | M04, E2 | P2 | M | Desligado por padrão; respeita coleções e espaço |
| 4 | M16 Migração entre fontes | M24 | P2 | G | Migrar preserva lidos por número, coleções e vínculo MAL, sem envio ao MAL |
| 5 | A5 Dividir `commands.rs` | quando tocado | P3 | P | Sem mudança de comportamento; testes verdes |
| 6 | A3 Conexões de leitura | medição | P3 | M | Só se a medição mostrar espera relevante no mutex |

#### Etapa 4. Visão de longo prazo

| Ordem | Item | Depende de | Prioridade | Complexidade | Critério de conclusão |
| --- | --- | --- | --- | --- | --- |
| 1 | A4 Modelo unificado local e online | M01 | P2 | GG | Views SQL comuns; histórico e marcadores funcionam igual nos dois tipos |
| 2 | M05 Séries locais e próximo volume | A4 | P1 | G | Volumes de uma pasta viram uma série; "próximo volume" no fim do leitor |
| 3 | M14 Histórico e estatísticas | A4 | P2 | M | Tela de histórico com apagar; estatísticas locais, sem envio |
| 4 | M27 Calendário | M04, M21 | P3 | M | Previsões por semana, obras em hiato fora |
| 5 | M22 AniList | E9 | P3 | G | Mesmas regras do MAL, testes repetidos por serviço |
| 6 | M23, M25, M28, M29 | nada | P3 | P | Critérios de cada item no catálogo |

M05 tem prioridade P1 pelo valor, mas fica na etapa 4 porque sem A4 ele duplicaria histórico, marcadores e modo por obra. Se A4 parecer grande demais, uma versão reduzida de M05 (agrupar volumes e "próximo volume") pode subir para a etapa 2.

### 7. O que NÃO devemos implementar

Itens do Mihon que não fazem sentido no Prancha desktop, ou que custam mais do que entregam. Classificação de adaptação D salvo indicação.

| Funcionalidade do Mihon | Por que não | Alternativa, se houver |
| --- | --- | --- |
| Bloqueio por biometria, tela segura e conteúdo oculto nas notificações | No desktop a conta do Windows já é a barreira; tela segura não existe da mesma forma | Modo anônimo (M23) cobre a parte de privacidade que importa |
| Instaladores de pacote (Shizuku, privilegiado, legado) | Específicos do Android; no desktop a extensão já é instalada pelo app | Nenhuma |
| Teclas de volume para virar página, voltar preditivo, widget de tela inicial | Não há equivalente | Atalhos de teclado configuráveis, que o Prancha já tem; Jump List (M30) |
| Contornar Cloudflare de forma automática (navegador embutido escondido, FlareSolverr) | Decisão do projeto: a pessoa resolve o desafio à mão; automatizar entra em zona de termos de uso | Manter o fluxo manual do PR #51 |
| Extensões em APK carregadas direto no desktop | Exigiria uma JVM própria; a ponte Suwayomi já resolve | Manter a ponte e acompanhar as versões dela |
| Renderizador WebGPU do leitor como está | Feito para o pipeline de imagem do Android; o WebView2 já desenha com aceleração | Medir antes; ajustes de imagem (M11) por CSS e canvas |
| Permissões de armazenamento e restrições "só no Wi-Fi" ou "só carregando" | Conceitos de celular | Limite de espaço e prioridade baixa (M19, M04) |
| Os 13 serviços de acompanhamento de uma vez | Cada um é login, API e regras para manter | MAL hoje; AniList depois (M22); o resto só sob demanda |
| Compatibilidade com o formato de backup do Mihon | Modelos de dados diferentes; manter os dois formatos em sincronia é caro | Talvez uma importação somente leitura no futuro, se houver pedido |
| Provedores de DNS sobre HTTPS escolhíveis | O Windows já oferece DNS seguro no sistema; pouco valor no app | Nenhuma |
| Arquitetura em interactors e injeção de dependências | Refatoração sem ganho para o tamanho do Prancha | A5 (dividir `commands.rs`) quando houver motivo |
| Telas novas para cada recurso (Atualizações, Próximos, Histórico, Estatísticas como abas separadas) | Contra o princípio minimalista do Prancha | Encaixar em telas existentes: Novidades e Próximos dentro de Notificações; Histórico dentro de Continuar lendo |

### 8. Recomendações finais

#### As 15 melhorias mais valiosas

As dez primeiras são as do resumo executivo; as cinco seguintes completam a lista.

| # | Melhoria | Por que vale |
| --- | --- | --- |
| 1 | M01 Backup e restauração | Hoje uma pasta perdida ou uma migração ruim apaga tudo; a 0010 já apagou dados sem volta |
| 2 | M02 Logs e tela de falha | Sem isso, todo bug relatado começa do zero; custo baixo |
| 3 | M03 Downloads resilientes | Falha no meio joga fora o que já baixou; o Mihon levou anos de correções para chegar no desenho atual |
| 4 | M20 AVIF | Fontes inteiras falham no download por causa de um formato |
| 5 | M04 Verificação inteligente | É o que faz o app "saber" de capítulo novo sem a pessoa reiniciar, com menos pedidos às fontes |
| 6 | M05 Séries locais e próximo volume | A maior lacuna do lado local, que é o forte do Prancha |
| 7 | M07 e M08 Cache em disco e pré-carregamento | Leitura online mais rápida e menos tráfego |
| 8 | M13 Grupos de tradução | Capítulos repetidos por grupo atrapalham a leitura e o progresso |
| 9 | M09 Filtros e pesquisa persistidos | Biblioteca grande fica navegável |
| 10 | M10 e M12 Zonas de clique e modo por HQ local | Ganho imediato no leitor com pouco código |
| 11 | M06 Pastas monitoradas | Tira a importação manual do caminho de quem baixa arquivos fora do app |
| 12 | M16 Migração entre fontes | Fontes morrem; sem isso a pessoa perde progresso |
| 13 | M24 Aviso de obra parecida | Evita a bagunça que M16 depois teria de consertar; muito barato |
| 14 | M26 Seleção múltipla | Organizar biblioteca grande deixa de ser repetitivo |
| 15 | M19 Downloads automáticos e limpeza | Fecha o ciclo "saiu, baixou, li, apagou" sem a pessoa intervir |

#### As 5 mudanças arquiteturais

1. **A2 Observabilidade** primeiro, porque todas as outras ficam mais fáceis de diagnosticar.
2. **A7 Formato de backup com campos opcionais**, junto com M01, para não precisar de conversões depois.
3. **A1 Fila única de tarefas**, antes de M04, para que verificação, downloads e MAL dividam tentativas, prioridade e estado.
4. **A6 Cabeçalhos de cache no protocolo**, junto com M07.
5. **A4 Modelo unificado local e online**, em passos, como base de M05, M14 e M15.

A3 (conexões de leitura) e A5 (dividir `commands.rs`) ficam fora da lista: a primeira só com medição, a segunda só quando um PR já tocar o arquivo.

#### 5 diferenciais desktop

1. **Leitura Guiada** e regiões por página, que o Mihon não tem; vale investir nela como identidade do Prancha.
2. **Pastas monitoradas e integração com o Explorador** (M06, M30): abrir CBZ com dois cliques e ver arquivos novos aparecerem sozinhos.
3. **Teclado e mouse de primeira classe:** atalhos configuráveis que já existem, Ctrl/Shift+clique (M26), J/K nas listas, copiar página com Ctrl+C (M29).
4. **Janela larga aproveitada:** dois painéis nas configurações (M28), comparação lado a lado na migração (M16), filtros das fontes num painel lateral (M17).
5. **Segurança e privacidade verificáveis:** extensões em WASM isolado com Ed25519, tudo local por padrão, sincronização opcional sem arquivos locais na nuvem.

#### Itens para investigação adicional

- **Leitura online de AVIF no WebView2** (M20): confirmar com uma fonte real se só o download falha.
- **Espera no mutex do SQLite** (A3): medir em biblioteca grande com download e verificação rodando.
- **Preferências e filtros pela ponte Suwayomi** (M17): confirmar o que a versão v2.4.2366 expõe no GraphQL.
- **Configurações em 1920 px** (M28): conferir a disposição atual antes de mudar.
- **Issues abertas do Mihon:** não consegui ler o GitHub do Mihon pela rede desta sessão; vale olhar as mais votadas sobre downloads e atualização da biblioteca antes de M03 e M04.
- **Licença dos trechos com cabeçalho de terceiros** no Mihon (seção 9), caso algum algoritmo seja adaptado.

#### Ordem recomendada

1. M02, depois M01 (os dois P0).
2. M03 e M20 (falhas que a pessoa sente hoje).
3. M12 e M10 (leitor, baratos).
4. M09, M07 e M08.
5. M13, M06, M24.
6. A1, depois M04.
7. M19, M16, M26, M21.
8. A4, depois M05 e M14.
9. O restante conforme demanda.

### 9. Licenças, reaproveitamento e limitações da auditoria

#### Licenças

- **Mihon:** Apache License 2.0 (arquivo `LICENSE` conferido). **Prancha:** MIT. Código Apache-2.0 pode entrar num projeto MIT desde que se preserve a licença e o aviso de copyright, se mantenha o `NOTICE` quando existir e se indique o que foi modificado. Isso é leitura geral da licença, não parecer jurídico.
- **Trechos de terceiros dentro do Mihon:** alguns arquivos têm cabeçalho próprio de outro autor ou projeto, por exemplo `app/.../mihon/app/shizuku/ShellInterface.kt`, `CatppuccinColorScheme.kt`, `presentation-core/.../Elevation.kt` e `core/navigation/.../PredictiveBackNavEntryDecorator.kt` (AOSP). Esses não devem ser reaproveitados sem ler o cabeçalho de cada um. Nenhum deles está entre os itens recomendados.
- **Regra de atribuição do próprio Mihon:** o `AGENTS.md` (linhas 18–20) pede que todo arquivo com código substancial copiado ou adaptado traga `// From <url>` ou `// Adapted from <url>` seguido de `// Copyright <titulares>, <licença>`. É uma boa regra para o Prancha adotar também.

#### Como cada item reaproveita o Mihon

| Tipo | O que significa | Itens | Cuidado |
| --- | --- | --- | --- |
| Reimplementar a ideia | Só o conceito; código escrito do zero | Quase todos (M02, M03, M06, M09–M15, M17–M19, M21–M30) | Nenhum além de boa prática |
| Adaptar algoritmo | A lógica segue a do Mihon de perto | M04 (ReleaseSchedule e ReleasePattern), M16 (limpeza de título e limiar da busca inteligente), M01 (regras de mesclagem na restauração) | Tratar como obra derivada: cabeçalho "Adapted from" com copyright e Apache-2.0 no arquivo, entrada no `src/generated/licenses.json` via `scripts/generate-licenses.mjs`, e revisão do mantenedor antes do merge **\[incerteza: confirmar se o gerador aceita entradas manuais\]** |
| Adotar biblioteca | Dependência de terceiros, não do Mihon | `strsim` (M16), `notify` (M06), `tauri-plugin-log` (M02), plugins de instância única e deep link (M30), recurso `avif` do `image` (M20) | Conferir licença e tamanho de cada uma antes de adicionar |
| Incorporar código | Copiar arquivos do Mihon | Nenhum recomendado no desktop | O PR #51 já vendoriza a API de fontes do Mihon (`eu/kanade/tachiyomi`) com `LICENSE` e `README`; conferir se ela aparece na tela de licenças do app Android |

#### Limitações desta auditoria

- **Não executei nenhum dos dois apps.** O contêiner é Linux sem WebView2 nem Android; tudo vem de leitura de código, documentação e CHANGELOG. Comportamentos marcados como **\[hipótese\]** precisam de confirmação no app real.
- **Nada foi medido.** Afirmações de desempenho (A3, M07, M08) são expectativas, não números.
- **Issues e discussões do Mihon no GitHub não foram lidas**, porque a rede desta sessão não alcança essas páginas por completo; a maturidade foi avaliada pelo CHANGELOG (928 linhas, v0.21.3 de 2026-10-26) e pelo histórico até o commit `2cf5477` de 2026-12-12.
- **Prancha avaliado na `main` 0.13.0** (`09a0d5c`), com leitura dos PRs em rascunho #51 (Android), #53 (conta e sincronização) e #54 (menus compactos). Mudanças nesses PRs depois de hoje podem alterar o estado de alguns itens.
- **Nenhum arquivo do Prancha foi modificado**, nenhuma dependência, migração, commit ou push. O Mihon foi clonado numa pasta temporária fora do projeto e nenhum código foi copiado.
