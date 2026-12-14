# M10. Clique por zonas e arrastar com zoom

| | |
|---|---|
| Identificador | M10 |
| Status | `READY` |
| Prioridade | P1 |
| Complexidade | P |
| Depende de | nada (convém vir depois de M12, que também mexe no painel do leitor) |
| Tipo de mudança | `feat` |
| Origem | [Auditoria, M10](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

No leitor (`src/features/reader/ReaderScreen.tsx`), virar a página com o mouse exige mirar os botões laterais (`SideButton`, linhas 74–90 e 613–614) ou usar o teclado. Com zoom acima do ajuste, mover a página só funciona pela barra de rolagem ou pela roda (`Views.tsx` trata roda e `Ctrl`+roda). Quem lê com uma mão no mouse não tem um gesto simples.

## 2. O que já existe e deve ser preservado

- Atalhos de teclado configuráveis (`src/domain/shortcuts.ts`) e os botões laterais, que continuam.
- Roda: rolar e passar de página na borda (`onWheelEdge`); `Ctrl`+roda faz zoom.
- Ocultar controles automaticamente (`reader.controls = "autohide"`), que reaparecem com o movimento do mouse.
- Leitura Guiada (`GuidedReader.tsx`) e o editor de regiões (`RegionEditor.tsx`): cliques nelas têm outro significado. As zonas ficam desligadas nesses modos.
- Seleção de texto não existe nas páginas (são imagens), então o clique não conflita com seleção.

## 3. Como o Mihon resolve (referência)

`ViewerNavigation` com 5 disposições de zonas (L, Kindle, borda, direita e esquerda, desligado), opção de inverter e uma sobreposição que mostra as zonas na primeira vez (`ReaderPreferences.navigationModePager`, `pagerNavInverted`, `showNavigationOverlayNewUser`).

## 4. Desenho

**Configuração nova** `reader.clickZones`: `"off" | "sides"`, padrão `"off"` para não mudar o comportamento de quem já usa o app. Na primeira abertura do leitor depois da atualização, a dica de leitura (já existe `onboarding.readerTipVisible`) menciona a opção uma vez.

**Zonas (modo paginado, `PagedView`):**

| Zona | Largura | Ação |
|---|---|---|
| Esquerda | 30% | Página anterior em `ltr`, próxima em `rtl` |
| Centro | 40% | Mostrar ou esconder os controles |
| Direita | 30% | Próxima em `ltr`, anterior em `rtl` |

No modo contínuo e webtoon, as zonas laterais rolam uma tela para cima ou para baixo (como PageUp e PageDown), e o centro alterna os controles.

**Clique contra arrastar:** usar eventos de ponteiro (`pointerdown`, `pointermove`, `pointerup`). Se o ponteiro andou mais de 6 px entre descer e subir, foi arrasto: não vira página. Clique do botão do meio e direito são ignorados.

**Arrastar com zoom:** quando a página passa do tamanho da janela (zoom acima do ajuste), arrastar com o botão esquerdo rola o `data-reader-viewport` pelo deslocamento do ponteiro, com `setPointerCapture`. Cursor `grab` e `grabbing`. Vale mesmo com as zonas desligadas, porque não muda nenhum gesto existente.

**Duplo clique:** alterna entre o ajuste atual e 100% centrado no ponto clicado. Só com as zonas ligadas, para não mudar o comportamento padrão.

**Sobreposição de ajuda:** ao ligar a opção, mostrar as três zonas por 2 s, uma vez.

**Acessibilidade:** as zonas são uma camada de ponteiro; os botões laterais, com rótulo e foco, continuam sendo o caminho por teclado e leitor de tela.

## 5. Arquivos

`src/domain/settings.ts` (chave e padrão), `src/domain/settings-search.ts`, `src/features/reader/Views.tsx` (eventos de ponteiro e arrasto), `src/features/reader/ReaderScreen.tsx` (zonas, duplo clique, desligar na Leitura Guiada), `src/features/reader/ReaderPanels.tsx` (opção no painel), `src/features/settings/SettingsScreen.tsx` (Configurações › Leitura).

Só interface. Sem mudança no backend, sem dependência.

## 6. Critérios de aceitação

1. Com a opção desligada (padrão), nada muda para quem já usa o app, exceto poder arrastar a página com zoom.
2. Ligada, clique na lateral vira a página no sentido certo para `ltr` e `rtl`; no centro mostra ou esconde os controles.
3. Arrastar com zoom move a página e não vira a página ao soltar.
4. Na Leitura Guiada e no editor de regiões, as zonas não respondem.
5. Duplo clique alterna entre ajuste e 100% no ponto clicado.

## 7. Testes

Unitários (`reading-ui.test.tsx`): função pura que decide a ação pela posição, direção e modo; limiar de 6 px; zonas desligadas na Leitura Guiada; configuração desligada não intercepta cliques. E2E: abrir uma HQ de teste, clicar na zona direita e conferir a página; arrastar com zoom e conferir a rolagem. Validação visual no Windows com WebView2: cursor, sobreposição de ajuda, temas claro e escuro, mouse e touchpad.
