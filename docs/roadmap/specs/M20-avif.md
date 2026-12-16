# M20. Páginas AVIF na leitura online e nos downloads

| | |
|---|---|
| Identificador | M20 |
| Status | `TESTING` |
| Prioridade | P1 (sobe dentro da etapa 1: hoje a leitura online dessas fontes também falha) |
| Complexidade | P |
| Depende de | nada (combina com M03 se os dois mexerem em `downloads.rs` ao mesmo tempo: fazer em PRs separados, na ordem do roadmap) |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M20](../../audits/MIHON_COMPARISON.md), corrigido na revalidação |

## 1. Problema

Fontes que entregam páginas em AVIF não funcionam:

- Leitura online: `sources::chapter_page` chama `downloads::fetch_page`, que recusa o que `image_extension` não reconhece ("o arquivo recebido não é uma imagem").
- Download: mesmo caminho, e depois `covers::decode_limited` e `validate_cbz` decodificam cada página com o crate `image`, que não tem decodificador AVIF ligado.
- `existing_pages` também ignora arquivos `.avif` no temporário.

HQs locais com AVIF já funcionam: `formats/mod.rs` aceita `avif` em `IMAGE_EXTENSIONS` e `pages.rs` serve `image/avif`.

## 2. Fatos técnicos

- `image` 0.25.10: `guess_format` reconhece AVIF pela assinatura `ftypavif` sem nenhum recurso ligado. O recurso `avif` é só o codificador (ravif); decodificar pede `avif-native`, que traz `dav1d` em C.
- O WebView2 exibe AVIF.

## 3. Desenho

1. `image_extension`: `ImageFormat::Avif => Some("avif")`.
2. Validação sem decodificar: função `avif_dimensions(bytes) -> Option<(u32, u32)>` que percorre as caixas ISO-BMFF (`ftyp`, `meta` → `iprp` → `ipco` → `ispe`) e devolve largura e altura. Cerca de 60 linhas, sem dependência. Recusar se não achar `ispe`, se largura ou altura forem 0 ou passarem dos limites que `decode_limited` já usa para as outras imagens.
3. `fetch_page` e `validate_cbz`: para AVIF, usar `avif_dimensions` no lugar de `decode_limited`.
4. `existing_pages`: aceitar `avif`.
5. Mime em `chapter_page`: `"avif" => "image/avif"`.
6. Capas: se a capa de uma obra online vier em AVIF e o caminho de capas decodificar para gerar miniatura, manter a capa original sem miniatura ou mostrar o ícone padrão (conferir `covers.rs` no PR).
7. CBZ: o nome da página fica `0001.avif`. Nota na documentação: leitores externos antigos podem não abrir CBZ com AVIF.

Alternativa descartada por agora: ligar `avif-native`. Traz `dav1d` em C para o build do Windows e aumenta o binário; só vale se um dia for preciso gerar miniaturas de AVIF.

## 4. Arquivos

`src-tauri/src/extensions/downloads.rs` (`image_extension`, `fetch_page`, `validate_cbz`, `existing_pages`), `src-tauri/src/extensions/sources.rs` (mime em `chapter_page`), possivelmente `src-tauri/src/covers.rs`, testes com uma amostra AVIF pequena em `src-tauri/tests/` ou gerada no teste, `docs/extensions/COMPATIBILITY.md`.

## 5. Critérios de aceitação

1. Capítulo online com páginas AVIF abre e lê no leitor.
2. O mesmo capítulo baixa, vira CBZ válido e abre pela biblioteca.
3. Arquivo com assinatura AVIF truncado ou sem `ispe` é recusado com a mensagem de imagem inválida.
4. As outras imagens continuam validadas exatamente como antes (testes existentes passam).

## 6. Testes

- Rust: `image_extension` com cabeçalho AVIF; `avif_dimensions` com amostra válida, truncada, sem `ispe`, com dimensões zero e enormes; `validate_cbz` com páginas AVIF; `existing_pages` com `.avif`.
- E2E: fonte de teste local servindo uma página AVIF, leitura e download.
- Validação visual no Windows: página AVIF no leitor (WebView2).
