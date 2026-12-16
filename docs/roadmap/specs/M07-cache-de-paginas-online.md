# M07. Cache em disco das páginas online

| | |
|---|---|
| Identificador | M07 |
| Status | `TESTING` (versão 0.22.0) |
| Prioridade | P1 |
| Complexidade | M |
| Depende de | nada (o `Cache-Control` do protocolo já existia) |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M07 e E5](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

`chapter_page` buscava cada página na fonte e não gravava nada. O WebView2 guardava as imagens só enquanto o app estava aberto. Reabrir um capítulo no dia seguinte, ou baixar um capítulo que a pessoa acabou de ler, pedia todas as páginas de novo: mais espera, mais dados e mais carga no site.

## 2. O que já existe e deve ser preservado

- `fetch_page` com as mesmas conferências para quem lê e quem baixa (hosts permitidos, tamanho, tipo real da imagem, `validate_page`).
- `page_gate` e o intervalo mínimo de cada fonte (`wait_turn`).
- A lista de páginas em memória (`ChapterPages`), pedida de novo quando uma página falha (endereços que expiram).
- Downloads: novas tentativas só para erros passageiros, páginas salvas que sobrevivem a reiniciar, CBZ validado antes de entrar na biblioteca.
- O bloqueio de obras que sexualizam menores apaga tudo o que a obra deixou.
- Capítulo baixado abre do arquivo, sem passar pela fonte.

## 3. Como o Mihon resolve (referência)

`ChapterCache` guarda a lista de páginas e cada imagem por um dia; o leitor consulta o cache antes da rede, e o `Downloader` copia do cache. Em 2026 o Mihon trocou o limite por tamanho pelo limite de tempo. O Prancha não copia o código: o módulo daqui é escrito do zero.

## 4. Desenho

**Onde.** `cache/online/<obra>/<capítulo>/<índice>.<ext>` (`extensions/page_cache.rs`). `<obra>` e `<capítulo>` são hashes SHA-256 de extensão, fonte e identificadores remotos, não o id do banco (que o SQLite pode reaproveitar). Nada que a fonte manda vira caminho. O número de páginas fica num arquivo `paginas`; endereços e cabeçalhos das páginas, que podem ter tokens, nunca vão para o disco.

**Validade.** Cada arquivo vale 24 h a partir de quando foi gravado. Vencido, não é usado; mas se a fonte falhar, a cópia vencida serve (a página de uma posição não costuma mudar). Se a fonte devolver outro número de páginas, o capítulo foi refeito e as páginas gravadas saem.

**Leitura.** `chapter_page` procura no cache antes de tudo; o que vem da fonte é gravado. `open_chapter` usa o número de páginas gravado, sem pedir a lista, quando ele vale. Uma página que não está no cache pede a lista como antes.

**Download.** Com o capítulo inteiro no cache e valendo, o download não fala com a fonte. Com parte dele, copia o que tem e pede o resto, com as mesmas tentativas e intervalos. O download não grava no cache (o CBZ já guarda as páginas).

**Limite.** 1 GB. Ao passar, saem primeiro os capítulos gravados há mais tempo, até 90% do limite. Na abertura do app, saem os capítulos vencidos. Falhar ao gravar no cache nunca impede a leitura.

**Bloqueio.** `block_series` apaga a pasta da obra no cache.

**Armazenamento.** Configurações › Armazenamento mostra "Páginas lidas online" e tem "Limpar páginas online" (com confirmação), como o cache de páginas de CBR.

## 5. Arquivos

`src-tauri/src/extensions/page_cache.rs` (novo), `extensions/sources.rs` (`chapter_page`, `open_chapter`, `fetch_pages`, `block_series`), `extensions/downloads.rs` (`download`), `core.rs` (`AppPaths::online_cache`, `Core::page_cache`), `commands.rs` (`storage_info.onlineBytes`, `clear_online_cache`), `lib.rs`; `src/features/settings/SettingsScreen.tsx`, `src/domain/settings-search.ts`, `src/domain/types.ts`, `src/services/api.ts`.

Sem migração e sem dependência nova.

## 6. Critérios de aceitação

1. Segunda leitura do mesmo capítulo em 24 h sem pedido à fonte.
2. Baixar um capítulo lido sem pedido à fonte; lido pela metade, só o resto.
3. Depois de 24 h a página é pedida de novo; com a fonte fora, a cópia vencida serve.
4. Passando do limite, saem os capítulos mais antigos.
5. Obra bloqueada apaga o cache dela.

## 7. Testes

Unidade (`page_cache.rs`): validade e cópia vencida, formato trocado, número de páginas novo apaga as antigas, descarte do mais antigo pelo limite, limpeza de vencidos, obra esquecida e limpar tudo. Integração (`tests/extensions.rs`, servidor local que conta pedidos): segunda leitura sem pedido, download depois de ler sem pedido, download de capítulo lido pela metade, página vencida pedida de novo e servida com a fonte fora, obra bloqueada. Vitest: tamanho em Armazenamento e limpar com confirmação.

## 8. Desvios da auditoria

- A auditoria citava generalizar o descarte de `pages.rs`. O cache online ficou num módulo próprio para não mexer no cache de CBR/CB7, que tem outra chave (HQ e impressão digital) e extração em andamento para proteger.
- O limite de 1 GB é fixo nesta versão. Uma opção para mudar fica para quando alguém pedir.

Faltam: o E2E e a conferência visual no Windows com WebView2.
