# Roadmap de evolução a partir do Mihon

Plano consolidado depois da [auditoria Mihon → Prancha](../audits/MIHON_COMPARISON.md) e da revalidação de 14/12/2026. As tarefas detalhadas e o status de cada uma estão no [backlog](IMPLEMENTATION_BACKLOG.md); as especificações prontas, em [`specs/`](specs/).

## Objetivo

Trazer para o Prancha o que o Mihon aprendeu em anos de uso, principalmente no que roda sozinho (downloads, verificação de capítulos, backup, cache), sem perder o que o Prancha já faz melhor e sem transformar o app numa cópia de um leitor de celular.

## O que não pode se perder

Toda mudança preserva estes pontos. Mexer em algum deles exige justificativa técnica escrita no PR.

| Vantagem | Onde está | Cuidado |
|---|---|---|
| Extensões próprias em WebAssembly isolado (combustível, memória limitada, rede só pelos hosts declarados) | `src-tauri/src/extensions/runtime.rs` | Nenhum item dá a uma extensão acesso que ela não tem hoje |
| Assinaturas Ed25519 no índice e em cada pacote | `src-tauri/src/extensions/signing.rs`, `install.rs` | E8 soma uma checagem para extensões Mihon; não troca a atual |
| Leitura Guiada | `src-tauri/src/guided/`, `src/features/reader/GuidedReader.tsx` | M10 e M11 ficam desligados dentro dela |
| Modelo de quatro estados de leitura e sessões (ADR 0003) | `src-tauri/migrations/0007_reading_state.sql`, `extensions/reading.rs` | M01, M14, M16 e M23 respeitam o modelo; M01 começa substituindo, não mesclando |
| Identificação de arquivos por BLAKE3 e religação de arquivos movidos | `comics.fingerprint`, `import.rs`, `core.verify_files` | M01 e M06 se apoiam nela |
| Notificações com deduplicação, agrupamento e retenção | `src-tauri/src/notifications.rs` | M18 e M21 evoluem a tela existente |
| Testes (Rust, unitários, E2E no app real) | `src-tauri/tests`, `tests/unit`, `tests/e2e` | Nenhum teste é removido ou enfraquecido |
| Persistência no SQLite com migrações transacionais por `user_version` | `src-tauri/src/db.rs` | M01 usa as próprias migrações para restaurar backups antigos |
| Regras do MyAnimeList | `docs/MYANIMELIST.md`, `src-tauri/src/mal/` | Nada novo envia ao MAL fora da conclusão no leitor |
| Privacidade: nada sai do computador sem pedido | `docs/PRIVACIDADE.md` | M02 e M01 atualizam esse documento |

## Regras de desenvolvimento

1. Um item por PR, com título e commits `tipo: descrição` (CONTRIBUTING.md), `npm run version:bump`, CHANGELOG e `npm run version:check`.
2. Antes de começar: status `VALIDATING` no backlog e conferência dos arquivos citados, porque o código pode ter mudado (em especial se o PR #51 entrar e o repositório virar monorepo).
3. Nada de refatoração sem relação com o item.
4. Dependência nova só com justificativa no PR (licença, tamanho, alternativa considerada).
5. Comportamento estável só muda com motivo escrito; as especificações apontam cada mudança dessas como decisão para o mantenedor.
6. Testes novos para todo comportamento novo; os existentes ficam.
7. Rodar `npm run typecheck`, `npm run lint`, `npm test`, `npm run test:rust` e, no Windows, `npm run test:e2e`.
8. Validar visualmente no Windows com WebView2, nos temas claro e escuro.
9. Atualizar CHANGELOG e a documentação afetada.
10. Commit, push e merge só com autorização do mantenedor. Antes do merge, trazer a `main` e conferir de novo a verificação **Versão**.

## Dependências

```mermaid
flowchart LR
  M02[M02 Observabilidade] --> M01[M01 Backup]
  M02 --> M03[M03 Downloads resilientes]
  M02 --> M06[M06 Pastas monitoradas]
  M03 --> A1[A1 Fila de tarefas]
  A1 --> M04[M04 Verificação inteligente]
  M04 --> M19[M19 Downloads automáticos]
  M04 --> M27[M27 Calendário]
  M21[M21 Novidades] --> M27
  M07[M07 Cache em disco] --> M08[M08 Pré-carregamento]
  M24[M24 Aviso de duplicata] --> M16[M16 Migração entre fontes]
  M12[M12 Modo por HQ] --> M11[M11 Ajustes de imagem]
  M12 -.mesmo painel.-> M10[M10 Zonas de clique]
  M01 --> A4[A4 Modelo unificado]
  A4 --> M05[M05 Séries locais]
  A4 --> M14[M14 Histórico]
  PR51[PR #51 Android] --> E8[E8 Impressão digital das extensões]
```

Mudança em relação à auditoria: A6 saiu (o protocolo já manda `Cache-Control`), então M07 não depende de nada.

## Etapas

### Etapa 1. Quick wins

Reduzir risco e resolver falhas que a pessoa já sente. Ordem definida pelo mantenedor:

| Ordem | Item | Prioridade | Complexidade | Especificação | Critério para fechar |
|---|---|---|---|---|---|
| 1 | M02 Observabilidade | P0 | P | [M02](specs/M02-observabilidade.md) | Log com rotação, tela de falha em três níveis, relatório sem dados pessoais |
| 2 | M01 Backup e restauração | P0 | M | [M01](specs/M01-backup.md) | Cópias automáticas, exportar e restaurar numa instalação limpa |
| 3 | M03 Downloads resilientes | P1 | P | [M03](specs/M03-downloads-resilientes.md) | Falha não perde páginas; tentativas só para erros transitórios |
| 4 | M20 AVIF | P1 | P | [M20](specs/M20-avif.md) | Capítulo AVIF lê online e baixa |
| 5 | M12 Modo por HQ local | P1 | P | [M12](specs/M12-leitura-por-hq.md) | Escolha vale só para a HQ; ComicInfo de mangá abre RTL |
| 6 | M10 Zonas de clique | P1 | P | [M10](specs/M10-zonas-de-clique.md) | Zonas opcionais; arrastar com zoom |
| 7 | M18 Aviso de extensões | P2 | P | [M18](specs/M18-aviso-de-extensoes.md) | Um aviso agrupado e contador |

A etapa termina quando os sete itens estiverem `COMPLETED`.

### Etapa 2. Evolução de funcionalidades

M09, M07, M08, M06, M13, M24, M26, M21, E8, depois M11, M15, M17 e M30. Especificações escritas: [M09](specs/M09-filtros-persistidos.md), [M07](specs/M07-cache-de-paginas-online.md), [M08](specs/M08-pre-carregamento.md), [M06](specs/M06-pastas-monitoradas.md), [M13](specs/M13-grupos-e-capitulos-faltando.md), [M24](specs/M24-obra-parecida.md), [M26](specs/M26-selecao-multipla.md), [M21](specs/M21-novidades.md), [M11](specs/M11-ajustes-de-imagem.md), [M15](specs/M15-marcadores.md). E8 está `BLOCKED` até o PR #51. Termina quando M09, M07, M08, M06 e M13 (os P1) estiverem `COMPLETED`; os P2 podem seguir em paralelo com a etapa 3.

### Etapa 3. Evolução arquitetural

A1, depois M04; em seguida M19 e M16. A5 só quando um PR já tocar `commands.rs`; A3 só com medição. Termina com M04 `COMPLETED` e medido.

### Etapa 4. Longo prazo

A4 em passos, depois M05 e M14; M27, M22, M23, M25, M28, M29 e E9 conforme demanda. M05 tem prioridade P1 pelo valor: se A4 parecer grande demais, uma versão reduzida de M05 (agrupar volumes e "próximo volume") pode subir para a etapa 2.

## Processo contínuo

- **A cada item concluído:** atualizar o status no backlog com PR e versão; registrar no item qualquer desvio da especificação.
- **A cada etapa concluída:** rever prioridades das etapas seguintes no backlog, com data.
- **A cada versão nova do Mihon que mude algo relevante** (downloads, atualização da biblioteca, backup): anotar no backlog se muda alguma recomendação. Uma nova auditoria completa só quando o roadmap atual estiver quase concluído.
- **Licenças:** itens que adaptam algoritmo do Mihon (M04, M16 e as regras de mesclagem de uma futura fase de M01) levam o cabeçalho `// Adapted from <url>` e `// Copyright <titulares>, Apache-2.0` no arquivo, entrada em `src/generated/licenses.json` e revisão do mantenedor. Nenhum item copia código do Mihon.
