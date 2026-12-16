# M11. Ajustes de imagem no leitor

| | |
|---|---|
| Identificador | M11 |
| Status | `IN_PROGRESS`: parte 1 em `TESTING` (versão 0.14.0); parte 2 (margens e páginas largas) `NOT_STARTED` |
| Prioridade | P2 |
| Complexidade | M |
| Depende de | M12 |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M11](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

O leitor usa fundo fixo e não deixa escurecer, tirar a cor ou inverter as páginas para ler à noite. Também não corta margens brancas nem divide páginas duplas digitalizadas juntas.

## 2. O que já existe e deve ser preservado

- O arquivo nunca é alterado: os ajustes só mudam a exibição.
- Capas, miniaturas do índice de páginas e a Leitura Guiada mostram a página como ela é.
- Os avisos de página indisponível e o carregamento não recebem filtro (como no Mihon desde 2026: filtros só nas páginas).
- O modo e a direção por HQ (M12) continuam por HQ; os ajustes de imagem são globais, como no Mihon.

## 3. Como o Mihon resolve (referência)

Preferências do leitor com fundo (inclusive automático), cortar bordas, dividir página dupla, brilho próprio, filtro de cor, tons de cinza e cores invertidas, aplicados só às páginas. Nada foi copiado.

## 4. Desenho

O trabalho foi dividido em duas partes, cada uma num PR.

**Parte 1 (este PR).** Uma seção "Imagem" no painel de configurações de leitura, com:

- **Fundo**: Do tema (o de antes), Preto ou Branco (`reader.background`).
- **Escurecer**: de 0 a 80%, de 10 em 10 (`reader.dim`). No desktop, "brilho" serve sobretudo para escurecer à noite.
- **Tons de cinza** e **Inverter cores** (`reader.grayscale`, `reader.invert`).
- **Restaurar**, que aparece quando algo mudou.

O leitor junta os três ajustes num `filter` CSS (`pageFilter` em `src/domain/reader.ts`) e o publica na variável `--page-filter` da raiz do leitor; só as imagens e os canvas das páginas (`.p-page`, em `PageView`) a usam. A Leitura Guiada redefine a variável como `none`. Nada passa pelo backend e nada é reencodado. Valores salvos inválidos voltam ao padrão (`reader.dim` fica entre 0 e 80).

**Parte 2 (próximo PR).** Cortar margens brancas e dividir páginas largas em duas (na ordem da direção), calculados uma vez no backend sobre uma imagem reduzida e aplicados como recorte CSS, e o fundo automático escolhido pelas bordas. A divisão muda a contagem de "telas" sem mudar o número de páginas do progresso; por isso fica separada.

## 5. Arquivos (parte 1)

`src/domain/settings.ts`, `src/domain/reader.ts`, `src/features/reader/ReaderPanels.tsx`, `ReaderScreen.tsx`, `PageView.tsx`, `GuidedReader.tsx`, `src/styles/index.css`.

Sem dependência nova e sem mudança no backend.

## 6. Critérios de aceitação

1. Filtros não afetam capas nem a Leitura Guiada.
2. O arquivo não muda.
3. (Parte 2) detecção de margens conservadora e desligada por padrão; divisão respeita a leitura da direita para a esquerda.

## 7. Testes (parte 1)

Vitest: o filtro composto (escurecer, tons de cinza, inverter, limite de 80%), valores salvos inválidos; na tela, ligar tons de cinza, inverter e fundo preto muda a variável e o fundo do leitor, grava as configurações, as páginas usam `.p-page`, as miniaturas do índice não, e Restaurar volta tudo; a Leitura Guiada com `--page-filter: none`.

Faltam: conferência visual no Windows com WebView2 (o Chromium do Linux não carrega as páginas pelo protocolo do app).

## 8. Desvios

- Sem atalho de teclado para trocar o fundo nesta parte: os atalhos são configuráveis e um atalho novo mexe no mapa salvo de todo mundo. Fica para a parte 2, junto com o fundo automático.
