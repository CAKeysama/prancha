# M06. Pastas monitoradas

| | |
|---|---|
| Identificador | M06 |
| Status | `TESTING` (versão 0.24.0) |
| Prioridade | P1 |
| Complexidade | M |
| Depende de | M02 (registro de diagnóstico) |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M06](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Arquivo novo só entra na biblioteca quando a pessoa importa à mão. Quem guarda as HQs numa pasta (do computador, do OneDrive, de um disco externo ou da rede) precisa lembrar de importar cada arquivo baixado, e um arquivo movido ou renomeado só é religado quando a pessoa o importa de novo ou usa "Localizar arquivo…". Era a limitação 2 de `docs/IMPLEMENTATION_PLAN.md`.

## 2. O que já existe e deve ser preservado

- A importação (`import::process_one`): formatos, validação das páginas, impressão digital BLAKE3, duplicatas pelo conteúdo (com a preferência "Arquivos duplicados") e religação do arquivo movido, mantendo progresso, favoritos e coleções.
- A verificação de arquivos ausentes na abertura (`Core::verify_files`) e o aviso "Arquivo não encontrado".
- A importação manual, a fila dela e o painel de importação, que não mudam.
- Nada sai do computador: a observação é local.

## 3. Como o Mihon resolve (referência)

O Mihon lê uma pasta local de mangás (`LocalSource`) e a percorre de novo ao atualizar a biblioteca. Não observa mudanças, não trata arquivo pela metade nem pasta de rede, e a religação é pelo nome da pasta. Nada foi copiado: o desenho abaixo é do Prancha.

## 4. Desenho

**Lista.** Tabela `library_folders` (migração `0013_library_folders`), com o caminho canônico. Uma pasta dentro de outra já monitorada é recusada; uma pasta que contém outras monitoradas as substitui. Pastas dentro da pasta de dados do Prancha (onde ficam os downloads e os caches) são recusadas, e o que estiver nela é ignorado mesmo quando a pasta monitorada a contém (por exemplo, um disco inteiro).

**Serviço.** `folders.rs`, numa thread própria (`prancha-folders`) com conexão própria ao banco. Começa na abertura do app, antes da verificação de arquivos ausentes, e procura em todas as pastas; depois observa com o crate `notify` (ReadDirectoryChangesW no Windows, recursivo). Os eventos são juntados e tratados a cada segundo. Pasta nova, pasta que voltou e "Procurar agora" fazem uma procura completa.

**Arquivo pela metade.** Um candidato (arquivo de HQ ou pasta de imagens) só entra quando tamanho e data de modificação ficam iguais por 3 segundos e, no Windows, quando nenhum outro programa o tem aberto para escrita (abertura com `FILE_SHARE_READ`, que falha com `ERROR_SHARING_VIOLATION` durante uma cópia). Na primeira procura, o que já está pronto entra sem esperar. Um arquivo que ainda assim não abre fica anotado e é lido de novo quando mudar.

**Importação.** Pelo mesmo `import::process_one`, sem criar um trabalho de importação. Um arquivo movido ou renomeado dentro das pastas é religado pela impressão digital, com o progresso mantido. Arquivo repetido ou que não abre fica em `library_folder_skips` com tamanho e data: não é lido de novo enquanto não mudar (abrir o app não refaz o BLAKE3 de cada duplicata).

**Removidos.** Arquivo que some de uma pasta acessível fica ausente, sem aviso (a pessoa acabou de mexer na pasta). Se o arquivo reaparecer, deixa de ficar ausente.

**Pasta indisponível.** Se a pasta inteira não puder ser lida (rede caiu, disco desconectado, pasta renomeada), nada dentro dela é marcado como ausente, nem pela observação nem pela verificação da abertura. O serviço confere a cada 30 segundos e, quando a pasta volta, observa e procura de novo.

**OneDrive.** Arquivo com `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`, `FILE_ATTRIBUTE_RECALL_ON_OPEN` ou `FILE_ATTRIBUTE_OFFLINE` não é aberto (abrir ou ler faria o download) e é contado. Ler os atributos não baixa nada.

**Aviso.** Tipo novo `folder_comics`, na categoria Biblioteca, com a preferência `notifications.library`, só na central. Cada HQ tem a chave `library:folder:<id>`; as que entram em 30 minutos somam no aviso ainda não lido ("3 HQs novas na biblioteca", com os títulos). Uma só abre a HQ; várias abrem a biblioteca. Religação não gera aviso.

**Tela.** Configurações › Biblioteca › Pastas monitoradas: adicionar (seletor de pastas), lista com nome, caminho, HQs, ausentes e última procura, "Procurando arquivos novos…", "Indisponível agora", arquivos só na nuvem, arquivos que não abriram (até 20, com o motivo), "Procurar agora" e "Parar de monitorar" (com confirmação; as HQs continuam). O backend manda `library:folders` quando o estado muda.

## 5. Dependência nova

`notify` 9.0.0 (licença CC0-1.0), sem as funções padrão (`default-features = false` tira o backend de macOS). É a biblioteca de observação de arquivos mais usada em Rust e já encapsula ReadDirectoryChangesW com recursão, buffer e eventos de renomeação; fazer isso à mão com `windows-sys` seria mais código inseguro para manter. No Windows usa o `windows-sys` 0.61 que o Prancha já tem. Entram também `notify-types`, `inotify` (só Linux) e `kqueue` (só BSD/macOS, não compilado no Windows).

## 6. Arquivos

`src-tauri/Cargo.toml`, `src-tauri/migrations/0013_library_folders.sql`, `src-tauri/src/folders.rs` (novo), `db.rs`, `core.rs` (serviço e verificação), `lib.rs`, `commands.rs`, `notifications.rs`; `src/features/settings/WatchedFolders.tsx` (novo), `SettingsScreen.tsx`, `src/domain/types.ts`, `settings-search.ts`, `src/services/api.ts`, `events.ts`; `src/generated/licenses.json`.

## 7. Critérios de aceitação

1. Um arquivo copiado aos poucos só entra completo, e uma vez só.
2. Um arquivo movido ou renomeado dentro da pasta mantém o progresso.
3. Uma pasta de rede desconectada não marca nada como ausente, e volta a ser observada quando reaparece.
4. Um arquivo do OneDrive só na nuvem não é baixado.
5. Arquivo repetido ou quebrado não é relido sem mudar.
6. Parar de monitorar não tira HQs da biblioteca.

## 8. Testes

Rust (`tests/backend.rs`, módulo `pastas`): recusa de pasta da pasta de dados, de arquivo, de pasta inexistente e de pasta dentro de outra, e a de fora substituindo a de dentro; arquivo que já estava entra na primeira procura e uma cópia em três partes só entra completa, com um aviso para as duas; arquivo movido para uma subpasta religado com a página guardada e arquivo apagado ausente; pasta renomeada (desconectada) sem ausentes na verificação e de volta observada; duplicata e arquivo quebrado anotados, não relidos ao procurar de novo, e o consertado entrando. Só no Windows: arquivo com `FILE_ATTRIBUTE_OFFLINE` deixado de lado e contado, e entrando quando o atributo sai. Unidade em `folders.rs`: atributos da nuvem, candidatos e assinatura. Vitest (`watched-folders.test.tsx`): adicionar, cancelar o seletor, erro do backend, pasta indisponível, nuvem, problemas, "Procurar agora", parar de monitorar com confirmação e o resumo; pesquisa das configurações.

Faltam: conferência visual no Windows com WebView2, uma pasta do OneDrive real e uma pasta de rede real (o teste simula a queda renomeando a pasta).
