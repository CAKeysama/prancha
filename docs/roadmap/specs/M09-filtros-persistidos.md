# M09. Filtros, ordenação e pesquisa persistidos

| | |
|---|---|
| Identificador | M09 |
| Status | `TESTING` (versão 0.21.0) |
| Prioridade | P1 |
| Complexidade | M |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M09 e E1](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Os filtros da biblioteca só incluem: dá para pedir "só em andamento", mas não "tudo menos os concluídos". A pesquisa procura cada termo em todos os campos de uma vez, sem como dizer "deste autor" ou "sem esta palavra". E tudo o que foi escolhido some ao fechar o app: os filtros ficam só na memória da sessão (`filterMemory` em `LibraryScreen.tsx`).

## 2. O que já existe e deve ser preservado

- `search_text` sem acento e minúscula, com `LIKE` por termo; "acao" encontra "Ação".
- Filtros de estado, favoritos, tipo de arquivo, coleção e "abertos", com as mesmas regras para as obras das fontes (`seriesMatches`).
- A ordenação da biblioteca principal nas configurações (`library.sort`, `library.sortDesc`), que também é a "Ordenação padrão" da tela de configurações.
- A pesquisa e a rolagem lembradas enquanto o app está aberto.

## 3. Como o Mihon resolve (referência)

Filtros de três estados (ignorar, incluir, excluir) guardados nas preferências, e um analisador de pesquisa com campos e negação. O Prancha não copia o código: o analisador daqui é pequeno, escrito do zero, e cobre só os campos que a biblioteca tem.

## 4. Desenho

**Chips de três estados.** No painel Filtrar, estados de leitura e tipos de arquivo viram chips que alternam ignorar → incluir (✓, cor de destaque) → excluir (⊘, vermelho) → ignorar. O nome acessível diz o estado ("PDF, excluído"). O tipo de arquivo deixou de ser uma lista de seleção para permitir vários tipos e exclusão. Favoritos vira um seletor "Todos / Só favoritos / Sem favoritos". Os filtros ativos aparecem abaixo da pesquisa, e os excluídos como "Exceto PDF".

**Pesquisa com campos** (`src/domain/library-search.ts`):

| Escrito | Vira |
|---|---|
| `batman ano` | dois termos, cada um precisa aparecer |
| `"ano um"` | um termo só, com o espaço |
| `-spoiler` | termo que não pode aparecer |
| `autor:kenji`, `serie:`, `editora:`, `tag:` (e `author`, `série`, `tags`, `gênero`…) | pesquisa só naquele campo; com `-` na frente, exclui |
| `estado:lendo`, `estado:"não lido"`, `-estado:concluído` | filtro de estado, somado aos chips |
| `re:zero`, `estado:pausado` | campo ou estado desconhecido: texto livre, como foi digitado |

Excluir um campo deixa passar quem não tem o campo preenchido. Um `-` no meio da palavra (`spider-man`) não exclui nada.

**Banco.** `LibraryQuery` ganhou `words`, `excludedWords`, `fields`, `excludeStatuses`, `excludeFavorites` e `excludeFormats`. A pesquisa por campo compara o campo sem acento com a função SQL `prancha_fold`, registrada em cada conexão (feature `functions` do `rusqlite`, que já era dependência; nenhuma crate nova). Tags usam `EXISTS` em `comic_tags`. Com 20 mil HQs e todos os filtros juntos, a consulta levou 9 ms no build otimizado (meta: 100 ms).

**Obras das fontes.** `seriesMatches` segue as mesmas regras: exclusões de estado e favoritos valem; excluir um tipo de arquivo não esconde a obra (ela não é arquivo); `serie:` compara com o título da obra; autor, editora e tag a obra não tem, então incluir esconde e excluir deixa passar.

**O que fica salvo.** A configuração nova `library.filters` guarda, por lista (`library`, `continue`, `recent`, `favorites`, `collection:<id>`), os chips e, nas listas que não usam a ordenação da biblioteca principal, a ordenação escolhida. Ficam as 50 listas mexidas por último; uma lista sem filtro é esquecida. Abrir uma lista não grava nada. O valor é validado ao ler (estados, tipos e ordenações desconhecidos somem).

**O que não fica salvo.** O texto da pesquisa continua só na sessão: reabrir o app com uma pesquisa antiga escondendo HQs confunde mais do que ajuda. Filtros que a lista não mostra (estado em Continuar lendo, favoritos em Favoritos) não são restaurados.

## 5. Arquivos

`src-tauri/Cargo.toml` (feature `functions`), `src-tauri/src/db.rs` (`prancha_fold`), `src-tauri/src/library.rs` (`LibraryQuery`, `FieldTerm`, `list_comics`); `src/domain/library-search.ts` (novo), `src/domain/library-filters.ts` (novo), `src/domain/library-items.ts`, `src/domain/types.ts`, `src/domain/settings.ts`, `src/features/library/LibraryScreen.tsx`, `src/app/App.tsx`, `src/features/library/CollectionsScreen.tsx`.

Sem migração.

## 6. Critérios de aceitação

1. Excluir funciona em cada filtro (estado, favoritos, tipo de arquivo) e na pesquisa (`-palavra`, `-campo:valor`).
2. A escolha sobrevive a reiniciar o app, por lista.
3. Campo desconhecido vira texto livre.
4. Consulta com 20 mil HQs abaixo de 100 ms.

## 7. Testes

Rust (`tests/backend.rs`): frase, exclusão, campos com e sem acento, exclusão de campo vazio, campo desconhecido, estados, tipos e favoritos excluídos, tudo junto; medição com 20 mil HQs (`#[ignore]`, rodar com `--release`). Vitest: tabela do analisador, montagem da consulta, validação e limite do que fica salvo, `seriesMatches` com exclusões, e na tela os chips de três estados, a gravação e a volta dos filtros ao reabrir sem gravar nada. E2E (`app.spec.ts`): incluir, excluir e limpar estado e tipo, e `-farol` na pesquisa.

## 8. Desvios do backlog

- O backlog citava `status:` como exemplo; vale também `estado:`, com os nomes da interface.
- A sintaxe com comparações (`nao_lidos>0`) e E/OU ficou de fora: a biblioteca não tem contagem de não lidos por HQ, e os termos já se somam.

Faltam: o E2E e a conferência visual no Windows com WebView2.
