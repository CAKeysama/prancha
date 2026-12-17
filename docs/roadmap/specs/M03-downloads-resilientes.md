# M03. Downloads resilientes

| | |
|---|---|
| Identificador | M03 (evolução de E4) |
| Status | `TESTING` |
| Prioridade | P1 |
| Complexidade | P |
| Depende de | M02 (motivo de cada tentativa vai para o log) |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M03](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Em `src-tauri/src/extensions/downloads.rs`, `finish` apaga a pasta temporária quando o download falha (`(Err(error), Intent::Run)`), e `on_startup` apaga temporários de downloads que não estão `queued` nem `paused`. Uma falha de rede na página 90 de 100 joga fora 89 páginas. Não há nova tentativa automática por página e não há conferência de espaço em disco. A documentação admite: "Um download que falha recomeça do zero" (`docs/ARCHITECTURE.md`, `docs/TEST_REPORT.md`).

## 2. O que já existe e deve ser preservado

- Retomada por páginas existentes (`existing_pages`) e gravação atômica por página (`.part` + `rename`).
- `wait_turn` e o intervalo mínimo de cada fonte (`min_interval_ms`), que continuam mandando.
- 3 trabalhadores no total, 1 por fonte (`WORKERS`, `PER_SOURCE`).
- Validação de cada imagem (`covers::decode_limited`), CBZ determinístico, `validate_cbz`, ComicInfo.
- Limites `MAX_PAGE_BYTES` e `MAX_CHAPTER_BYTES`.
- "Tentar de novo" manual (`retry`, comando `download_retry`).
- Notificações agrupadas de conclusão e falha.

## 3. Como o Mihon resolve (referência)

`Downloader.kt`: pasta `<capítulo>_tmp` sobrevive a erros; cada imagem tem 3 tentativas com espera de 2, 4 e 8 s (`retryWhen`); retomada por `Range` com resposta 206; 200 MB livres exigidos antes de começar; capítulo já no destino é dado como concluído.

## 4. Desenho

1. **Manter o temporário na falha.** Em `finish`, o ramo `(Err(_), Intent::Run)` deixa de apagar `temp`. Em `on_startup`, a limpeza preserva também os de status `failed`. O temporário só sai no sucesso, no cancelamento, ao remover o download da lista (`downloads_clear_finished` e remoção individual) ou quando a obra é bloqueada.
2. **Tentativas por página.** Dentro do laço de `download`, envolver `fetch_page` em até 3 tentativas com espera de 2, 4 e 8 s, sempre passando de novo por `wait_turn` e atendendo ao cancelamento durante a espera (reusar `wait_interval`). Repetir só erros transitórios:
   - repetir: `NetError::Timeout`, `NetError::Network`, HTTP 408, 429, 500–599;
   - não repetir: `NetError::Blocked`, `NetError::TooLarge`, `Cancelled`, HTTP 4xx restantes, "não é uma imagem", "imagem inválida", limite do capítulo, obra bloqueada.
   Para isso, `fetch_page` passa a devolver um erro que diga se é transitório (um enum interno ou um campo no `AppError::User` via código `download_network` versus `download_page`). Com resposta 429 e cabeçalho `Retry-After` em segundos, esperar o maior entre ele e a espera da tentativa, limitado a 60 s.
3. **Espaço em disco.** Antes de começar o capítulo e antes de montar o CBZ, conferir espaço livre na unidade de `<dados>/downloads`: mínimo de 200 MB ou 2 vezes os bytes já baixados, o que for maior. Sem espaço, falhar com `download_disk_full` e a mensagem "Espaço em disco insuficiente em <unidade>. Libere espaço e tente de novo." (sem caminho completo). No Windows, `GetDiskFreeSpaceExW` via `windows-sys` (feature `Win32_Storage_FileSystem`); fora dele, os testes injetam o valor.
4. **Paralelismo dentro do capítulo: fora deste item.** A auditoria sugeria 2 a 4 páginas ao mesmo tempo. Fica para depois de medir, porque o intervalo mínimo por fonte já serializa as requisições na maioria das fontes e o ganho pode ser pequeno.
5. **Mensagens.** A falha final diz a página e o motivo, como hoje, e a tela Downloads mostra "N de M páginas já salvas" ao lado de "Tentar de novo".
6. **Log.** Cada nova tentativa registra `warn` com id do download, página e motivo (sem endereço, M02).

## 5. Arquivos

| Arquivo | Mudança |
|---|---|
| `src-tauri/src/extensions/downloads.rs` | `finish`, `on_startup`, laço de `download`, classificação de erro em `fetch_page`/`page_error`, checagem de espaço |
| `src-tauri/Cargo.toml` | Feature `Win32_Storage_FileSystem` em `windows-sys` |
| `src/features/online/DownloadsScreen.tsx` | Páginas salvas na falha |
| `docs/ARCHITECTURE.md`, `docs/TEST_REPORT.md` | Tirar "recomeça do zero" |

Sem migração (`pages_done` já existe). Sem dependência nova.

## 6. Critérios de aceitação

1. Servidor que falha a página 7 duas vezes e depois responde: o capítulo conclui sem intervenção.
2. Servidor que falha sempre na página 7: o download falha com "Página 7" na mensagem, as páginas 1–6 continuam no temporário e "Tentar de novo" baixa só da 7 em diante.
3. Reiniciar o app com um download `failed` não apaga o temporário dele.
4. 404 e "não é uma imagem" falham na primeira vez, sem esperar.
5. O intervalo mínimo da fonte continua respeitado entre todas as requisições, inclusive as repetidas.
6. Cancelar durante uma espera de tentativa cancela em menos de 1 s.
7. Espaço insuficiente simulado: falha com a mensagem de disco, sem CBZ parcial no destino.

## 7. Testes

- Rust, com o servidor local que os testes de downloads já usam (`allow_loopback`): os cenários 1, 2, 3, 4, 6 e 7; 429 com `Retry-After`; intervalo entre requisições medido.
- Unitários: tela Downloads mostra páginas salvas na falha.
- E2E: download contra servidor local que derruba a conexão uma vez.
- Validação visual no Windows: tela Downloads com falha e retomada.

## 8. Riscos

- Esperas somadas deixam um capítulo problemático ocupando o trabalhador da fonte por até 14 s por página. Aceitável com 1 trabalhador por fonte; os outros continuam.
- Temporários de falhas antigas ocupam disco: a tela já permite limpar terminados; garantir que limpar remove o temporário.
