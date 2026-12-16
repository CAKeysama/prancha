# M01. Backup e restauração

| | |
|---|---|
| Identificador | M01 (inclui A7) |
| Status | `TESTING` (decisões da seção 9 confirmadas em 2026-12-15) |
| Prioridade | P0 |
| Complexidade | M |
| Depende de | M02 (falhas de backup vão para o log) |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M01](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Não existe backup, exportação nem restauração. Perder ou corromper a pasta de dados leva biblioteca, progresso, coleções, correções da Leitura Guiada, vínculos com o MyAnimeList, repositórios aprovados e extensões. As migrações são irreversíveis (a 0010 apagou dados de classificação). A sincronização do PR #53 cobre só leitura online e não substitui um backup.

## 2. O que já existe e deve ser preservado

- Migrações em `src-tauri/src/db.rs`: lista `MIGRATIONS` com `include_str!`, `PRAGMA user_version`, aplicação em transação, recusa de banco mais novo (`schema_newer`). O backup se apoia nelas: um backup antigo restaurado sobe de versão pelas mesmas migrações.
- Identificação de HQs locais por BLAKE3 (`comics.fingerprint`) e religação de arquivos movidos (`relocate_comic`, `core.verify_files`). A restauração em outro computador usa isso para reencontrar arquivos.
- Tokens do MyAnimeList selados com DPAPI em `mal_account`: só servem nesta conta do Windows.
- Telemetria: identificador e consentimento nas chaves `telemetry.*` da tabela `settings`.

## 3. Como o Mihon resolve (referência)

Arquivo protobuf com gzip e campos numerados que nunca se reaproveitam; a pessoa escolhe o que entra (`BackupOptions`, configurações privadas desligadas por padrão); cópias automáticas com as 4 mais novas (`BackupCreator`, `MAX_AUTO_BACKUPS = 4`); validador que lista fontes e rastreadores ausentes antes de restaurar (`BackupFileValidator`); restauração que mescla sem perder leitura (`RestoreRepositoryImpl`).

## 4. Desenho proposto

A auditoria sugeria um ZIP com JSON por entidade. A revisão desta especificação recomenda outro formato, mais simples e mais seguro para o Prancha: **o próprio banco SQLite dentro do arquivo de backup**. Motivos: o formato já é versionado por `user_version`; as migrações transacionais que existem levam qualquer backup antigo à versão atual sem código novo; não há um segundo esquema (JSON) para manter em sincronia com o banco a cada migração; e `VACUUM INTO` gera uma cópia consistente sem parar o app.

### 4.1 Cópias automáticas (nível 1)

- Pasta `<dados>/backups/auto/`.
- **Antes de cada migração:** em `db::open(path)`, se `user_version` atual é maior que 0 e menor que `schema_version()`, executar `VACUUM INTO '<dados>/backups/auto/antes-da-v<atual>-para-v<nova>-<AAAAMMDD-HHMM>.db'` antes de `migrate`. Guardar as 2 mais novas desse tipo.
- **Diária:** na thread de início em `lib.rs`, depois da abertura da janela e com prioridade baixa, se a última cópia diária tem mais de 24 h. Guardar as 4 mais novas.
- Espaço: antes de copiar, conferir espaço livre maior que 2 vezes o tamanho do banco. Sem espaço na cópia diária: registrar no log e seguir. Sem espaço antes de migração: não migrar e mostrar o diálogo de erro de abertura que já existe, com a explicação (decisão aberta, seção 9).

### 4.2 Backup portátil (nível 2)

Arquivo `.prancha-backup` = ZIP (crate `zip`, já dependência) com:

| Entrada | Conteúdo |
|---|---|
| `manifest.json` | `format: 1`, versão do app, `schema` (user_version), data, contagens (HQs, obras online, coleções, extensões), lista de extensões (id, versão, repositório) e de repositórios (endereço, chave pública aceita) |
| `prancha.db` | Cópia por `VACUUM INTO`, depois limpa (abaixo) |

Limpeza aplicada na cópia, nunca no banco em uso:

- `DELETE FROM mal_account` (tokens só valem neste Windows; a pessoa reconecta).
- `DELETE FROM settings WHERE key LIKE 'telemetry.%' OR key LIKE 'diagnostics.%'` (identificador novo e novo pedido de consentimento no outro computador).
- `DELETE FROM extension_storage` (pode guardar cookies ou chaves das fontes). Decisão aberta, seção 9.
- `DELETE FROM import_jobs` e `import_job_items` (histórico sem valor fora daqui).
- Capas em cache e páginas em cache não entram; são regeneradas.
- Arquivos de HQ e capítulos baixados não entram (tamanho). O manifesto diz isso e a tela também.

`manifest.format` só ganha campos opcionais (princípio A7). Um leitor de formato 1 ignora campos que não conhece.

### 4.3 Restauração

1. A pessoa escolhe um `.prancha-backup` ou uma cópia automática.
2. Validação sem tocar no banco em uso: abrir o ZIP, ler o manifesto, recusar `format` desconhecido ou `schema` maior que o do app ("Este backup é de uma versão mais nova do Prancha"), abrir a cópia do banco só leitura e rodar `PRAGMA integrity_check`.
3. Prévia: data, versão, contagens, extensões e repositórios que não estão instalados aqui.
4. Confirmação explícita ("Substituir os dados atuais por este backup? Uma cópia dos dados atuais fica em Cópias automáticas.").
5. Preparação: grava a cópia validada em `<dados>/restore/pendente.db` e reinicia o app (`app.restart()`).
6. No início, antes de `db::open`: se `restore/pendente.db` existe, fazer cópia `antes-da-restauracao-<data>.db` do banco atual em `backups/auto/`, apagar `prancha.db-wal` e `prancha.db-shm`, trocar os arquivos com `rename`, abrir normalmente (as migrações levam à versão atual).
7. Depois de abrir: `verify_files` marca HQs cujos arquivos não estão no caminho salvo; a tela de biblioteca já mostra ausentes e permite religar. Capas são regeneradas pelo caminho que já existe. Extensões ausentes aparecem com "Instalar de novo" na prévia e na tela de Extensões.

Por que reiniciar: o banco tem uma conexão principal (`Mutex<Connection>` em `core.rs`), a do importador e a do armazenamento das extensões. Trocar o arquivo com o app de pé exigiria fechar todas com segurança; reiniciar é mais simples e testável.

**Mesclar em vez de substituir** (como o Mihon) fica para uma segunda fase: exige regras por tabela e o modelo de quatro estados de leitura (ADR 0003) precisa de cuidado. Decisão aberta, seção 9.

### 4.4 Interface

Em Configurações › Armazenamento, grupo "Cópias de segurança":

- "Exportar backup…" (diálogo de salvar nativo, nome sugerido `Prancha-AAAA-MM-DD.prancha-backup`).
- "Restaurar de arquivo…" (diálogo de abrir).
- Lista das cópias automáticas: tipo, data, tamanho, "Restaurar".
- Texto: "Arquivos de HQ e capítulos baixados não entram no backup. Guarde essas pastas à parte."

Arrastar um `.prancha-backup` para a janela abre a mesma prévia (o arrastar e soltar já está ligado em `tauri.conf.json`).

## 5. Arquivos

| Arquivo | Mudança |
|---|---|
| `src-tauri/src/backup.rs` | Novo: cópia automática, exportação, validação, preparação e aplicação da restauração |
| `src-tauri/src/db.rs` | Cópia antes de migração em `open` |
| `src-tauri/src/lib.rs` | Aplicar restauração pendente antes de `Core::open`; cópia diária na thread de início |
| `src-tauri/src/commands.rs` | `backup_list`, `backup_export`, `backup_inspect`, `backup_restore` |
| `src/features/settings/SettingsScreen.tsx`, `src/domain/settings-search.ts` | Grupo "Cópias de segurança" |
| `src/services/api.ts` | Chamadas novas |
| `docs/PRIVACIDADE.md`, `docs/ARCHITECTURE.md` | O que entra e o que não entra no backup |

Sem migração de banco. Sem dependência nova.

## 6. Critérios de aceitação

1. Abrir uma versão com migração nova cria a cópia `antes-da-v…` e guarda só as 2 mais novas.
2. Uma cópia diária por dia, 4 guardadas.
3. Exportar e restaurar numa instalação limpa (outro `PRANCHA_DATA_DIR`) traz HQs, progresso, estados de leitura, coleções, correções da Leitura Guiada, obras online, repositórios e lista de extensões.
4. O arquivo exportado não contém `mal_account`, chaves `telemetry.*` nem `extension_storage`.
5. Backup de versão futura e arquivo corrompido são recusados sem tocar nos dados atuais.
6. Encerrar o processo durante a restauração deixa o app abrindo com os dados antigos ou com os novos, nunca com um banco misto.
7. Restaurar sempre deixa uma cópia dos dados anteriores em Cópias automáticas.

## 7. Testes

- Rust: ida e volta com banco de teste preenchido, comparando cada tabela (exceto as limpas); limpeza das tabelas sensíveis; manifesto com `schema` maior recusado; ZIP truncado recusado; banco com `integrity_check` falho recusado; backup de esquema antigo (gerar com as migrações até a 0009) restaurado e migrado até a atual; rotação de 2 e 4 cópias; troca de arquivos com `-wal` presente.
- Unitários: prévia mostra contagens e extensões ausentes; confirmação obrigatória.
- E2E: exportar, apagar a pasta de dados, restaurar e conferir uma HQ com progresso e uma coleção; restauração pendente aplicada ao reabrir.
- Validação visual no Windows: grupo nas configurações, prévia, diálogos nativos.

## 8. Riscos

- Arquivos de HQ em caminhos diferentes no outro computador: mitigado pela religação por impressão BLAKE3 que já existe.
- Restaurar apaga o que foi lido depois do backup: mitigado pela cópia automática antes da restauração e pela confirmação.

## 9. Decisões do mantenedor

Confirmadas em 2026-12-15: as quatro recomendações abaixo.

1. **Formato:** banco SQLite dentro do ZIP (recomendado, seção 4) ou JSON por entidade como na auditoria.
2. **Substituir ou mesclar** na primeira versão: recomendado substituir, com mesclagem numa fase seguinte.
3. **`extension_storage`:** fora do backup por padrão (recomendado) ou opção "incluir dados das extensões".
4. **Sem espaço antes de migração:** não abrir (recomendado) ou abrir sem cópia.
