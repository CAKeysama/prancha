# M18. Aviso de versões novas das extensões

| | |
|---|---|
| Identificador | M18 |
| Status | `TESTING` (versão 0.20.0) |
| Prioridade | P2 |
| Complexidade | P |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M18](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

A versão nova de uma extensão só aparece na aba Instaladas de Extensões ("Atualizar para 1.1.0") e no catálogo. Ninguém fica sabendo sem abrir a tela, e o catálogo só é atualizado quando a pessoa sincroniza os repositórios à mão. Com várias extensões, atualizar é um clique e uma revisão por extensão.

## 2. O que já existe e deve ser preservado

- `install::update` só atualiza a partir do repositório e da chave registrados na instalação, confere tamanho, SHA-256, assinatura Ed25519 e as fontes declaradas, e mantém a versão que funciona se algo falhar.
- A atualização uma a uma passa pela mesma revisão da instalação: versão nova e permissões novas ("pede acesso novo: …") antes de confirmar.
- A central de notificações (deduplicação por chave de evento, agrupamento, preferências por tipo).
- O `notifications.updates` é só do aplicativo; ele não muda.

## 3. Como o Mihon resolve (referência)

Uma tarefa periódica consulta os repositórios, grava quantas extensões têm atualização, mostra o número no item Extensões e uma notificação agrupada, e a tela oferece "Atualizar todas". Não há revisão de permissões, porque no Android elas são do APK.

## 4. Desenho

**Quais contam.** Uma extensão instalada conta quando o próprio repositório (habilitado, com a chave da instalação e sem chave nova à espera de revisão) oferece uma versão maior (SemVer) que este Prancha roda (`incompatibility` vazio, sem login). Versão de outro repositório nunca conta. A regra fica em `extensions/updates.rs` (`pending`).

**Aviso.** Tipo novo `extension_updates`, na categoria Atualizações, com a preferência própria `notifications.extensions` (padrão ligado) e só na central, sem notificação do sistema. Cada versão de cada extensão tem a chave `extension:update:<id>:<versão>`: é anunciada uma vez, mesmo que a pessoa não atualize. As versões que chegam numa mesma semana somam no aviso ainda não lido ("3 extensões com versão nova", com os nomes). A ação abre Extensões.

**Quando verifica.** Depois de cada sincronização de repositório feita na tela e, na abertura do app, com a leitura online ligada e alguma extensão instalada, os repositórios consultados há mais de 24 h são sincronizados de novo (com `ETag`, como na tela), depois da verificação da biblioteca.

**Contador.** O item Extensões da navegação mostra o número, e o nome acessível passa a ser "Extensões, 2 atualizações disponíveis". O backend manda `extensions:updates { count }` depois de sincronizar, instalar, atualizar, remover ou mudar um repositório; a interface pergunta uma vez ao abrir (`extension_updates`).

**Atualizar todas.** Na aba Instaladas, com pelo menos uma versão nova, uma faixa diz quantas e oferece "Atualizar todas" (`extensions_update_all`). Cada uma passa por `install::update`, com todas as conferências; a falha de uma vai para o relatório e não para as outras. Uma versão que pede permissões novas (outro tipo de execução, acesso à internet, host novo, guardar dados) não é instalada: fica à espera da revisão uma a uma, e o aviso diz qual.

## 5. Arquivos

`src-tauri/src/extensions/updates.rs` (novo), `notifications.rs` (tipo, ação e destino), `commands.rs`, `lib.rs`; `src/app/Sidebar.tsx`, `src/features/online/useExtensionUpdates.ts` (novo), `ExtensionsScreen.tsx`, `src/domain/online.ts`, `src/domain/notifications.ts`, `src/domain/settings.ts`, `settings-search.ts`, `SettingsScreen.tsx`, `notifications-context.tsx`, `src/services/api.ts`, `events.ts`.

Sem migração e sem dependência nova.

## 6. Critérios de aceitação

1. Um aviso só para N extensões, e a mesma versão não volta a ser anunciada.
2. Nada para versão incompatível, de outro repositório ou de repositório com chave nova à espera.
3. "Atualizar todas" mantém a verificação de assinatura e isola a falha de uma extensão.
4. Permissões novas nunca são aceitas por "Atualizar todas".
5. Desligar "Versões novas das extensões" em Configurações › Notificações tira o aviso, e o contador continua.

## 7. Testes

Rust (`tests/extensions.rs`): um aviso para duas extensões, anunciado uma vez, com a ação Extensões; versão incompatível fora e preferência desligada sem aviso; "Atualizar todas" com permissão nova à espera de revisão e um pacote com SHA-256 errado que falha sozinho. Unidade em `updates.rs`: o que conta como permissão nova. Vitest: contador e nome acessível da navegação, "Atualizar todas" com o resumo, e o texto do resumo.

Faltam: conferência visual no Windows com WebView2 e um repositório real com versão nova.
