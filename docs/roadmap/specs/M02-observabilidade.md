# M02. Observabilidade: registro de erros, tela de falha e relatório de diagnóstico

| | |
|---|---|
| Identificador | M02 (inclui A2) |
| Status | `READY` |
| Prioridade | P0 |
| Complexidade | P |
| Depende de | nada |
| Desbloqueia | M01, M03, M06 (todas registram falhas no log) |
| Tipo de mudança | `feat` (sobe a minor) |
| Origem | [Auditoria, M02](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

- O backend tem 36 chamadas de log (`log::warn!` 32, `log::info!` 3, `log::error!` 1) e a crate `log` está nas dependências, mas nenhum logger é instalado. Tudo o que essas chamadas dizem se perde.
- Um `panic!` em qualquer thread do backend não deixa rastro.
- A interface não tem limite de erro do React. Um erro de renderização em qualquer tela desmonta a árvore inteira e deixa a janela em branco, sem saída a não ser fechar o app.
- Quando a pessoa relata um problema, não há como juntar versão, sistema e o que aconteceu antes.

## 2. O que já existe e deve ser preservado

| Mecanismo | Onde | O que faz | Como M02 convive |
|---|---|---|---|
| Telemetria de erros da interface | `src/services/telemetry.ts` (`installGlobalErrorReporting`, `reportError`) | Com consentimento, conta erros por categoria e código, sem texto | Continua igual. O registro local é um caminho separado; nada do log vai para a telemetria. |
| Saída inesperada | `src-tauri/src/telemetry.rs` (`RUNNING_KEY = "telemetry.running"`, `on_launch`, `on_exit`) | Só com a telemetria ligada, conta `unclean_exit` | Não muda. M02 cria uma marca local própria (`diagnostics.running`) que funciona com a telemetria desligada. |
| Log das atualizações | `src-tauri/src/updates.rs` grava `updates.log` na pasta de dados | Histórico do instalador | Não muda. O relatório de diagnóstico pode incluir as últimas linhas dele. |
| Falha ao abrir os dados | `src-tauri/src/lib.rs`, diálogo "Prancha não pôde iniciar" | Mostra o erro e encerra | Não muda; passa também a registrar no log quando o logger já estiver de pé. |
| Falha de página | `src/features/reader/PageView.tsx` (`onError` → `fetchPageError`) | Mostra a falha no lugar da página | Não muda; passa a registrar o código da falha. |
| Estado de erro | `src/components/Feedback.tsx`, `ErrorState` | Componente visual de erro | Reaproveitado pelas telas de falha. |
| Mutex do banco | `src-tauri/src/core.rs`, `db()` recupera de envenenamento (`into_inner`) | Um pânico com o banco aberto não trava o app | Não muda. |

## 3. Como o Mihon resolve (referência, sem copiar código)

- `GlobalExceptionHandler` captura exceções não tratadas e abre `CrashActivity`, que mostra o erro com dois botões: exportar o registro e reiniciar o app (`app/.../crash/`, `presentation/crash/CrashScreen.kt`).
- `CrashLogUtil.dumpLogs` monta um arquivo com versão do app, sistema, aparelho, WebView, data e hora, lista de extensões com versões e o logcat, e abre o compartilhamento (`app/.../util/CrashLogUtil.kt`, linhas 33–66).
- O nível do registro é `INFO` por padrão e `VERBOSE` quando a pessoa liga "registro detalhado" (`App.kt`, linhas 195–198).
- A atualização da biblioteca grava um arquivo de erros agrupado por motivo e por fonte (`LibraryUpdateWorker.writeErrorFile`).

O que aproveitar: a tela de falha com "copiar relatório" e "recomeçar", o cabeçalho do relatório e a opção de registro detalhado. O que não aproveitar: o Mihon inclui o identificador de instalação no relatório; o Prancha não inclui (ver seção 7).

## 4. Escopo

Dentro:

1. Logger do backend gravando em arquivo com rotação.
2. Registro de pânicos.
3. Limites de erro do React em três níveis (raiz, tela, leitor) com telas recuperáveis.
4. Registro de erros da interface no mesmo arquivo.
5. Relatório de diagnóstico copiável.
6. Aviso de que a sessão anterior terminou de forma inesperada.
7. Itens em Configurações › Geral.
8. Filtro de dados pessoais em tudo o que vai para o arquivo e para o relatório.
9. Testes e documentação.

Fora (ficam para outros itens):

- Arquivo de erros da verificação da biblioteca por fonte (entra com M04).
- Envio automático de qualquer coisa. Nada sai do computador.
- Mudança na telemetria.

## 5. Desenho técnico

### 5.1 Backend: logger

**Dependência:** `tauri-plugin-log` 2.10.x (plugin oficial do Tauri, MIT OU Apache-2.0, usa `fern` e `time`). Justificativa: rotação por tamanho, formatação, filtro por módulo e fuso local prontos, mantidos pelo time do Tauri, sem pacote npm. Alternativa considerada: um logger próprio de cerca de 150 linhas sobre a crate `log`, sem dependência nova. Fica como plano B se o tamanho do binário ou o tempo de compilação crescerem de forma visível; medir os dois no PR. Rodar `npm run licenses` para atualizar `src/generated/licenses.json`.

**Inicialização:** dentro do `setup` em `src-tauri/src/lib.rs`, logo depois de `resolve_data_dir`, com `app.handle().plugin(...)`. Assim o arquivo vai para a pasta de dados real, inclusive com `PRANCHA_DATA_DIR` (testes E2E e instalação portátil). Se a pasta de dados falhar, o diálogo atual continua sendo o caminho.

**Configuração:**

| Parâmetro | Valor | Motivo |
|---|---|---|
| Destino | `TargetKind::Folder { path: <dados>/logs, file_name: Some("prancha") }` | Junto dos dados, fácil de achar e de apagar |
| Destino extra em desenvolvimento | `Stdout` só com `cfg!(debug_assertions)` | Não poluir o executável de produção |
| Tamanho por arquivo | 2 MB (`max_file_size(2_000_000)`) | 5 arquivos somam cerca de 10 MB |
| Rotação | `RotationStrategy::KeepSome(4)` | Atual + 4 antigos |
| Fuso | `TimezoneStrategy::UseLocal` | O relatório é lido por quem está no Brasil |
| Nível padrão | `Info` | Igual ao Mihon |
| Nível detalhado | `Debug` só para `prancha_lib` quando `diagnostics.verbose = true`; vale a partir da próxima abertura | Evita reconfigurar o logger em tempo de execução |
| Módulos ruidosos | `wasmtime`, `cranelift_codegen`, `reqwest`, `rustls`, `hyper`, `tao`, `wry` em `Warn` | O nível `Info` deles enche o arquivo |
| Formato | `2026-12-14T19:44:05.123-03:00 WARN extensions::downloads: mensagem` | Data com fuso, nível, módulo sem o prefixo `prancha_lib::` |
| Filtro de privacidade | `diagnostics::redact` aplicado à mensagem dentro de `.format(...)` | Tudo o que chega ao arquivo passa pelo filtro |

**Módulo novo `src-tauri/src/diagnostics.rs`:**

- `pub fn plugin(data_dir: &Path, verbose: bool) -> TauriPlugin<Wry>`: monta o plugin acima.
- `pub fn install_panic_hook()`: `std::panic::take_hook` + `set_hook` que registra `log::error!(target: "panic", ...)` com local e mensagem e chama o gancho anterior. Sem backtrace no nível padrão; com `diagnostics.verbose`, `Backtrace::force_capture()` limitado a 8 KB.
- `pub fn redact(text: &str) -> Cow<'_, str>`: ver seção 7.
- `pub fn mark_running(conn)` e `pub fn previous_run_crashed(conn) -> bool`: chave `diagnostics.running` na tabela `settings`, gravada `true` na abertura e apagada em `RunEvent::Exit`. Independente da chave da telemetria.
- `pub fn report(core, app) -> AppResult<String>`: monta o relatório (seção 5.3).
- `pub fn tail(path, max_lines) -> Vec<String>`: lê do fim do arquivo sem carregar o arquivo inteiro.

**Revisão das chamadas existentes:** a de `extensions/sources.rs` (verificação da biblioteca) inclui o título da obra no texto; trocar pelo id da obra. As mensagens de extensão em `extensions/runtime.rs` já passam por `clean_message`, e passam a passar também por `redact`. Nenhuma outra chamada muda de nível ou de texto.

### 5.2 Comandos novos

| Comando | Entrada | Saída | Notas |
|---|---|---|---|
| `diagnostics_log` | `level: "error" \| "warn"`, `scope: string` (lista fechada: `app`, `screen`, `reader`, `window`, `promise`, `page`), `message: string`, `detail?: string` | `()` | Corta `message` em 1 KB e `detail` em 4 KB, aplica `redact`, registra com `target: "interface"`. No máximo 30 registros por minuto; o excedente vira uma linha "N mensagens da interface omitidas". |
| `diagnostics_report` | nada | `String` | Até 64 KB. |
| `diagnostics_open_logs` | nada | `()` | Igual a `open_data_dir`, apontando para `<dados>/logs`. |
| `diagnostics_status` | nada | `{ previousRunCrashed: bool, verbose: bool, logDir: string }` | Lido uma vez na abertura da interface; `previousRunCrashed` volta a `false` depois da primeira leitura. `logDir` já filtrado. |

Registrar os quatro em `generate_handler!` e no wrapper `src/services/api.ts`. As permissões de capacidade do Tauri não mudam (comandos do próprio app).

### 5.3 Relatório de diagnóstico

Texto simples, pronto para colar numa issue:

```
Prancha 0.14.0 (banco 11, Tauri 2.12.4, WebView2 131.0.2903.70)
Windows 11 Pro 24H2 (build 26100), x86_64
Gerado em 2026-12-14 19:44 -03:00
Sessão anterior terminou de forma inesperada: não
Telemetria: desligada · MyAnimeList: conectado · Registro detalhado: desligado

Biblioteca: 1.204 HQs, 87 obras online, 12 coleções
Extensões: br.exemplo.fonte 1.4.2, ... (id e versão, sem repositório)
Downloads: 2 na fila, 1 com falha

Últimas 300 linhas de prancha.log
...
Últimas 20 linhas de updates.log
...
```

- Versão do Windows: leitura de `ProductName`, `DisplayVersion` e `CurrentBuild` em `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` com `windows-sys` (acrescentar a feature `Win32_System_Registry`, sem crate nova). Fora do Windows (testes), `std::env::consts::OS`.
- Versão do WebView2: `tauri::webview_version()`.
- Contagens com `SELECT count(*)`; nada de títulos, caminhos ou nomes de coleção.
- As linhas do log passam por `redact` de novo na leitura (protege arquivos gravados antes de uma correção do filtro).

### 5.4 Interface: limites de erro

**Componente novo `src/components/ErrorBoundary.tsx`** (classe, porque o React só oferece limites de erro em classe):

- Props: `scope: "app" | "screen" | "reader"`, `resetKeys?: unknown[]`, `fallback: (info: { error: Error; reset: () => void }) => ReactNode`.
- `componentDidCatch(error, info)`: chama `reportError(...)` da telemetria com código fixo (`render_app`, `render_screen`, `render_reader`) e `api.diagnosticsLog({ level: "error", scope, message: error.message, detail: info.componentStack })`. Nenhuma das duas chamadas pode lançar.
- Limpa o erro quando qualquer item de `resetKeys` muda.

**Onde entra:**

| Nível | Lugar | Tela de falha | Ações |
|---|---|---|---|
| Raiz | `src/main.tsx`, por fora de `<App />` (portanto por fora de todos os provedores) | HTML mínimo com as classes de tema já carregadas, sem depender de contexto | "Recarregar o Prancha" (`location.reload()`), "Copiar relatório" |
| Tela | `src/app/App.tsx`, em `Shell`, em volta de `<Screen route={route} />`, com `resetKeys={[route]}` | `ErrorState` "Esta tela teve um problema" com o texto do erro filtrado | "Tentar de novo" (`reset`), "Voltar" (`nav.back()`), "Copiar relatório" |
| Leitor | Mesmo lugar, quando `reading` é verdadeiro; a barra lateral não aparece | Tela escura com "Não foi possível continuar a leitura" | "Voltar" (`nav.back()`), "Tentar de novo", "Copiar relatório" |

A barra lateral fica fora do limite de tela, então a navegação continua funcionando quando uma tela falha.

**Progresso no leitor:** `useProgressSaver` já salva ao desmontar. Quando o limite do leitor captura um erro, o React desmonta a árvore do leitor e a limpeza roda. O teste da seção 9 confirma isso; se não confirmar, o limite chama o salvamento antes de mostrar a tela de falha.

**Erros fora da renderização:** `src/services/diagnostics.ts` com `installDiagnostics(target = window)`, chamado uma vez em `main.tsx`, que escuta `error` e `unhandledrejection` e chama `diagnosticsLog` (escopos `window` e `promise`). Independente de `installGlobalErrorReporting`, que continua sendo chamado onde já é.

**Falha de página no leitor:** em `PageView.tsx`, quando `fetchPageError` devolve a falha, registrar com `level: "warn"`, `scope: "page"` e apenas o código do erro (`X-Prancha-Error`), sem endereço. No máximo um registro por código por capítulo.

**Aviso de sessão interrompida:** na abertura, se `diagnostics_status().previousRunCrashed`, um toast único: "O Prancha fechou de forma inesperada da última vez." com a ação "Copiar relatório". Sem modal.

**Copiar:** `navigator.clipboard.writeText(await api.diagnosticsReport())`, com toast "Relatório copiado. Nada foi enviado." Em falha da área de transferência, mostrar o texto num `<textarea>` só de leitura para seleção manual.

### 5.5 Configurações

Em Configurações › Geral, um grupo "Diagnóstico":

- "Copiar relatório de diagnóstico".
- "Abrir pasta de registros".
- "Registro detalhado" (chave `diagnostics.verbose`, padrão desligado), com a nota "Vale a partir da próxima abertura. Grava mais detalhes técnicos, sem dados pessoais."

Acrescentar as três entradas em `src/domain/settings-search.ts` (palavras-chave: log, registro, erro, falha, diagnóstico, relatório, suporte, bug) e o tipo da chave em `src/domain/settings.ts`.

## 6. Arquivos

| Arquivo | Mudança |
|---|---|
| `src-tauri/Cargo.toml` | `tauri-plugin-log = "2.10"`; feature `Win32_System_Registry` em `windows-sys` |
| `src-tauri/src/diagnostics.rs` | Novo (logger, pânico, filtro, relatório, marca de sessão) |
| `src-tauri/src/lib.rs` | Plugin no `setup`, gancho de pânico, marca de sessão na abertura e em `RunEvent::Exit`, comandos no `generate_handler!` |
| `src-tauri/src/commands.rs` | Quatro comandos finos chamando `diagnostics` |
| `src-tauri/src/extensions/sources.rs` | Trocar título por id na mensagem da verificação |
| `src-tauri/capabilities/*.json` | Sem mudança (conferir) |
| `src/components/ErrorBoundary.tsx` | Novo |
| `src/services/diagnostics.ts` | Novo |
| `src/services/api.ts` | Quatro chamadas novas |
| `src/main.tsx` | Limite raiz e `installDiagnostics` |
| `src/app/App.tsx` | Limite de tela e de leitor em `Shell`; toast de sessão interrompida |
| `src/features/reader/PageView.tsx` | Registro de falha de página |
| `src/features/settings/SettingsScreen.tsx`, `src/domain/settings.ts`, `src/domain/settings-search.ts` | Grupo Diagnóstico |
| `tests/unit/setup.ts` | Limpar o estado de `diagnostics.ts` no `afterEach` (regra do cache em memória) |
| `docs/PRIVACIDADE.md` | Seção "Registros no seu computador" |
| `docs/ARCHITECTURE.md` | Parágrafo sobre registro e limites de erro |
| `CHANGELOG.md` e os 5 arquivos de versão | `npm run version:bump` |
| `src/generated/licenses.json` | `npm run licenses` |

## 7. Privacidade

Regra geral: o log e o relatório guardam **o que aconteceu**, não **o que a pessoa lê**. Nada sai do computador sem a pessoa colar o texto em algum lugar.

`redact` faz, nesta ordem:

1. Troca o diretório da pessoa (`%USERPROFILE%`, lido uma vez) por `~` e a pasta de dados por `<dados>`, sem diferenciar maiúsculas, com `\` e `/`.
2. Remove consulta e fragmento de endereços `http(s)://` (`?…` e `#…`), onde costumam ir chaves e códigos.
3. Mascara valores depois de `Bearer `, `Authorization:`, `access_token`, `refresh_token`, `code=`, `code_verifier`, `password`, `senha`, `token` (até o próximo espaço, aspas ou `&`).
4. Mascara endereços de e-mail (`a***@dominio`).
5. Corta linhas acima de 2 KB.

Não entram nunca: tokens do MyAnimeList (selados com DPAPI e nunca registrados hoje), identificador da telemetria, conteúdo das configurações, títulos, nomes de arquivo, nomes de coleção, endereços de repositório. Implementação sem a crate `regex` (varredura simples de texto), para não trazer dependência.

`docs/PRIVACIDADE.md` ganha: onde ficam os registros, o tamanho máximo, o que contêm, que nada é enviado e como apagar (apagar a pasta `logs`).

## 8. Critérios de aceitação

1. Com o app aberto, `<dados>/logs/prancha.log` existe e recebe as mensagens hoje perdidas, com data, fuso, nível e módulo.
2. O arquivo não passa de 2 MB; ao passar, o atual é renomeado e só ficam 5 arquivos.
3. Um `panic!` provocado em teste aparece no log com local e mensagem.
4. Um erro de renderização numa tela mostra a tela de falha; a barra lateral continua funcionando; "Voltar" e "Tentar de novo" funcionam; outra tela abre normalmente.
5. Um erro de renderização no leitor mostra a tela de falha do leitor; o progresso salvo é o da última página vista.
6. Um erro fora de qualquer tela (raiz) mostra a tela mínima com "Recarregar o Prancha".
7. "Copiar relatório" põe na área de transferência um texto com versão, sistema, WebView2, contagens e as últimas linhas do log, sem nenhum caminho com o nome do usuário, título, e-mail ou token.
8. Encerrar o processo à força e abrir de novo mostra o aviso de sessão interrompida uma única vez, com a telemetria ligada ou desligada.
9. A telemetria continua mandando exatamente os mesmos eventos de antes (testes existentes de `telemetry.test.tsx` e `telemetry-api.test.ts` passam sem mudança).
10. "Registro detalhado" ligado e app reaberto: mensagens de nível `debug` do Prancha aparecem; desligado: não aparecem.
11. Nenhum teste existente é removido ou enfraquecido.

## 9. Testes

**Rust (`cargo test`, em `diagnostics.rs`):**

- `redact`: caminho com o diretório da pessoa em `\` e `/` e maiúsculas trocadas; pasta de dados; endereço com `?token=` e `#access_token=`; `Bearer`; e-mail; texto sem nada a filtrar volta igual (e sem alocar, `Cow::Borrowed`).
- `tail`: arquivo com menos linhas que o pedido; com mais; última linha sem quebra; arquivo inexistente.
- Marca de sessão: abrir sem fechar → `previous_run_crashed` verdadeiro; abrir e fechar → falso; telemetria desligada não interfere.
- Relatório: não contém título, caminho de HQ nem identificador da telemetria de um banco de teste preenchido; respeita 64 KB.
- Limite de `diagnostics_log`: 31ª mensagem no mesmo minuto vira linha de omissão.
- Rotação: configurar o plugin com 1 KB num diretório temporário, gravar 10 KB, conferir no máximo 5 arquivos (se o plugin não puder ser exercitado fora do app, cobrir no E2E).

**Unitários (Vitest, `tests/unit/diagnostics.test.tsx`):**

- `ErrorBoundary` com filho que lança: mostra a tela de falha, chama `diagnosticsLog` uma vez com o escopo certo e `reportError` só com a telemetria ligada.
- `resetKeys` mudando limpa o erro.
- Limite de tela: a barra lateral continua renderizada quando a tela falha (renderizar `App` com mocks, como `app.test.tsx`).
- Leitor: progresso é salvo ao falhar (espionar a chamada de salvamento de `useProgressSaver`).
- `installDiagnostics`: `error` e `unhandledrejection` sintéticos chamam `diagnosticsLog`; a função devolvida remove os ouvintes.
- Copiar: sucesso mostra o toast; falha da área de transferência mostra o texto para seleção.

**E2E (Playwright contra o `prancha.exe` real, `tests/e2e/`):**

- Abrir o app com `PRANCHA_DATA_DIR` temporário e conferir que `logs/prancha.log` aparece e tem a linha da verificação da biblioteca.
- Matar o processo e reabrir: aviso de sessão interrompida aparece uma vez.
- Configurações › Geral › "Copiar relatório": ler a área de transferência e conferir cabeçalho e ausência do caminho do usuário.
- Provocar erro de tela e do leitor: seguir o padrão que o projeto já usa para E2E (`PRANCHA_E2E_PICK_FILE` em `commands.rs` e `PRANCHA_E2E_ALLOW_LOOPBACK` em `extensions/net.rs`, ambos só com `#[cfg(debug_assertions)]`; `scripts/build-e2e.mjs` compila com `--debug`). Uma variável `PRANCHA_E2E_FAULT=screen|reader` faz `diagnostics_status` devolver `e2eFault`, e um componente de teste lança na tela indicada. Em build de produção o campo nem existe.

**Verificações de sempre:** `npm run typecheck`, `npm run lint`, `npm test`, `npm run test:rust`, `npm run test:e2e` no Windows, `npm run version:check`.

**Validação visual no Windows com WebView2:** tela de falha de tela, do leitor e da raiz, nos temas claro e escuro; toast de sessão interrompida; grupo Diagnóstico com a pesquisa de configurações.

## 10. Riscos e decisões abertas

- **Tamanho do binário e tempo de compilação** com `tauri-plugin-log`: medir no PR. Se crescer de forma relevante, trocar pelo logger próprio descrito em 5.1.
- **Mensagens de erro de terceiros** (WebView2, extensões) podem trazer dados que o filtro não conhece. Mitigação: o relatório é sempre revisável antes de colar, e o texto do toast diz que nada foi enviado.
- **Decisão para o mantenedor:** manter `Info` como nível padrão (recomendado) ou começar em `Warn` para gravar menos.
