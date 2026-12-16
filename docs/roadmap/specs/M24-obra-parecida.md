# M24. Aviso de obra parecida

| | |
|---|---|
| Identificador | M24 |
| Status | `TESTING` (versão 0.14.0) |
| Prioridade | P2 |
| Complexidade | P |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M24](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

A mesma obra pode estar em várias fontes. Quem já lê uma obra pelo MangaDex e a encontra de novo em outra fonte (ou já tem os arquivos em CBZ) acaba guardando duas vezes e dividindo o progresso sem perceber. A importação local já trata duplicatas pela impressão BLAKE3, mas as obras online não tinham aviso nenhum.

## 2. O que já existe e deve ser preservado

- Guardar, favoritar, acompanhar, ler e baixar continuam iguais: o aviso não bloqueia nem pergunta nada.
- A importação local e a deduplicação por BLAKE3.
- O vínculo com o MyAnimeList (`mal_links`), só lido aqui.

## 3. Como o Mihon resolve (referência)

Ao adicionar uma obra à biblioteca, procura outra com o mesmo título e mostra um diálogo com as opções de adicionar mesmo assim, abrir a existente ou migrar. Nada foi copiado: o Prancha não usa diálogo (o aviso fica na página da obra e não interrompe), compara também pelo id do MyAnimeList e pelos arquivos locais, e deixa a migração para o M16.

## 4. Desenho

**Comparação.** `extensions/similar.rs` normaliza o título (`title_key`: sem acentos, minúsculas, só letras e números separados por um espaço). Um título que fica vazio depois disso (só pontuação, por exemplo) não casa com nada. Duas obras online são parecidas quando as chaves são iguais ou quando as duas estão vinculadas ao mesmo id do MyAnimeList, mesmo com títulos diferentes.

**O que entra.** Só obras guardadas (`sources::IN_LIBRARY`: favorita, acompanhada, numa coleção ou com leitura), diferentes da aberta, e HQs locais cuja coluna `series` tem a mesma chave, agrupadas por série. No máximo 5 itens.

**Comando.** `series_similar(id)` devolve `{ inLibrary, items }`, com cada item `series` (id, título, fonte, capítulos lidos de quantos, `byMal`) ou `comics` (série, quantidade de arquivos, primeira HQ). Só lê o banco local: nada sai do computador.

**Tela da obra.** Quando há itens, um aviso acima da capa: "Você já tem esta obra na biblioteca" (ou "Esta obra também está na biblioteca de outro jeito", quando a aberta já está guardada), com uma linha por item que abre a outra obra ou a HQ local, e "mesma obra no MyAnimeList" quando o vínculo foi o motivo. O X dispensa o aviso daquela obra até fechar o app. O aviso é consultado de novo quando a biblioteca muda (guardar, favoritar, importar).

## 5. Arquivos

`src-tauri/src/extensions/similar.rs` (novo), `extensions/mod.rs`, `extensions/sources.rs` (`IN_LIBRARY` público), `commands.rs`, `lib.rs`; `src/domain/online.ts` (`SimilarItem`, `SimilarReport`, `similarLabel`), `src/services/api.ts`, `src/features/online/SeriesScreen.tsx`.

Sem dependência nova e sem migração.

## 6. Critérios de aceitação

1. Um título vazio depois de normalizado não casa com tudo.
2. O aviso nunca bloqueia: todas as ações da página continuam disponíveis.
3. Maiúsculas, acentos e pontuação diferentes ainda casam.
4. O mesmo id do MyAnimeList casa com títulos diferentes.

## 7. Testes

Rust: unidade de `title_key` (caixa, acentos, pontuação, só símbolos); em `tests/extensions.rs`, obra guardada em outra fonte com caixa e acentos diferentes, outra com título diferente e o mesmo id do MyAnimeList, HQs locais da mesma série, obra não guardada que não aparece, a própria obra fora da lista, e um título só de símbolos que não casa com nada. Vitest: o aviso com os dois tipos de item, a chamada do comando, as ações que continuam ali, dispensar, e abrir a obra da outra fonte.

Faltam: conferência visual no Windows com WebView2.
