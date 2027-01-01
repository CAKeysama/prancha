# Arquitetura do Prancha

## Visão geral

```
┌──────────────────────── WebView2 (React + TypeScript) ────────────────────────┐
│ app/        navegação, layout, tema, eventos do catálogo                      │
│ features/   library · reader · onboarding · settings                           │
│ components/ Button, Dialog, Menu, Form, Cover, Toast, Tooltip…                 │
│ domain/     regras puras: progresso, leitor (visões/zoom), atalhos, config     │
│ services/   api.ts (invoke) · events.ts · urls.ts · pdf.ts (PDF.js)            │
└──────────────┬───────────────────────────────┬──────────────────────────────────┘
               │ comandos Tauri (JSON)         │ prancha:// (bytes de capas/páginas/PDF)
┌──────────────▼───────────────────────────────▼──────────────────────────────────┐
│ commands.rs  API para a interface (async; trabalho pesado em spawn_blocking)    │
│ protocol.rs  /cover/<id> · /page/<id>/<i> · /file/<id> (Range)                  │
│ core.rs      estado compartilhado: caminhos, conexão SQLite, serviços           │
│ library.rs   repositório (HQs, progresso, coleções, tags, configurações)        │
│ import.rs    fila de importação e manutenção de capas (thread dedicada)        │
│ formats/     um adaptador por formato + ComicInfo.xml                           │
│ covers.rs    escolha e geração de miniaturas                                    │
│ pages.rs     leitura de páginas + cache de extração (RAR/7z)                    │
│ db.rs        conexão, PRAGMAs e migrações versionadas                           │
└─────────────────────────────────────────────────────────────────────────────────┘
```

### Onde cada parte fica

O repositório é um monorepo com workspaces do npm (`package.json` da raiz) e do Cargo (`Cargo.toml` da raiz), com uma
versão só para tudo:

| Pasta | O que tem | Depende de |
|---|---|---|
| `apps/desktop/` | `app/`, `features/` e `components/` do desenho acima, o projeto Tauri (`src-tauri/`) e os testes de interface | `@prancha/shared`, `prancha-app` |
| `apps/android/` | O projeto Tauri do Android (`src-tauri/`, com o projeto Gradle em `gen/android` e os plugins Kotlin em `gen/android/app/src/main/java/app/prancha/`: arquivos, tela, segundo plano, cofre do MyAnimeList, atualização, atalhos do ícone e widgets). Usa a mesma interface de `apps/desktop`, que se adapta ao toque | `prancha-app` |
| `packages/shared/` | `domain/` e `services/` do desenho acima, sem tela | `@tauri-apps/api`, `pdfjs-dist` |
| `crates/prancha-app/` | `commands.rs`, `protocol.rs`, `updates.rs` e a montagem do aplicativo (`run`) | `prancha-core`, Tauri |
| `crates/prancha-core/` | O resto do backend do desenho acima, sem Tauri: biblioteca, formatos, páginas, leitura guiada, extensões, MyAnimeList, telemetria | — |

O núcleo não depende do Tauri: os testes dele compilam sem a WebView, e o mesmo código compila para o Android
(o CI gera um APK de depuração de `apps/android`). No Android, os quadrinhos ficam guardados como endereços
`content://` do seletor do sistema: as leituras do disco passam por `prancha-core/src/location.rs`, que usa `std::fs`
para caminhos comuns e o plugin Kotlin para esses endereços (o UnRAR, que só abre por nome, recebe `/proc/self/fd/<n>`). As extensões em `extensions/` ficam num
workspace do Cargo à parte, porque compilam para `wasm32-unknown-unknown`.

A interface nunca recebe acesso a caminhos arbitrários: arquivos são escolhidos pelo diálogo
nativo **no backend** e, depois de importados, são referenciados apenas por `id`. As permissões
do Tauri (`apps/desktop/src-tauri/capabilities/default.json`) liberam só o necessário para a janela
(tela cheia, tema, título, fechar) — nenhum plugin de sistema de arquivos é exposto ao JavaScript.
A CSP restringe imagens/conexões a `self`, `ipc` e `prancha.localhost`.

## Decisões técnicas

| Tema | Decisão | Motivo |
|---|---|---|
| RAR | `unrar` 0.5.8 (fonte oficial do UnRAR vendorizada, compilada com MSVC) | Única opção madura para RAR5; licença permite distribuir descompressão. Não há dependência externa para o usuário. |
| 7z | `sevenz-rust2` (Rust puro) | Mantido, sem código nativo. |
| PDF | Validação e contagem com `lopdf::Document::load_metadata`; renderização com PDF.js no WebView | Evita empacotar PDFium; PDF.js lê por `Range`, carregando só o necessário. |
| Capas de PDF | Renderizadas pelo PDF.js em segundo plano (`PdfCoverWorker`), enviadas ao backend, **revalidadas e reencodadas** pelo crate `image` | O backend não confia em bytes da interface. |
| Acesso a páginas | ZIP/TAR/pasta: leitura direta por entrada. RAR/7z: uma passada extrai todas as páginas para `cache/pages/<id>-<impressão>/<índice>` | Arquivos sólidos não têm acesso aleatório barato. Arquivos no cache são nomeados por índice: nenhum nome vindo do arquivo vira caminho (sem *path traversal*). Cache limitado a 2 GB, com descarte dos menos usados. |
| Banco | SQLite (`rusqlite` bundled), WAL, `synchronous=NORMAL`, chaves estrangeiras com `ON DELETE CASCADE` | Consistente após fechamento inesperado (testado com encerramento forçado no E2E). |
| Migrações | Lista ordenada em `db.rs`, versão em `PRAGMA user_version`, cada uma em transação | Simples e verificável; banco mais novo que o app é recusado com mensagem clara. |
| Ordenação natural | `natural.rs`, também registrada como *collation* SQLite `NATSORT` | "Vol 2" antes de "Vol 10" na interface e nas consultas. |
| Busca | Coluna `search_text` sem acentos e minúscula (título, arquivo, série, autores, editora, número, tags) com `LIKE` por termo; `autor:`, `serie:`, `editora:` e `tag:` comparam só o campo pela função SQL `prancha_fold`; `-termo` exclui | Rápida para dezenas de milhares de itens (9 ms com 20 mil e todos os filtros); "acao" encontra "Ação". |
| Lista grande | `@tanstack/react-virtual` na grade e na lista | Só as linhas visíveis são montadas. |
| Comunicação de progresso | Eventos `import:progress`, `library:changed`, `covers:progress`, `notifications:changed` | A interface não faz polling. |

## Identificação de arquivos e duplicatas

- **Chave estável:** `comics.id` (inteiro). O caminho absoluto canônico (`path`, único) é um atributo, não a identidade.
- **Impressão digital (`fingerprint`):**
  - arquivos: BLAKE3 de todos os bytes;
  - pastas: BLAKE3 da lista ordenada `(nome, tamanho)` das páginas + bytes da primeira página.
- **Na importação:**
  1. mesmo caminho já catalogado → "Já está na biblioteca";
  2. mesma impressão de um item cujo arquivo sumiu → **relocalização**: o item existente passa a apontar para o novo caminho, mantendo progresso, favoritos e coleções;
  3. mesma impressão de um item presente → "Duplicata" (padrão) ou importação como novo item (Configurações › Biblioteca);
  4. mesmo nome com conteúdo diferente → item novo (o nome nunca é usado para deduplicar).
- **Arquivos movidos/excluídos:** verificados ao iniciar (em segundo plano), ao abrir detalhes e ao abrir o leitor. O item fica marcado como ausente; os detalhes oferecem "Localizar arquivo…", que compara a impressão digital e pede confirmação se o conteúdo for diferente.
- **Pastas monitoradas** (`folders.rs`, M06): uma thread própria procura nas pastas escolhidas ao abrir o app (antes da verificação de ausentes) e as observa com `notify`. Um arquivo só entra quando tamanho e data param de mudar por 3 s e nenhum programa o tem aberto para escrita; passa pelo mesmo `process_one`, então duplicatas e religações seguem as regras acima. Repetidos e arquivos que não abrem ficam em `library_folder_skips` e só são relidos quando mudam. Uma pasta inteira inacessível (rede, disco externo) não marca nada como ausente, nem na verificação da abertura; arquivos do OneDrive só na nuvem (atributos `RECALL_ON_*`/`OFFLINE`) não são abertos. A pasta de dados do Prancha nunca é observada.
- **Remover** tira o item do catálogo. **Excluir o original** é opcional, explícito e usa a Lixeira do sistema (`trash`), nunca exclusão definitiva.

## Capas

Ordem: `ComicInfo.xml` (`Page Type="FrontCover"`) → imagem nomeada como capa (`cover`, `capa`, `folder`, `front`, `000_cover`…) → primeira das 5 primeiras páginas que decodificar → **capa substituta**, desenhada pela interface com o título, padrão geométrico e o aviso "Capa indisponível", com o motivo registrado. Miniaturas JPEG de 400 px de largura (sem ampliar imagens pequenas; tiras muito altas são recortadas no topo), em `cache/covers/<id>.jpg`. `COVER_PARAMS_VERSION` invalida miniaturas quando os parâmetros mudam; limpar o cache recria todas em segundo plano sem tocar no progresso.

## Progresso de leitura

`reading_progress(comic_id, page_index, page_count, scroll_ratio)`. A interface agrupa gravações (700 ms nos modos paginados, 1 s na rolagem) e força a gravação ao sair do leitor, trocar de HQ, ocultar a janela e no fechamento (`onCloseRequested`). Chegar à última página marca "Concluído"; HQs concluídas recomeçam da página 1 mantendo o estado. Na rolagem vertical, `scroll_ratio` guarda a posição dentro da página.

**Modo e direção por obra (migração 0012).** `comics.reader_mode` e `comics.reader_direction`, e `online_series.reader_mode` e `online_series.reader_direction`, guardam o que a pessoa escolheu no leitor para aquela HQ ou obra; `NULL` segue `reader.mode` e `reader.direction`. Trocar o modo, a direção ou usar o atalho de direção grava só na obra (`comic_set_reader_mode`, `comic_set_reader_direction`, `series_set_reader_mode`, `series_set_reader_direction`). "Usar como padrão", no painel do leitor, grava o que está na tela nas configurações sem mexer nas escolhas de cada obra, e "Voltar ao padrão", nos detalhes da HQ, limpa a escolha. Na importação, `Manga=YesAndRightToLeft` no ComicInfo grava `reader_direction = 'rtl'`; a importação só cria HQs novas, então nunca passa por cima de uma escolha. A detecção de páginas em tira escolhe webtoon sem gravar nada numa HQ da biblioteca (ela se repete a cada abertura); numa obra das fontes, ela continua gravando o modo, para os próximos capítulos.

**Clique nas laterais e arrasto (`reader.clickZones`).** `usePagePointer` (`src/features/reader/usePagePointer.ts`) trata os eventos de ponteiro que sobem do `data-reader-viewport`. Andar mais de 6 px entre descer e subir é arrasto: com a página maior que a janela, o arrasto com o botão esquerdo rola a área de leitura (`setPointerCapture`, cursor `grab`/`grabbing`), com a opção ligada ou não. Com `reader.clickZones = "sides"`, o clique decide a ação por `clickZoneAction` (`src/domain/reader.ts`): 30% de cada lado viram a página conforme a direção (ou rolam uma tela no modo contínuo) e os 40% do centro mostram ou escondem os controles; no modo de página, o duplo clique no centro alterna o ajuste e 200% no ponto clicado. Nada disso responde na Leitura Guiada, com um painel aberto ou com os atalhos na tela, e os botões dentro da página mantêm o clique deles.

## Leitura Guiada

Roda inteira no computador, sem OCR, rede ou dependência nova. Fica dentro do leitor: ao sair, a página e o estado de leitura continuam como estavam.

**Detecção (`crates/prancha-core/src/guided/`).** A página é reduzida a 1600 px no lado maior. `panels` encontra os quadros pelas calhas (XY-cut, mais ilhas). `balloons` procura áreas de cor contínua cujas letras aparecem como buracos alinhados, o que vale para qualquer idioma e para papel branco, colorido ou escuro. Dois balões colados são separados no pescoço entre eles; texto solto sobre um fundo vira uma região em volta das letras. `classify` escolhe o tipo pela forma e pela cor. Letras muito maiores que as da página são onomatopeias e ficam de fora, a não ser que estejam num balão de verdade ("RAHHH!").

**Ordem (`order.rs`).** XY-cut recursivo sobre quadros e balões, invertendo os dois em direita→esquerda. A direção só entra na leitura do resultado, então a mesma análise vale para os dois sentidos.

**Persistência (`store.rs`, migração `0002`).** `guided_pages` guarda os quadros e a validade da análise (impressão digital do arquivo e `DETECTOR_VERSION`); `guided_regions` guarda as regiões separadas por `source` (`auto` ou `user`); `guided_corrections` diz quais páginas têm correção. Refazer a análise nunca toca no que o usuário corrigiu. Cada região tem id, página, retângulo normalizado, tipo, ordem, confiança, estado de revisão e o contorno do balão.

**Tela (`GuidedReader.tsx`, `domain/guided.ts`).** A página fica parada, inteira e acima dos controles, sem escurecer. Cada balão é uma cópia recortada no próprio contorno e posicionada sobre o original: `computePop` calcula o tamanho (o suficiente para ler, sem cobrir a página toda) e mantém o balão inteiro na tela. A cópia é montada já no tamanho final, para não perder nitidez, e só `transform`, `opacity` e `filter` animam, por isso entra e volta sem emenda e qualquer gesto pode interromper. Sem contorno conhecido (região desenhada à mão, movida ou de texto solto), o recorte é um retângulo arredondado. Em PDF, o recorte vem de uma imagem desenhada uma vez pelo PDF.js.

**Correção (`RegionEditor.tsx`).** Adicionar, mover, redimensionar, excluir, trocar o tipo e reordenar sobre a própria página. Mover ou redimensionar descarta o contorno, porque a região deixa de coincidir com o balão detectado.

**Limites conhecidos.** Texto branco direto sobre o céu passa despercebido; dois balões unidos por um pescoço largo viram uma região só; o tipo é aproximado (legenda pode virar sussurro); logotipos de capa podem aparecer como "Outro texto"; o contorno guarda só o extremo esquerdo e o direito de cada faixa, então o vão entre dois lóbulos sobrepostos vem junto no recorte. Nenhum mangá real foi testado.

## Atualizações

Usa o `tauri-plugin-updater` e as GitHub Releases, sem servidor próprio. Toda a rede e toda a conferência ficam no backend (`updates.rs`, `commands.rs`): a CSP da interface continua sem endereços externos, e os comandos JS do plugin não são liberados.

**Origem.** O aplicativo lê `releases/latest/download/latest.json`, gerado por `scripts/updater-manifest.mjs` em cada release. O "latest" do GitHub não inclui pré-lançamentos nem rascunhos, e esse endereço não gasta o limite da API. A API só é usada para o histórico nas configurações, no máximo uma vez por hora, salvo pedido da pessoa. Builds de depuração não acessam a rede.

**Early Access.** Com a opção `updates.earlyAccess` ligada (Configurações → Atualizações, só naquele aparelho), `update_channel` lê a lista de releases pela API do GitHub, porque o "latest" nunca é um pré-lançamento, e usa o `latest.json` da maior versão publicada entre as oficiais e as prévias `X.Y.Z-ea.N`. São as mesmas conferências de origem, assinatura e SHA-256. Custa uma consulta à API por abertura, dentro do limite de 60 por hora por endereço de internet. Desligar esconde na hora uma prévia já encontrada; quem está numa prévia fica nela até sair uma versão oficial maior.

**Conferências antes de instalar.** A versão é comparada por semver e precisa ser do canal da pessoa (estável, ou também prévia no Early Access) e maior que a instalada. O pacote precisa estar na pasta da versão anunciada, nas releases configuradas no próprio aplicativo. O plugin escolhe o pacote pelo sistema, pela arquitetura e pelo tipo de instalação (NSIS ou MSI) e confere a assinatura minisign, que também declara a versão (`requireSignedVersion`). Depois vem o SHA-256 do manifesto. O download fica em memória: nada toca a instalação até o instalador abrir. O instalador é o do Tauri com as telas do Prancha (ver [RELEASING.md](RELEASING.md)), em modo passivo: mostra só o progresso e reabre o aplicativo. Ele não mexe na pasta de dados.

**Estado (`updates.state`, tabela `settings`).** Sobrevive a um fechamento inesperado. `reconcile`, a cada início, é o único lugar que dá uma atualização por concluída, porque a prova é a versão nova estar rodando: compara a versão em execução com `installedVersion` e abre as novidades. Se `pendingVersion` ficou maior que a versão em execução, o instalador não terminou, e a próxima abertura avisa. As notas ficam em `updates.releases`, copiadas das releases: as da versão baixada são gravadas antes do download, para a janela de novidades funcionar sem internet.

**Tela (`features/updates/`).** `updates-context.tsx` faz uma verificação por abertura, sem segurar a interface, e não abre nada sobre o leitor ou a configuração inicial. Recusar grava a versão: ela só fica no indicador do menu lateral até surgir outra mais nova. Erros de verificação automática ficam em `updates.log`, na pasta de dados, sem aparecer para a pessoa.

**No Android.** O plugin do Tauri não existe no celular, então `updates.rs` e `commands.rs` fazem o mesmo caminho por conta própria, com a mesma configuração (`plugins.updater` de `apps/android/src-tauri/tauri.conf.json`, igual à do desktop, conferida em `tests/release.test.ts`). O `latest.json` traz a entrada `android-aarch64`; `apk_from_manifest` aplica as mesmas regras de versão e de origem e só aceita um `.apk`. O download vai direto para a pasta de cache do app (`UpdatePlugin.kt`), sem ficar inteiro na memória. Antes de abrir o instalador, `verify_apk` confere a assinatura minisign com a chave pública do app, a versão declarada nela e o SHA-256 do manifesto; um APK recusado é apagado. O instalador do Android pede a confirmação da pessoa (e, na primeira vez, a permissão de instalar apps do Prancha) e ainda recusa um APK assinado com outra chave que não a do app instalado. Como no desktop, só a próxima abertura confirma a atualização.

**Limites conhecidos.** Com o MSI, o Windows pede a confirmação depois que o aplicativo já fechou: se a pessoa recusar, ele não reabre sozinho, e o aviso aparece na próxima abertura. Falta de disco durante a escrita do instalador e falta de permissão têm mensagem própria, mas só foram testadas por mapeamento de erro.

## Extensões

Extensões acrescentam fontes de leitura em Explorar. São componentes WebAssembly executados pelo Wasmtime 48, sem WASI: a decisão e as medições estão na [ADR 0001](adr/0001-runtime-de-extensoes.md), e o guia, os formatos e o modelo de segurança em [`docs/extensions/`](extensions/README.md).

```
repositório (prancha-repo.json, índice e pacotes assinados)
   │ extensions/repository.rs   manifesto, chave fixada, índice assinado, catálogo no SQLite
   │ extensions/install.rs      pacote: tamanho, SHA-256, assinatura, fontes iguais às declaradas
   ▼
extensions/runtime.rs           Source Engine: instância por chamada, fuel, epoch, memória, sem WASI
   │ extensions/net.rs          única saída de rede: HTTPS, DNS próprio, hosts autorizados
   ▼
extensions/sources.rs           API de fontes, classificação de conteúdo, obras e capítulos no SQLite, capas
   ▼
extensions/downloads.rs         fila persistente → CBZ → import::process_one → biblioteca e leitor de sempre
```

**Uma biblioteca só.** Um capítulo baixado é um CBZ importado pelo mesmo caminho de qualquer arquivo. `online_chapters.comic_id` liga o capítulo à biblioteca com `ON DELETE SET NULL`: remover o item da biblioteca, a extensão ou o repositório não apaga o resto. A biblioteca e o leitor não dependem de nenhuma tabela nova.

**Leitura sem baixar.** `sources::open_chapter` pede a lista de páginas à fonte e guarda só na memória, em `ChapterPages`. Cada imagem chega pelo protocolo do app, com as mesmas regras de rede e de imagem dos downloads. O progresso fica em `chapter_progress`, ligado ao capítulo. O leitor é o mesmo da biblioteca: `ReaderContent` diz de onde vêm as páginas e como salvar a posição. Os capítulos entram em sequência, numa numeração de páginas única que só cresce no fim: `chapterAt` traduz essa numeração para o capítulo e a página de verdade, e por isso rolar para cima não traz capítulos anteriores ao que foi aberto.

**Plugin.** `plugins.online` é um interruptor da interface para código que já vem no app, e não um pacote à parte. Desligar tira as telas do menu e chama `online_stop`, que pausa os downloads e para o Suwayomi. A migração 0004 deixa ligado para quem já tinha repositório ou extensão.

**Obras na biblioteca.** Uma obra guardada não vira HQ: fica em `online_series`, com `favorite` e `series_collections` (migração 0005), e `series_library` devolve as favoritadas, acompanhadas, em coleção ou com progresso online. `domain/library-items.ts` mistura essa lista com a das HQs no Início, na biblioteca e nas coleções, na ordem que a tela pediu. `reading_of` calcula onde a leitura continua. Uma obra guardada nunca é podada, e `remote_id` é o identificador interno do Suwayomi, por isso a pasta `dados` dele não pode ser apagada enquanto houver obras.

**Estado de leitura e capítulos novos.** Cada capítulo de obra tem quatro estados (Não lido, Lendo, Em andamento, Lido) e, à parte, a marca de novo. O estado que dura fica em `online_chapters` (migração 0007: `first_seen_at`, `acknowledged_at`, `reading_started_at`, `last_read_at`, `completed_at`, `manual_unread`); a sessão do leitor fica em `reading_sessions` e é fechada na abertura do app se uma queda a deixou aberta. `extensions/reading.rs` grava as transições, e `packages/shared/src/domain/reading-lifecycle.ts` decide, no leitor, o que é início efetivo e o que é chegar ao fim. Só obras acompanhadas geram capítulos novos, e a primeira sincronização é o ponto de referência. Detalhes em [ADR 0003](adr/0003-progresso-de-leitura.md).

**Sem filtro +18.** O Prancha não esconde conteúdo adulto: a classificação que repositórios e fontes declaram (`contentRating`, `extension_sources.rating`) fica só como informação. A migração 0010 apagou a classificação por evidências, a marca `adult` e as preferências `content.adult` e `content.suspect`. Como a lista do Mihon pode vir sem gêneros, `classification` em `online_series` diz se os detalhes já foram conferidos: `pending` ninguém consultou, `unknown` a fonte não informa, `known` há gêneros. `sources::store_page` consulta os detalhes do que está `pending` antes de responder, com até 4 consultas ao mesmo tempo por fonte, para o bloqueio abaixo ver os gêneros antes de a obra aparecer.

**Sexualização de menores.** `extensions::minors` procura rótulos e combinações no título e nos gêneros. A obra é apagada com a capa e as páginas temporárias, e `blocked_series` guarda só o endereço, para não consultar de novo. `sources::forget_blocked` faz o mesmo no início com o que já estava guardado. Capítulos na biblioteca são arquivos da pessoa e ficam.

**Verificação anti-robô.** `source_verify` abre a janela `verificacao` no endereço do capítulo, da obra ou da fonte, e espera ela fechar. O Prancha só lê os cookies dali (`cookies_for_url`) e fecha a janela ao ver `cf_clearance`. Depois para o Java, grava `cookie_store.xml` e deixa o próximo uso iniciar o servidor. O protocolo `prancha://` recusa tudo que não venha da janela `main`, porque as respostas dele têm `Access-Control-Allow-Origin: *`.

**Passagem automática da verificação.** O servidor das fontes do Mihon sabe pedir a passagem da verificação a um serviço no protocolo do FlareSolverr (`flareSolverrEnabled`, `flareSolverrUrl`). Quem atende é o próprio Prancha (`extensions/solver.rs`): um endereço em 127.0.0.1, porta aleatória e um segredo de 128 bits no caminho, aberto na inicialização (`start_solver`). Para cada `request.get`, `commands::solve_automatically` abre o site na janela `verificacao-automatica` (navegador do sistema, anônima, fora da tela, sem foco e fora da barra de tarefas, com o mesmo agente do servidor) e espera até 25 s pelo `cf_clearance`; os cookies voltam na resposta e o servidor os usa. Só sites públicos em HTTPS abrem (`Net::check`), uma janela por vez, a liberação de um host vale 60 s para os pedidos seguintes, e um host que não liberou dentro da espera recebe a mesma recusa por 60 s, sem outra janela. Se o site pedir um clique, o tempo esgota, a resposta é um erro com "Cloudflare" no texto e a tela oferece "Verificar no site". A opção `sources.autoVerify` (Plugins › Acesso aos sites) desliga tudo isso sem reiniciar o servidor.

**DNS sobre HTTPS.** A opção `sources.dns` (Plugins › Acesso aos sites; padrão `system`) escolhe quem resolve os nomes dos sites das fontes. Com AdGuard, Cloudflare ou Google, `extensions/doh.rs` consulta o provedor no formato padrão (RFC 8484, POST `application/dns-message`), indo direto aos IPs dele e conferindo o certificado pelo nome (cache pelo TTL; provedor fora do ar cai no DNS do sistema) e `net.rs` usa o resultado antes do filtro de endereços públicos. O servidor das fontes do Mihon, que é Java, inicia com `https.proxyHost` apontando para `extensions/dns_proxy.rs`: um túnel `CONNECT` em 127.0.0.1 que só aceita a porta 443 e endereços públicos, resolve o nome pelo provedor e repassa os bytes cifrados. As janelas de verificação também passam pelo túnel, num perfil próprio do WebView2 (`verificacao-dns`). Mudar a opção vale na hora para as extensões próprias e para o servidor das fontes no próximo uso (ele é parado). Atualização do app, MyAnimeList, sincronização e telemetria seguem com o DNS do sistema.

**Rede.** Tudo que sai em nome de um repositório ou de uma extensão passa por `net.rs`. A interface recebe capas e páginas pelo protocolo do app, em `/online-cover/<id>` e `/online-page/<capítulo>/<índice>`, e a CSP continua sem endereços externos.

**Cache das páginas online.** `extensions/page_cache.rs` guarda cada página lida online em `cache/online/<obra>/<capítulo>/<índice>.<ext>`, com o número de páginas em `paginas`. Os nomes das pastas são hashes de extensão, fonte e identificador remoto (não o id do banco, que pode ser reaproveitado), e endereços e cabeçalhos das páginas nunca são gravados. `chapter_page` lê do cache antes da rede, e uma cópia com mais de 24 h só serve se a fonte falhar; `open_chapter` usa o número de páginas gravado; o download copia do cache as páginas ainda válidas e só pede a lista à fonte se faltar alguma. Passando de 1 GB, saem os capítulos gravados há mais tempo, até 90% do limite; na abertura do app, os vencidos. Obra bloqueada apaga o que tinha no cache. Configurações › Armazenamento mostra o tamanho e limpa.

**Fila das páginas online.** `extensions/page_queue.rs` limita a 4 as buscas de página ao mesmo tempo e entrega cada vaga ao pedido mais perto da página em foco do capítulo (a de agora e as seguintes primeiro; as anteriores pesam o dobro). `open_chapter` marca o início, e o leitor manda `chapter_focus` a cada página. Depois de um salto, os pedidos anteriores ao salto que ficaram a mais de 4 páginas para trás ou 20 para frente desistem (`page_skipped`) sem chegar à fonte; um pedido feito depois do último salto nunca desiste. Com isso, o leitor online pré-carrega 4 visões à frente.

**Ícone e atalhos no Android.** Os três ícones (azul, claro e escuro) são `activity-alias` do `AndroidManifest.xml`, com um ligado por vez, e todos abrem a `PranchaActivity`. Os nomes deles não podem mudar: a tela inicial do celular guarda o do ícone que está nela. Os atalhos do toque longo (`res/xml/shortcuts_*.xml`, um arquivo por ícone) passam pela `ShortcutActivity`, que não tem tela: ela troca o ícone (`AppIcon`) ou abre o app com o pedido, que chega à interface pelo `ShortcutsPlugin` e pelo evento `shortcut:opened` (`apps/desktop/src/app/shortcuts.ts`). De dentro do app, abra a `PranchaActivity` pela classe, e não por `getLaunchIntentForPackage`, que devolve o ícone ligado naquele momento. `scripts/android-shortcuts-smoke.sh` confere tudo isso no emulador do CI.

**Widgets no Android.** Os onze widgets (`Widgets.kt`) funcionam com o app fechado, então não dependem da interface nem do Tauri. O núcleo grava o que eles mostram em `widgets/estado.json`, na pasta de dados (`prancha-core/src/widgets.rs`): leituras, capítulos novos, estante, recomendações do dia, leituras do mês e a página em que a leitura mais recente parou, já com os quadros achados pela leitura guiada. A leitura do banco não migra nada: um banco que o app ainda vai atualizar deixa os widgets como estavam. O Kotlin lê esse arquivo (`WidgetState.kt`) e desenha cada widget como uma imagem (`WidgetCanvas.kt` e `WidgetArt.kt`), porque o `RemoteViews` não desenha painéis inclinados nem usa a fonte do app. Por cima da imagem vão só as áreas de toque, com o nome que o leitor de tela fala, e o relógio, que é o `TextClock` do sistema e por isso usa a fonte do celular. Cada widget decide o que mostrar pelo espaço em dp, e não por uma lista de tamanhos. As imagens de um widget dividem um limite de memória, porque o Android recusa mais do que uma tela e meia.

Os widgets são refeitos quando a pessoa sai do app, depois da verificação das obras acompanhadas e, nos que mudam com o tempo, a cada uma ou três horas. As capas que faltam e as recomendações do dia só são buscadas com o app aberto, que é quem tem as extensões carregadas. O toque abre a `PranchaActivity` com `prancha-widget:<tela>:<id>`, que chega à interface pelo mesmo caminho dos atalhos do ícone. Os nomes das classes `*Widget` não podem mudar: a tela inicial guarda o de cada widget que está nela. As imagens da lista de widgets (`res/drawable-xhdpi/widget_preview_*.webp`) saem do próprio desenho, com obras inventadas. `scripts/android-widgets-smoke.sh` põe um widget na tela inicial do emulador do CI.

**Endereço das obras do Mihon.** O `remote_id` de uma obra ou capítulo de fonte do Mihon é `<fonte>:<endereço>` (`extensions/address.rs`), o mesmo no Windows e no Android. O Suwayomi só atende pelos números do banco dele, que mudam de um PC para outro, então `extensions/suwayomi.rs` procura o número pelo endereço a cada chamada; uma obra que o servidor nunca viu (veio da sincronização ou de um backup) é registrada nele por um backup do Mihon com ela só, sem consultar a fonte. A capa no Windows é `<fonte>:obra <endereço>`, porque o servidor não informa o endereço da imagem.

Até a 0.15, o Windows guardava o número. `extensions/identity.rs` faz a troca, uma obra por transação e mantendo os ids do Prancha, então progresso, coleções, marcadores, downloads, avisos e associações com o MAL continuam ligados a ela. `settle` converte pelo banco do Suwayomi do próprio PC (antes da verificação da biblioteca e das listas de Explorar) e só aceita um número se a fonte e o título conferirem, ou os capítulos. O que não confere veio do backup de outro PC: `ensure`, ao abrir ou verificar a obra, a procura na fonte pelo título igual e pelos capítulos, e sem uma resposta única deixa tudo como estava, com um aviso na página dela. Se a obra já existia também com o endereço, as duas viram uma, com as regras de conflito da sincronização.

**Grupos de tradução.** `online_chapters.scanlator` vem da ponte do Mihon (o contrato WebAssembly 1.0 não tem grupo). Os grupos escondidos de cada obra ficam em `series_hidden_groups` (`''` é "sem grupo"), e uma expressão só, `sources::HIDDEN_SQL`, tira os capítulos deles da lista, das contagens, do contador de novidades, do aviso de capítulo novo e do anterior/próximo do leitor. Nada é apagado: progresso e estado continuam no capítulo.

**Obra parecida.** `extensions/similar.rs` (M24) compara a obra aberta com as guardadas pelo título normalizado (`title_key`) ou pelo mesmo id do MyAnimeList, e com as HQs locais pela coluna `series`. Um título vazio depois de normalizado não casa com nada. A página da obra só avisa: nada é bloqueado nem juntado.

**Explorar aos poucos.** A maioria das fontes não traz os gêneros na lista, e nenhuma obra aparece (nem o título dela) antes de os detalhes passarem pelo bloqueio de menores. `sources::browse` devolve a página assim que a fonte responde: as obras já conferidas, a ordem e os números das que faltam (`pending`). `explore-store.ts` guarda o lugar de cada uma com um esqueleto e chama `series_check` das primeiras para as últimas, só até completar a leva da tela (10 obras; numa pesquisa, a página toda), quatro por vez em cada fonte. `popular`, `latest` e `search`, que conferem a página inteira antes de responder, seguem em uso nos Recomendados e em "Trocar de fonte".

As extensões limitam os pedidos por segundo ao site, então a fila de cada fonte é uma só: enquanto a pessoa espera uma obra (`open_series_now`) ou um capítulo (`open_chapter`), `Core::foreground` faz a conferência das listas e a verificação da biblioteca darem a vez. Nas fontes do Mihon, abrir uma obra é um pedido só (`fetchMangaAndChapters` no Suwayomi, `getMangaUpdate` com os dois pedidos no Android).

**Antes de a pessoa pedir.** Quatro segundos depois da abertura, com a leitura online ligada e uma extensão do Mihon habilitada, `sources::warm_up` inicia o Suwayomi (no Android, carrega as extensões). As últimas listas de Populares e Recentes ficam no `localStorage`, só com os números das obras: a tela abre com elas (`series_cards`) e só consulta a fonte se passaram de 15 minutos. Oito segundos depois da abertura, `prefetchExplore` atualiza Populares das até seis fontes usadas por último; quem nunca abriu Explorar não gera consulta nenhuma.

**Falhas das fontes.** `extensions/failure.rs` traduz a exceção da extensão em um código, uma frase para a pessoa e o status HTTP (que vai para a telemetria). Uma falha passageira (429, 5xx, tempo esgotado, conexão caída) ganha uma segunda tentativa no que a pessoa está esperando: a lista, a obra e as páginas do capítulo. A conferência das obras e a verificação da biblioteca não repetem.

**Recomendados do Início.** `extensions/suggestions` sugere obras das fontes instaladas a partir da biblioteca, tudo no aparelho. `refresh` roda no fim da abertura do app e depois confere a cada 10 minutos: uma vez por dia, com ao menos três obras com gêneros na biblioteca, pede a primeira página de Populares e de Recentes a até três fontes (primeiro as mais lidas; uma fonte adulta, só se já houver obra dela guardada), pelo mesmo caminho de Explorar, com o bloqueio de menores. `shelf` responde ao Início sem rede e guarda a prateleira do dia. A conta fica em `ranking.rs`: soma dos gêneros das obras pelo peso de cada uma (favorita, acompanhada, capítulos lidos, tempo parada) com TF-IDF, 80% de semelhança e 20% de popularidade na fonte, e MMR para variar. Os gêneros passam por um dicionário de nomes em português, inglês e espanhol, e etiquetas de formato ou andamento não contam. Conteúdo explícito só é sugerido a quem já lê. As candidatas e a prateleira ficam em `sugestoes.json`, na pasta de dados, e não no banco: podem ser refeitas, e uma migração impediria quem testou uma prévia de voltar para a versão oficial. As recusas ("Não me interessa") ficam na configuração `suggestions.dismissed` e vão no backup.

**Ações em lote.** `batch.rs` (M26) aplica a mesma ação a HQs e obras selecionadas numa transação só (`library_batch`): favoritar, marcar como lido ou não lido (marcação manual, nunca vai ao MyAnimeList), pôr numa coleção e remover do catálogo (os arquivos ficam). Baixar põe na fila os capítulos das obras, sem os de grupos escondidos. A seleção fica na tela (`features/library/selection.tsx`): Ctrl+clique, Shift+clique na ordem da lista filtrada, Ctrl+A e Esc.

**Novidades.** `extensions/chapter_feed.rs` (M21) lista os capítulos das obras da biblioteca que chegaram depois da primeira sincronização de cada uma (`first_seen_at` maior que o mínimo da obra), sem grupos escondidos, do mais recente ao mais antigo, com cursor pelo instante de chegada (um lote nunca fica dividido). A tela é Notificações › Capítulos novos, por dia no fuso local. As colunas de capítulo são as mesmas de `chapters_of` (`sources::chapter_columns`, `chapter_from_row`).

**Ajustes de imagem.** O leitor (M11) junta escurecer, tons de cinza e inverter num `filter` CSS (`pageFilter`) e o publica em `--page-filter` na raiz; só as páginas (`.p-page` em `PageView`) o usam, e a Leitura Guiada o anula. Capas, miniaturas e o arquivo ficam intactos.

**Histórico de leitura.** `reading_log.rs` guarda cada leitura de um capítulo ou de uma HQ para o Recap do ano (`reading_log` e `reading_works`, migração 0018): início, fim, tempo lendo, páginas vistas, modo, sistema e fuso, com uma ficha da obra que não depende da biblioteca. Quem mede é o leitor (`packages/shared/src/domain/reading-log.ts`, ligado em `useReadingLog.ts`), e a HQ baixada de um capítulo conta como o capítulo. Um gatilho acompanha a troca de endereço das obras do Mihon, e **Trocar de fonte** junta os dois históricos (`carry`). Com a conta, o histórico dos aparelhos se junta (`sync/history.rs`, migração 0019, [SINCRONIZACAO.md](SINCRONIZACAO.md)). Detalhes em [ADR 0003](adr/0003-progresso-de-leitura.md).

**Recap.** As telas do ano (`features/recap/`) saem desse histórico e são montadas no aparelho, no PC e no Android. `recap.rs` entrega o histórico cru (`recap_history`, que antes espera até 6 s pelas leituras dos outros aparelhos da conta); as contas são de `packages/shared/src/domain/recap.ts` (`buildRecap`), que só usa leituras terminadas e devolve `null` no que não tem dado: a tela não entra. Leituras sem tempo medido (as de 2026) fazem o ano contar capítulos em vez de horas, e um ano que não está inteiro mostra o período na capa. Um ano aparece a partir de 5 capítulos, e até fevereiro o que abre é o que acabou. `scenes.ts` monta cada tela, `stage.ts` move a câmera entre elas (GSAP), `covers.ts` traz as capas antes de abrir e `share-image.ts` desenha a imagem de salvar e compartilhar (`recap_image_save`, `recap_image_share`; no PC, compartilhar é copiar). Tudo fica num shadow DOM, para o visual não misturar com o do app, e só carrega quando a tela abre. Em dezembro e janeiro o Início convida, até a pessoa abrir (`season.ts`). As pinturas são de David Revoy (CC BY 4.0, ver `features/recap/art/LICENCA.md`) e pedem o crédito da última tela. Título, autor e gênero vêm das fontes: passe por `esc` antes de pôr no HTML.

**Marcadores.** `bookmarks.rs` (M15) guarda páginas marcadas numa HQ ou num capítulo (`bookmarks`, migração 0015). A HQ baixada de um capítulo marca o capítulo (`resolve`), então o marcador sobrevive ao download, à exclusão do arquivo e à religação; se a obra sai da biblioteca e o arquivo fica, um gatilho passa os marcadores para a HQ. No leitor, cada `ReaderChapter` traz o alvo, e a tecla B marca a página dentro do capítulo. As rotas `reader` e `chapter` aceitam `page` para abrir num marcador.

**Ordem e ações em massa dos downloads.** A fila segue `created_at`. "Baixar agora" (`download_now`) põe o download à frente de todos e, se a fonte dele ou os três trabalhadores estiverem ocupados, devolve um deles à fila com as páginas já salvas. "Pausar todos" e "Cancelar todos" travam a fila até mudar tudo, para nenhum trabalhador começar o próximo no meio.

**Downloads que falham.** Cada página é gravada em `downloads/tmp/<id>` (`.part` e depois `rename`). Rede caída, demora e respostas 408, 429 e 5xx são pedidas de novo até 3 vezes, com espera de 2, 4 e 8 s (ou o `Retry-After` do servidor, se for maior, até 60 s); cada tentativa passa de novo pela vez da fonte (`wait_turn`), e cancelar ou pausar durante a espera vale na hora. 404, bloqueio de endereço, imagem inválida e limites falham de primeira. Numa falha, as páginas salvas ficam, inclusive depois de reabrir o app, e "Tentar de novo" continua da primeira que faltou; o temporário sai no sucesso, no cancelamento, ao limpar o histórico e quando a obra é bloqueada. Antes de começar e antes de montar o CBZ, a unidade dos downloads precisa ter 200 MB livres ou o dobro do que o capítulo já ocupa (`download_disk_full`, sem caminho na mensagem). Cada nova tentativa vai para o registro de diagnóstico, com o número do download e a página, sem endereço.

**Sem polling.** Os downloads avisam por evento (`downloads:changed`), e a fila usa `Condvar`. A sincronização roda a pedido e, na abertura do app, para os repositórios consultados há mais de 24 h, sempre com `ETag`. Pesquisas e obras abertas são canceladas quando a tela muda.

**Limites conhecidos.** A compilação de um componente não pode ser interrompida. O comportamento de rede das extensões nativas foi provado contra servidores locais e, em HTTPS público, só com a demonstração. As fontes do plugin foram conferidas com sites de verdade uma vez, sem teste permanente.

**Versões novas das extensões.** `extensions/updates.rs` conta as extensões instaladas cuja versão nova vem do próprio repositório, com a chave da instalação, e roda neste Prancha. Depois de cada sincronização (na tela ou na abertura), `notify` grava um aviso `extension_updates` por versão nova (chave `extension:update:<id>:<versão>`, somadas por 7 dias) e manda `extensions:updates { count }`, que a navegação mostra no item Extensões. `update_all` passa cada uma por `install::update`, com todas as conferências, isola as falhas e deixa para a revisão uma a uma as versões que pedem permissões novas (`new_permissions`).

## Central de notificações

Um histórico que fica no SQLite, separado dos avisos temporários (`Toast`), que continuam para respostas imediatas a uma ação. Uma notificação nunca é dona de nada: ler, deixar de ler ou remover mexe só nela, nunca no capítulo, na obra, no progresso ou na novidade do capítulo.

```
evento (capítulos novos, download, atualização, importação, arquivos ausentes, sincronização)
   │ NewNotification: tipo, referências, chaves de evento
   ▼
notifications::record     transação: deduplica, agrupa, respeita preferências, decide a nativa
   │ notifications:changed { unread, created }
   ▼
NotificationsProvider     contagem global, cache do popup, ações → useNav
   ├─ NotificationBell    sino + badge no menu lateral, popup com as 8 mais recentes
   └─ NotificationsScreen histórico paginado, filtros, seleção múltipla
```

**Banco (migração `0008`).** `notifications` guarda tipo (`kind`), categoria, título, texto, `series_id`/`chapter_id`/`comic_id` (chaves estrangeiras com `ON DELETE SET NULL`), a ação principal, um `payload` JSON com contagem e versão, `group_key`, `created_at`, `updated_at` e `read_at`. `notification_chapters` liga a notificação aos capítulos que ela anuncia, com `ON DELETE CASCADE` dos dois lados. `notification_events` guarda cada chave de evento já anunciada. Índices: recentes (`created_at DESC, id DESC`), por categoria, parcial de não lidas, por obra e parcial de grupo. `id` usa `AUTOINCREMENT`, para o clique numa notificação nativa antiga nunca cair em outra.

**Deduplicação.** Cada evento tem uma chave estável pelo tipo e pelas referências: `chapter:new:<obra>:<id remoto>`, `download:completed:<capítulo>:<pedido>`, `download:failed:<capítulo>:<pedido>:<fim da tentativa>`, `update_available:<versão>`, `update_installed:<versão>`, `update_failed:<versão>`, `import:problems:<tarefa>`, `library:missing:<HQ>:<verificação>`, `sync:failed:<obra>:<dia>`. `record` insere a chave com `INSERT OR IGNORE` na mesma transação da notificação: um evento repetido não grava nada, e a chave fica mesmo depois de a notificação ser removida, marcada como não lida ou de a categoria ser desligada. Eventos diferentes têm chaves diferentes, então nada legítimo é descartado.

**Capítulos novos.** `sources::open_series` (também usado por `refresh_following`) recebe de `store_chapters` só os capítulos marcados como novos naquela sincronização de uma obra acompanhada, e `notifications::chapters_discovered` monta a notificação ligada a eles. A novidade do capítulo (`acknowledged_at`) e a leitura da notificação são independentes: uma não altera a outra. Uma obra que não pôde ser verificada em `refresh_following` vira um aviso de sincronização com o motivo e "Verificar de novo"; as fontes são consultadas até cinco ao mesmo tempo, uma falha passageira ganha uma segunda pergunta, e uma fonte que falha três vezes seguidas é deixada de lado, com as obras que faltavam contadas no mesmo aviso. No Android, `check_following` faz isso a cada 6 horas com o app fechado (`FollowWorker`, pelo WorkManager): as extensões do Mihon pertencem ao processo, e não à tela, então sem o plugin o núcleo as alcança pela JNI (`MihonBackground`). Uma falha passageira só vira aviso depois de três tentativas, com dez minutos entre elas, e o que o Android interrompe volta para a fila sem contar como falha. Na abertura do app, `sources::check_library` faz o mesmo com todas as obras online da biblioteca, em segundo plano: espera 10 s depois da abertura, pula as consultadas nos últimos 15 minutos, começa pelas acompanhadas, consulta no máximo duas fontes ao mesmo tempo, uma obra de cada vez em cada fonte e com pelo menos 1,5 s entre elas (ou o intervalo que a fonte pede), e desiste da fonte depois de três falhas seguidas, sem aviso. Com a leitura online desligada, nada é consultado. A biblioteca recebe `library:changed` no fim de cada fonte e, a cada poucos segundos, quando aparece uma capa que faltava.

**Agrupamento.** Capítulos novos e downloads da mesma obra, e falhas de sincronização, somam na notificação ainda não lida do mesmo grupo criada há pouco (30 minutos; 6 horas para sincronização). O título e o texto são refeitos com a contagem ("One Piece recebeu 5 capítulos novos"), e a ação principal muda de "Abrir capítulo" para "Abrir obra" quando passa de um. Uma notificação lida não recebe novidades escondidas: o próximo evento cria outra.

**Badge.** A contagem é `count(*)` das não lidas visíveis, pelo índice parcial. A interface pede uma vez ao abrir; depois, cada gravação ou alteração devolve a contagem nova, e o evento `notifications:changed` a leva a todas as telas.

**Popup e tela.** O popup consulta o banco só quando chegou notificação nova desde a última abertura; leituras e remoções feitas pela interface ajustam as listas abertas sem nova consulta. A tela pagina por cursor (`created_at`, `id`), 30 por vez, e uma notificação nova entra no topo sem perder as páginas carregadas.

**Ações.** O destino nunca é uma rota guardada. `notification_target` lê as referências da própria notificação, confere se a obra, o capítulo ou a HQ ainda existem e se o plugin de leitura online está ligado, e só então a interface navega pelas rotas de sempre. Se falhar, a notificação continua como estava e a pessoa vê o motivo. Nenhuma ação apaga ou altera dados.

**Retenção.** A cada início, `prune` apaga lidas com mais de 90 dias, qualquer uma com mais de um ano e o que passar de 2000. Chaves de evento ficam 400 dias.

**Notificações do sistema.** `tauri-plugin-notification` 2.8 (oficial), chamado só pelo backend: a interface não recebe permissões novas. Só capítulos novos, nova versão disponível e problemas de sincronização (downloads concluídos, para quem ligar), só na criação (somar num grupo não repete o aviso) e só com a janela fora de foco. Desligar ou silenciar não muda nada na central. Um clique traz a janela para a frente e executa a ação da notificação pelo mesmo caminho do popup.

**Limites por plataforma.** No desktop, o plugin sempre responde que a permissão foi concedida: se o sistema bloquear o Prancha (Windows: Configurações › Notificações; macOS: Ajustes › Notificações), o aviso simplesmente não aparece, e o botão de teste nas configurações serve para conferir. No Windows, o clique só chega enquanto o aviso está na tela, não depois de ele ir para a Central de Ações. No Linux, depende de um servidor de notificações compatível com o D-Bus.

## Telemetria

Opcional e desligada até a pessoa aceitar (Configurações › Privacidade, ou o convite único depois da configuração inicial). `telemetry.rs` soma contadores por dia em memória, só com consentimento, e uma thread própria envia lotes a cada 10 minutos para as funções da Vercel em `site/api/telemetry/`, que gravam num schema fechado do Supabase. A rede sai pelo backend, como nas atualizações: a CSP da interface não muda. Revogar para os envios na hora, descarta a fila e apaga o identificador. Nada disso bloqueia a abertura, a biblioteca ou o leitor. O painel dos administradores fica em `site/admin/`. Detalhes, tabelas, RLS e limites em [TELEMETRY.md](TELEMETRY.md).

## Cópias de segurança

`backup.rs`. O backup é o próprio banco SQLite, copiado por `VACUUM INTO` (consistente, sem parar o app): um backup antigo sobe pelas mesmas migrações de `db.rs`, sem um segundo formato para manter. Decisões do mantenedor em [specs/M01-backup.md](roadmap/specs/M01-backup.md).

**Automáticas** em `<dados>/backups/auto/`: `db::open` copia antes de migrar um banco em uso (ficam 2) e não migra se faltar espaço (o dobro do banco, conferido com `GetDiskFreeSpaceExW` no Windows e `statvfs` no Linux), o que cai no diálogo de erro de abertura; uma diária na thread de início, depois da espera da verificação da biblioteca (ficam 4); e uma antes de cada restauração (ficam 2). Cada cópia é gravada como `.parcial` e só então renomeada.

**Portátil** `.prancha-backup`: ZIP com `manifest.json` (`format: 1`, só ganha campos opcionais) e `prancha.db`. A cópia perde, com `secure_delete` e `VACUUM`, `mal_account`, as chaves `telemetry.*` e `diagnostics.*`, `extension_storage` e o histórico de importações. Os pacotes `.wasm` não vão: a prévia lista as extensões sem pacote neste computador, que se reinstalam pelo repositório (com a assinatura conferida de novo).

**Restauração** substitui os dados. `backup_inspect` copia o banco do backup para `restore/validado.db` e confere manifesto, esquema e `PRAGMA integrity_check` sem tocar no banco em uso. `backup_restore` valida de novo, renomeia para `restore/pendente.db` e reinicia o app. Na abertura, antes de `Core::init`, `apply_pending` valida mais uma vez, marca as capas para refazer, faz o checkpoint do WAL do banco atual, guarda a cópia e troca o arquivo com `rename`, depois apaga o `cache/`. Uma queda no meio deixa os dados antigos ou os novos, nunca uma mistura. Se algo falha, o pendente é descartado, os dados ficam como estavam e a interface avisa (`backup_status`). Em build de depuração com `PRANCHA_E2E_PICK_FILE`, o app fecha em vez de reiniciar, para o teste E2E reabrir.

## Registro de diagnóstico

Local e sempre ligado; nada sai do computador. `diagnostics.rs` registra o `tauri-plugin-log` 2.10 (oficial) no `setup`, logo depois de resolver a pasta de dados, para que uma falha ao abrir o banco também fique no arquivo: `<dados>/logs/prancha.log`, 2 MB por arquivo, quatro antigos guardados, hora local, nível Info (Warn para wasmtime, reqwest, tao, wry e outras bibliotecas ruidosas). Com `diagnostics.verbose` (lido direto do banco antes do núcleo abrir), o Prancha passa a Debug na abertura seguinte. Cada linha passa por `redact` antes de ir para o arquivo: pastas da pessoa e de dados, consulta e fragmento de endereços, tokens e senhas, e-mails, e corte em 2 KB.

**Pânicos.** Um gancho grava o pânico no registro (com backtrace só no modo detalhado) e chama o gancho padrão em seguida.

**Downloads sem a tela no Android.** O `DownloadService` segura o processo enquanto há capítulos na fila. Quando a pessoa tira o app dos recentes, o Android destrói a tela, e o Tauri encerraria o processo com um erro nativo. Para isso não acontecer, a `PranchaActivity` diz ao Tauri que a tela vai ser criada de novo (`isChangingConfigurations`), o que mantém o núcleo e a ponte com o Kotlin. Os plugins continuam presos à tela que saiu, então abrir o app de novo começa um processo novo com o mesmo pedido, e a fila segue com as páginas já baixadas.

**Sessão interrompida.** A chave `diagnostics.running` fica ligada enquanto o app está aberto e é apagada no `RunEvent::Exit`. Se estiver ligada na abertura seguinte, `diagnostics_status` informa uma vez, e a interface mostra um aviso com "Copiar relatório". Atualizar não conta como queda: no Windows, o `on_before_exit` do atualizador fecha a sessão antes de o instalador encerrar o processo, e na abertura `updates::forgive_exit` apaga as marcas quando a versão mudou (no Android, quem encerra o app é o sistema). A troca do ícone no Android, que também encerra o processo, fecha a sessão antes (`PranchaNative.closeSession`). Fora esses casos, no Android o app quase nunca passa pelo `RunEvent::Exit`: o sistema encerra o processo parado sem avisar. Por isso, lá a marca sozinha não basta: `exit_reason::settle` procura o fim daquele processo no registro do Android (`Exits.kt`, `ApplicationExitInfo`, do Android 11 em diante) e só mantém as marcas em erro não tratado, erro no código nativo, travamento, abertura que não terminou ou app que sumiu com a tela aberta. O motivo e o lugar da falha vão para o `prancha.log`, só no aparelho. No Android 7 a 10, só os erros do Kotlin são reconhecidos. `scripts/android-exits-smoke.sh` confere isso no emulador do CI. É independente da marca da telemetria (`telemetry.running`), que só existe com consentimento.

**Interface.** Três limites de erro (`components/ErrorBoundary.tsx`): na raiz, por fora de todos os provedores (`main.tsx`, só "Recarregar" e "Copiar relatório"); na tela, em volta da rota atual, deixando a barra lateral de fora e esquecendo a falha ao trocar de rota; e no leitor, com tela própria. Ao cair, o leitor desmonta e `useProgressSaver` grava a posição. `services/diagnostics.ts` manda ao backend os erros fora da renderização (`error`, `unhandledrejection`) e as falhas de página (só o código, uma vez por código em cada capítulo). O backend aceita no máximo 30 mensagens da interface por minuto e só seis escopos fixos.

**Relatório.** `diagnostics_report` monta o texto só quando a pessoa pede: versões, sistema, contagens, extensões instaladas e as últimas linhas do registro e do `updates.log`, filtradas, até 64 KB. Nunca títulos, caminhos, nomes de coleções ou o identificador da telemetria.

**Testes E2E.** Em builds de depuração, `PRANCHA_E2E_FAULT=screen|reader` faz `diagnostics_status` devolver `e2eFault`, e a interface falha de propósito na tela indicada até "Tentar de novo". Em produção o campo não existe.

## Linux

O mesmo aplicativo de desktop, com o WebKitGTK 4.1 no lugar do WebView2. Os pacotes (`tauri.linux.conf.json`) são um AppImage e um `.deb`, por enquanto só como artefato do CI: nada do Linux entra nas releases, no `latest.json` ou nos sites.

**O que muda em relação ao Windows:**

- **Tokens das contas.** `mal/linux_vault.rs` cifra com AES-256-GCM, com uma chave aleatória guardada no chaveiro do sistema pelo Secret Service. Chaveiro bloqueado devolve `vault_locked` e não vence a sessão: a conta espera ele abrir.
- **Suwayomi.** O pacote é o `tar.gz` oficial do Linux, com o Java junto, conferido por tamanho e SHA-256. O processo é aberto com `PR_SET_PDEATHSIG`, para o Java fechar com o Prancha mesmo numa queda.
- **Verificação dos sites.** O Wayland não deixa esconder nem posicionar uma janela de fora da tela, então a tentativa automática fica desligada e a opção não aparece. A pessoa usa "Verificar no site".
- **Placas NVIDIA.** Com o driver proprietário, o `main.rs` define `WEBKIT_DISABLE_DMABUF_RENDERER=1` antes de abrir a janela, porque o WebKitGTK pode mostrar a tela em branco. Quem já define a variável tem a escolha respeitada.
- **Endereços das páginas e capas.** O protocolo é `prancha://localhost/`, e não `http://prancha.localhost/`.

**Testes.** O CI roda os testes do backend no Linux e abre os dois pacotes com `scripts/linux-smoke.mjs`, pelo `WebKitWebDriver`: configuração inicial, importação de uma pasta, capa e página. Dois testes ficam fora por dependerem do ambiente: `linux_vault` (precisa de um chaveiro aberto) e `the_real_component_unpacks_starts_and_stops` (precisa do pacote do Suwayomi em `PRANCHA_SUWAYOMI_PACKAGE`).

## Limites de segurança (`formats/mod.rs`)

Até 20 000 entradas por arquivo, 150 MB por página, 2 MB para `ComicInfo.xml`, imagens de até 30 000 px e 1 GB de alocação na decodificação. Leituras usam `take(limite + 1)` para não confiar no tamanho declarado.

## Design

Tokens de cor em `apps/desktop/src/styles/index.css` (variáveis CSS para claro/escuro, base Primer). Contrastes verificados (WCAG):

| Par | Escuro | Claro |
|---|---|---|
| Texto principal / fundo | 17,4 : 1 | 15,8 : 1 |
| Texto secundário / superfície elevada | 4,95 : 1 | 6,1 : 1 |
| Texto de link (`accent-fg`) / superfície elevada | 6,0 : 1 (`#58A6FF`) | 5,2 : 1 |
| Texto branco / botão primário | 4,6 : 1 (`#1F6FEB`) | 5,2 : 1 |
| Borda de campos / fundo | 4,1 : 1 (`#6E7681`) | 3,5 : 1 (`#818B98`) |

`#2F81F7` (azul pedido) é usado para foco, seleção, ícones e barras de progresso; com texto branco ele dá 3,75 : 1, abaixo de 4,5 : 1, por isso os botões primários usam o tom `#1F6FEB`.
Escala de 12–24 px, espaçamento em múltiplos de 4 px.

### Tipografia

A interface usa uma família só, escolhida em Configurações › Aparência (`appearance.font`) e aplicada por `data-font` no `<html>` (`apps/desktop/public/theme-boot.js` aplica a última escolha antes da primeira pintura). Todas vêm no instalador, como fontes variáveis em WOFF2 divididas por alfabeto (`@fontsource-variable`, licença OFL 1.1): o navegador baixa do próprio app só o arquivo do alfabeto e da família em uso, e nada sai para a internet.

| Opção | Família | Por que está aqui |
|---|---|---|
| Padrão | Hanken Grotesk | Neutra, com desenho compacto que cabe títulos longos de obras em cartões estreitos sem parecer apertada; números e acentos claros. Foi comparada com Inter, Geist, Manrope e IBM Plex Sans em capturas da biblioteca, das configurações e do leitor. |
| Legibilidade | Atkinson Hyperlegible Next | Feita para baixa visão: letras que não se confundem (I, l, 1; O, 0). |
| Clássica | IBM Plex Sans | A fonte das versões até a 0.11, para quem prefere manter. |
| Sistema | Segoe UI Variable | A do Windows, com a renderização nativa. |

Títulos em japonês, coreano ou chinês caem, em qualquer opção, nas fontes de interface do Windows (`--p-font-cjk`). Códigos e números técnicos usam IBM Plex Mono. As páginas das obras são imagens: nenhuma fonte é aplicada a elas.

### Sons

`packages/shared/src/services/sound.ts` é o único lugar que toca som. Os seis sons (confirmar, adicionar, remover, concluir, notificação, trocar de capítulo) são sintetizados na hora pelo Web Audio: notas curtas em ré maior pentatônica com timbre de marimba e uma folha de papel para a troca de capítulo, sem arquivos nem rede. Regras: começam desligados para quem atualiza (a configuração inicial propõe ligar, com o controle à vista); repetições da mesma ação em poucos milissegundos viram um som; dois sons diferentes quase juntos tocam só o primeiro; no máximo três ao mesmo tempo; nada toca com a janela escondida; durante a leitura só tocam os sons do leitor; o contexto de áudio é criado no primeiro som e dorme depois de 4 s de silêncio. Os pontos que tocam: importação concluída, remoção e favorito na biblioteca, notificação nova, extensão e repositório adicionados ou removidos, obra acompanhada, capítulo ou HQ concluídos, troca de capítulo e o fim da configuração inicial.

### Configuração inicial

`features/onboarding/OnboardingWizard.tsx` ocupa a janela na primeira abertura: boas-vindas, aparência, fonte, sons, leitura e primeiros passos (adicionar HQs e ligar as Fontes de leitura). Cada escolha é salva e aplicada na hora; a etapa atual fica em `onboarding.step`, então fechar o app no meio retoma de onde parou. O estado tem versão (`flow: 2`): quem concluiu ou pulou o tutorial antigo não vê a configuração de novo, e quem estava no meio dele recomeça do início. "Pular configuração" fica sempre visível, e Configurações › Geral › Configuração inicial abre o fluxo de novo sem desfazer nada. Ao concluir, a primeira leitura mostra uma vez a dica dos controles do leitor (`ReaderTip`).
A revisão de UX seguiu as diretrizes de design da Apple: revelação progressiva (filtros um nível abaixo), sem texto redundante, feedback só quando a mudança não é visível por si, controles do leitor que nunca cobrem a página.
