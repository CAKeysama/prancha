; A interface do instalador e do desinstalador do Windows, com as cores, a fonte e os componentes do Prancha.
; O installer.nsi inclui este arquivo (bundle.windows.nsis.installerHooks no tauri.conf.json).
;
; Nada aqui é imagem pronta: o GDI+ do Windows desenha tudo na hora, pelo plugin System, no tamanho da escala da tela e
; no tema do Windows. Os botões são BUTTON de verdade (foco, teclado, leitor de tela) que mostram um desenho.
; As medidas estão em px de 96 dpi; UiPx converte para a escala da tela. Cores conferidas com src/styles/index.css.

!include nsDialogs.nsh

!define UI_DIR "${__FILEDIR__}"
!define UI_W 340
!define UI_H 340

Var UiDpi
Var UiDark
Var UiToken      ; sessão do GDI+
Var UiFonts      ; coleção com as fontes do instalador
Var UiRegular
Var UiSemiBold
Var UiGfx
Var UiBmp
Var UiA          ; rascunho
Var UiB
Var UiC
Var UiD
Var UiE
Var UiF
Var UiG
Var UiPage       ; janela da página atual
Var UiSubWnd
Var UiTip
Var UiBusy       ; "Instalando", "Atualizando" ou "Desinstalando"
Var UiFailure    ; motivo da falha, vazio se deu certo
Var UiDone       ; está na última página
Var UiRunning
Var UiConfirmed  ; já avisou que o aplicativo está aberto

; Cores do tema (ARGB)
Var UiBg
Var UiSurface
Var UiBorder
Var UiControl
Var UiText
Var UiMuted
Var UiAccent
Var UiAccentHot
Var UiBar
Var UiRing
Var UiSuccess
Var UiAttention
Var UiDanger
Var UiDangerFill
Var UiDangerHot
Var UiHover

; Até três botões por página. Kind: primary, danger, text, icon ou check.
!macro UiSlotVars N
  Var Ui${N}Wnd
  Var Ui${N}Kind
  Var Ui${N}Label
  Var Ui${N}On
  Var Ui${N}W
  Var Ui${N}H
  Var Ui${N}State  ; 0 normal, 1 com o mouse em cima, 2 com o foco do teclado
!macroend
!insertmacro UiSlotVars 1
!insertmacro UiSlotVars 2
!insertmacro UiSlotVars 3
Var UiKind
Var UiLabel
Var UiOn
Var UiW
Var UiH
Var UiState
Var UiHot
Var UiFocus
Var UiKeyboard

; ---------------------------------------------------------------------------
; Desenho
; ---------------------------------------------------------------------------

; px de 96 dpi para px da tela
!macro UiPx out css
  IntOp ${out} ${css} * $UiDpi
  IntOp ${out} ${out} + 48
  IntOp ${out} ${out} / 96
!macroend
!define UiPx "!insertmacro UiPx"

; O plugin System não tem float: o GDI+ recebe os bits dele num inteiro.
; Dividir por 2^shift é só descontar shift do expoente.
!macro UiFloat out value shift
  System::Call 'oleaut32::VarR4FromI4(i ${value}, *i .s)'
  Pop ${out}
  ${If} ${out} <> 0
    IntOp ${out} ${out} - ${shift}
  ${EndIf}
!macroend
!define UiFloat "!insertmacro UiFloat"
!define UI_DIV1 0
!define UI_DIV4 0x01000000
!define UI_DIV2E20 0x0A000000

!macro UiBegin w h
  System::Call 'gdiplus::GdipCreateBitmapFromScan0(i ${w}, i ${h}, i 0, i 0x22009, p 0, *p .s)'
  Pop $UiBmp
  System::Call 'gdiplus::GdipGetImageGraphicsContext(p $UiBmp, *p .s)'
  Pop $UiGfx
  System::Call 'gdiplus::GdipSetSmoothingMode(p $UiGfx, i 4)'
  System::Call 'gdiplus::GdipSetPixelOffsetMode(p $UiGfx, i 4)'
  System::Call 'gdiplus::GdipSetTextRenderingHint(p $UiGfx, i 4)'
  System::Call 'gdiplus::GdipGraphicsClear(p $UiGfx, i $UiBg)'
!macroend

; Termina o desenho e o põe na janela, apagando o anterior. message: 0x172 (STATIC) ou 0xF7 (BUTTON).
!macro UiEnd wnd message
  System::Call 'gdiplus::GdipCreateHBITMAPFromBitmap(p $UiBmp, *p .s, i 0xFF000000)'
  Pop $UiA
  System::Call 'gdiplus::GdipDeleteGraphics(p $UiGfx)'
  System::Call 'gdiplus::GdipDisposeImage(p $UiBmp)'
  SendMessage ${wnd} ${message} 0 $UiA $UiB
  ${If} $UiB <> 0
    System::Call 'gdi32::DeleteObject(p $UiB)'
  ${EndIf}
!macroend

; Passa a desenhar numa grade de `grid` unidades que ocupa `size` px a partir de x, y.
!macro UiGrid x y size grid
  ${UiFloat} $UiA ${x} ${UI_DIV1}
  ${UiFloat} $UiB ${y} ${UI_DIV1}
  System::Call 'gdiplus::GdipTranslateWorldTransform(p $UiGfx, i $UiA, i $UiB, i 0)'
  IntOp $UiA ${size} * ${grid}
  ${UiFloat} $UiA $UiA ${UI_DIV2E20}
  System::Call 'gdiplus::GdipScaleWorldTransform(p $UiGfx, i $UiA, i $UiA, i 0)'
!macroend
!define UI_GRID_LOGO 1170  ; 2^20 / 896
!define UI_GRID_ICON 4369  ; 2^20 / 240: os ícones do Lucide (24 x 24) em décimos

!macro UiGridEnd
  System::Call 'gdiplus::GdipResetWorldTransform(p $UiGfx)'
!macroend

; Retângulo de cantos redondos, preenchido
!macro UiBox x y w h radius color
  System::Call 'gdiplus::GdipCreatePath(i 0, *p .s)'
  Pop $UiA
  IntOp $UiB ${radius} * 2
  IntOp $UiC ${x} + ${w}
  IntOp $UiC $UiC - $UiB
  IntOp $UiD ${y} + ${h}
  IntOp $UiD $UiD - $UiB
  System::Call 'gdiplus::GdipAddPathArcI(p $UiA, i ${x}, i ${y}, i $UiB, i $UiB, i 0x43340000, i 0x42B40000)'
  System::Call 'gdiplus::GdipAddPathArcI(p $UiA, i $UiC, i ${y}, i $UiB, i $UiB, i 0x43870000, i 0x42B40000)'
  System::Call 'gdiplus::GdipAddPathArcI(p $UiA, i $UiC, i $UiD, i $UiB, i $UiB, i 0, i 0x42B40000)'
  System::Call 'gdiplus::GdipAddPathArcI(p $UiA, i ${x}, i $UiD, i $UiB, i $UiB, i 0x42B40000, i 0x42B40000)'
  System::Call 'gdiplus::GdipClosePathFigure(p $UiA)'
  System::Call 'gdiplus::GdipCreateSolidFill(i ${color}, *p .s)'
  Pop $UiB
  System::Call 'gdiplus::GdipFillPath(p $UiGfx, p $UiB, p $UiA)'
  System::Call 'gdiplus::GdipDeleteBrush(p $UiB)'
  System::Call 'gdiplus::GdipDeletePath(p $UiA)'
!macroend

; Borda por dentro: a caixa da cor da borda com a caixa do fundo em cima
!macro UiFramed x y w h radius border fill line
  !insertmacro UiBox ${x} ${y} ${w} ${h} ${radius} ${border}
  IntOp $UiE ${x} + ${line}
  IntOp $UiF ${y} + ${line}
  IntOp $UiG ${line} * 2
  Push $R8
  Push $R9
  IntOp $R8 ${w} - $UiG
  IntOp $R9 ${h} - $UiG
  IntOp $UiG ${radius} - ${line}
  !insertmacro UiBox $UiE $UiF $R8 $R9 $UiG ${fill}
  Pop $R9
  Pop $R8
!macroend

; Caneta de ponta redonda em $UiE, com um traço do Lucide (2 de 24)
!macro UiPen color width
  ${UiFloat} $UiE ${width} ${UI_DIV1}
  System::Call 'gdiplus::GdipCreatePen1(i ${color}, i $UiE, i 0, *p .s)'
  Pop $UiE
  System::Call 'gdiplus::GdipSetPenStartCap(p $UiE, i 2)'
  System::Call 'gdiplus::GdipSetPenEndCap(p $UiE, i 2)'
  System::Call 'gdiplus::GdipSetPenLineJoin(p $UiE, i 2)'
!macroend
!macro UiStroke
  System::Call 'gdiplus::GdipDrawPath(p $UiGfx, p $UiE, p $UiF)'
  System::Call 'gdiplus::GdipDeletePath(p $UiF)'
  System::Call 'gdiplus::GdipDeletePen(p $UiE)'
!macroend
!macro UiNewPath
  System::Call 'gdiplus::GdipCreatePath(i 0, *p .s)'
  Pop $UiF
!macroend
!macro UiLine x1 y1 x2 y2
  System::Call 'gdiplus::GdipAddPathLineI(p $UiF, i ${x1}, i ${y1}, i ${x2}, i ${y2})'
!macroend

; Lucide check
!macro UiCheckMark color
  !insertmacro UiPen ${color} 30
  !insertmacro UiNewPath
  !insertmacro UiLine 200 60 90 170
  !insertmacro UiLine 90 170 40 120
  !insertmacro UiStroke
!macroend

; Lucide circle-check e circle-alert
!macro UiCircle color
  !insertmacro UiPen ${color} 20
  !insertmacro UiNewPath
  System::Call 'gdiplus::GdipAddPathEllipseI(p $UiF, i 20, i 20, i 200, i 200)'
  System::Call 'gdiplus::GdipStartPathFigure(p $UiF)'
!macroend

; Lucide folder
!macro UiFolder color
  !insertmacro UiPen ${color} 20
  !insertmacro UiNewPath
  System::Call 'gdiplus::GdipAddPathArcI(p $UiF, i 180, i 160, i 40, i 40, i 0, i 0x42B40000)'
  System::Call 'gdiplus::GdipAddPathArcI(p $UiF, i 20, i 160, i 40, i 40, i 0x42B40000, i 0x42B40000)'
  System::Call 'gdiplus::GdipAddPathArcI(p $UiF, i 20, i 30, i 40, i 40, i 0x43340000, i 0x42B40000)'
  !insertmacro UiLine 79 30 90 33
  !insertmacro UiLine 90 33 96 39
  !insertmacro UiLine 96 39 104 51
  !insertmacro UiLine 104 51 111 57
  !insertmacro UiLine 111 57 121 60
  System::Call 'gdiplus::GdipAddPathArcI(p $UiF, i 180, i 60, i 40, i 40, i 0x43870000, i 0x42B40000)'
  System::Call 'gdiplus::GdipClosePathFigure(p $UiF)'
  !insertmacro UiStroke
!macroend

; Fonte e alinhamento para UiText: $UiE (fonte) e $UiF (formato). size em px de 96 dpi.
!macro UiFont family size align
  IntOp $UiA ${size} * $UiDpi
  IntOp $UiA $UiA / 24
  ${UiFloat} $UiA $UiA ${UI_DIV4}
  System::Call 'gdiplus::GdipCreateFont(p ${family}, i $UiA, i 0, i 2, *p .s)'
  Pop $UiE
  System::Call 'gdiplus::GdipStringFormatGetGenericTypographic(*p .s)'
  Pop $UiA
  System::Call 'gdiplus::GdipCloneStringFormat(p $UiA, *p .s)'
  Pop $UiF
  System::Call 'gdiplus::GdipSetStringFormatFlags(p $UiF, i 0x1000)'
  System::Call 'gdiplus::GdipSetStringFormatTrimming(p $UiF, i 5)'
  System::Call 'gdiplus::GdipSetStringFormatAlign(p $UiF, i ${align})'
  System::Call 'gdiplus::GdipSetStringFormatLineAlign(p $UiF, i 1)'
!macroend
!macro UiFontEnd
  System::Call 'gdiplus::GdipDeleteFont(p $UiE)'
  System::Call 'gdiplus::GdipDeleteStringFormat(p $UiF)'
!macroend
!macro UiRectF out x y w h
  ${UiFloat} $UiA ${x} ${UI_DIV1}
  ${UiFloat} $UiB ${y} ${UI_DIV1}
  ${UiFloat} $UiC ${w} ${UI_DIV1}
  ${UiFloat} $UiD ${h} ${UI_DIV1}
  System::Call '*(i $UiA, i $UiB, i $UiC, i $UiD) p .s'
  Pop ${out}
!macroend
!macro UiString text x y w h color
  !insertmacro UiRectF $UiG ${x} ${y} ${w} ${h}
  System::Call 'gdiplus::GdipCreateSolidFill(i ${color}, *p .s)'
  Pop $UiB
  System::Call 'gdiplus::GdipDrawString(p $UiGfx, w "${text}", i -1, p $UiE, p $UiG, p $UiF, p $UiB)'
  System::Call 'gdiplus::GdipDeleteBrush(p $UiB)'
  System::Free $UiG
!macroend

; STATIC com um desenho. Serve para qualquer página, inclusive a de progresso, que não é do nsDialogs.
!macro UiStatic out text y h
  ${UiPx} $UiA ${y}
  ${UiPx} $UiB ${UI_W}
  ${UiPx} $UiC ${h}
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "${text}", i 0x5000000E, i 0, i $UiA, i $UiB, i $UiC, p $UiPage, p 0, p 0, p 0) p .s'
  Pop ${out}
!macroend

; SetCtlColors só aceita cores fixas: as mesmas de UiBg.
!macro UiBackground wnd
  ${If} $UiDark = 1
    SetCtlColors ${wnd} "" 0D1117
  ${Else}
    SetCtlColors ${wnd} "" FFFFFF
  ${EndIf}
!macroend

; ---------------------------------------------------------------------------
; Botões
; ---------------------------------------------------------------------------

; O controle é maior do que o que aparece: a região corta a moldura que o Windows desenha em volta do nosso desenho,
; e sobram 4 px em volta do botão para o contorno de foco.
!define UI_RING 4
!define UI_CROP 8

!macro UiButton N kind label x y w h handler
  StrCpy $Ui${N}Kind "${kind}"
  StrCpy $Ui${N}Label "${label}"
  StrCpy $Ui${N}State 0
  ${UiPx} $UiB ${UI_RING}
  ${UiPx} $UiA ${w}
  IntOp $Ui${N}W $UiB * 2
  IntOp $Ui${N}W $Ui${N}W + $UiA
  ${UiPx} $UiA ${h}
  IntOp $Ui${N}H $UiB * 2
  IntOp $Ui${N}H $Ui${N}H + $UiA
  ${UiPx} $UiC ${x}
  IntOp $UiC $UiC - $UiB
  IntOp $UiC $UiC - ${UI_CROP}
  ${UiPx} $UiD ${y}
  IntOp $UiD $UiD - $UiB
  IntOp $UiD $UiD - ${UI_CROP}
  IntOp $UiA $Ui${N}W + ${UI_CROP}
  IntOp $UiB $Ui${N}H + ${UI_CROP}
  IntOp $UiE $UiA + ${UI_CROP}
  IntOp $UiF $UiB + ${UI_CROP}
  nsDialogs::CreateControl BUTTON ${WS_CHILD}|${WS_VISIBLE}|${WS_TABSTOP}|${WS_CLIPSIBLINGS}|0x80 0 $UiC $UiD $UiE $UiF "${label}"
  Pop $Ui${N}Wnd
  System::Call 'gdi32::CreateRectRgn(i ${UI_CROP}, i ${UI_CROP}, i $UiA, i $UiB) p .s'
  Pop $UiA
  System::Call 'user32::SetWindowRgn(p $Ui${N}Wnd, p $UiA, i 0)'
  GetFunctionAddress $UiA ${handler}
  nsDialogs::OnClick $Ui${N}Wnd $UiA
  !insertmacro UiPaint ${N}
!macroend

!macro UiPaint N
  StrCpy $UiKind $Ui${N}Kind
  StrCpy $UiLabel $Ui${N}Label
  StrCpy $UiOn $Ui${N}On
  StrCpy $UiW $Ui${N}W
  StrCpy $UiH $Ui${N}H
  StrCpy $UiState $Ui${N}State
  ; O leitor de tela lê o texto da janela.
  ${If} $UiKind == "check"
    ${If} $UiOn = 1
      SendMessage $Ui${N}Wnd ${WM_SETTEXT} 0 "STR:$UiLabel, marcado"
    ${Else}
      SendMessage $Ui${N}Wnd ${WM_SETTEXT} 0 "STR:$UiLabel, desmarcado"
    ${EndIf}
  ${Else}
    SendMessage $Ui${N}Wnd ${WM_SETTEXT} 0 "STR:$UiLabel"
  ${EndIf}
  !ifdef __UNINSTALL__
    Call un.UiDrawButton
  !else
    Call UiDrawButton
  !endif
  !insertmacro UiEnd $Ui${N}Wnd 0xF7
!macroend

!macro UiTrack N
  ${If} $Ui${N}Wnd <> 0
    StrCpy $UiState 0
    ${If} $UiFocus = $Ui${N}Wnd
      StrCpy $UiState 2
    ${ElseIf} $UiHot = $Ui${N}Wnd
      StrCpy $UiState 1
    ${EndIf}
    ${If} $UiState <> $Ui${N}State
      StrCpy $Ui${N}State $UiState
      !insertmacro UiPaint ${N}
    ${EndIf}
  ${EndIf}
!macroend

; Dica ao passar o mouse, para o botão que é só ícone
!macro UiTooltip wnd text
  System::Call 'user32::CreateWindowExW(i 8, w "tooltips_class32", w "", i 0x80000003, i 0, i 0, i 0, i 0, p $HWNDPARENT, p 0, p 0, p 0) p .s'
  Pop $UiTip
  ${If} $UiDark = 1
    System::Call 'uxtheme::SetWindowTheme(p $UiTip, w "DarkMode_Explorer", p 0)'
  ${EndIf}
  System::Call '*(i 44, i 0x11, p $UiPage, p ${wnd}, i 0, i 0, i 0, i 0, p 0, w "${text}", p 0) p .s'
  Pop $UiA
  SendMessage $UiTip 0x432 0 $UiA
  System::Free $UiA
!macroend

; ---------------------------------------------------------------------------
; Funções, uma cópia para o instalador e outra para o desinstalador
; ---------------------------------------------------------------------------

!macro UiFunctions UN DOT

; Abre o GDI+, lê o tema do Windows e transforma a janela do NSIS na do Prancha.
Function ${UN}UiInit
  InitPluginsDir
  File "/oname=$PLUGINSDIR\regular.ttf" "${UI_DIR}\Regular.ttf"
  File "/oname=$PLUGINSDIR\semibold.ttf" "${UI_DIR}\SemiBold.ttf"
  System::Call '*(i 1, p 0, i 0, i 0) p .s'
  Pop $UiA
  System::Call 'gdiplus::GdiplusStartup(*p .s, p $UiA, p 0)'
  Pop $UiToken
  System::Free $UiA
  System::Call 'gdiplus::GdipNewPrivateFontCollection(*p .s)'
  Pop $UiFonts
  System::Call 'gdiplus::GdipPrivateAddFontFile(p $UiFonts, w "$PLUGINSDIR\regular.ttf")'
  System::Call 'gdiplus::GdipPrivateAddFontFile(p $UiFonts, w "$PLUGINSDIR\semibold.ttf")'
  System::Call 'gdiplus::GdipCreateFontFamilyFromName(w "Prancha Instalador", p $UiFonts, *p .s)'
  Pop $UiRegular
  System::Call 'gdiplus::GdipCreateFontFamilyFromName(w "Prancha Instalador SemiBold", p $UiFonts, *p .s)'
  Pop $UiSemiBold
  ${If} $UiRegular = 0
    System::Call 'gdiplus::GdipCreateFontFamilyFromName(w "Segoe UI", p 0, *p .s)'
    Pop $UiRegular
  ${EndIf}
  ${If} $UiSemiBold = 0
    System::Call 'gdiplus::GdipCreateFontFamilyFromName(w "Segoe UI Semibold", p 0, *p .s)'
    Pop $UiSemiBold
  ${EndIf}

  System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i .s'
  Pop $UiDpi
  ${If} $UiDpi < 96
  ${OrIf} $UiDpi > 960
    StrCpy $UiDpi 96
  ${EndIf}

  ; Sem o valor no registro, o Windows está no tema claro.
  StrCpy $UiDark 0
  ClearErrors
  ReadRegDWORD $UiA HKCU "Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" "AppsUseLightTheme"
  ${IfNot} ${Errors}
  ${AndIf} $UiA = 0
    StrCpy $UiDark 1
  ${EndIf}
  ${If} $UiDark = 1
    StrCpy $UiBg 0xFF0D1117
    StrCpy $UiSurface 0xFF161B22
    StrCpy $UiBorder 0xFF30363D
    StrCpy $UiControl 0xFF6E7681
    StrCpy $UiText 0xFFF0F6FC
    StrCpy $UiMuted 0xFF8B949E
    StrCpy $UiAccent 0xFF1F6FEB
    StrCpy $UiAccentHot 0xFF227AFF
    StrCpy $UiBar 0xFF2F81F7
    StrCpy $UiRing 0xFF2F81F7
    StrCpy $UiSuccess 0xFF3FB950
    StrCpy $UiAttention 0xFFD29922
    StrCpy $UiDanger 0xFFF85149
    StrCpy $UiDangerFill 0xFFDA3633
    StrCpy $UiDangerHot 0xFFF03B38
    StrCpy $UiHover 0xFF21262D
  ${Else}
    StrCpy $UiBg 0xFFFFFFFF
    StrCpy $UiSurface 0xFFF6F8FA
    StrCpy $UiBorder 0xFFD1D9E0
    StrCpy $UiControl 0xFF818B98
    StrCpy $UiText 0xFF1F2328
    StrCpy $UiMuted 0xFF59636E
    StrCpy $UiAccent 0xFF0969DA
    StrCpy $UiAccentHot 0xFF0A74F0
    StrCpy $UiBar 0xFF0969DA
    StrCpy $UiRing 0xFF0969DA
    StrCpy $UiSuccess 0xFF1A7F37
    StrCpy $UiAttention 0xFF9A6700
    StrCpy $UiDanger 0xFFD1242F
    StrCpy $UiDangerFill 0xFFCF222E
    StrCpy $UiDangerHot 0xFFE42533
    StrCpy $UiHover 0xFFEFF2F5
  ${EndIf}

  ; A barra de título fica da cor da janela no Windows 11 e escura ou clara no 10.
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i $UiDark, i 4)'
  Push $UiBg
  Call ${UN}UiColorRef
  Pop $UiA
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i $UiA, i 4)'
  Push $UiMuted
  Call ${UN}UiColorRef
  Pop $UiA
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i $UiA, i 4)'
  !insertmacro UiBackground $HWNDPARENT
  ; Numa segunda tela com outra escala, a janela guarda o tamanho: os desenhos foram feitos para esta.
  System::Call 'user32::SetDialogDpiChangeBehavior(p $HWNDPARENT, i 1, i 1)'

  ; Tira da tela tudo o que o NSIS põe na janela. Os botões dele continuam existindo: Enter é o 1 e Esc é o 2.
  !insertmacro UiGone 1
  !insertmacro UiGone 2
  !insertmacro UiGone 3
  !insertmacro UiGone 1028
  !insertmacro UiGone 1034
  !insertmacro UiGone 1035
  !insertmacro UiGone 1036
  !insertmacro UiGone 1037
  !insertmacro UiGone 1038
  !insertmacro UiGone 1039
  !insertmacro UiGone 1044
  !insertmacro UiGone 1045
  !insertmacro UiGone 1046
  !insertmacro UiGone 1256

  ; O tamanho novo, sem tirar a janela do centro.
  Push $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  System::Call '*(i, i, i, i) p .R0'
  System::Call 'user32::GetClientRect(p $HWNDPARENT, p R0)'
  System::Call '*$R0(i, i, i .R1, i .R2)'
  System::Call 'user32::GetWindowRect(p $HWNDPARENT, p R0)'
  System::Call '*$R0(i .R3, i .R4, i .R5, i .s)'
  Pop $UiD
  System::Free $R0
  ${UiPx} $UiA ${UI_W}
  ${UiPx} $UiB ${UI_H}
  IntOp $UiC $R5 - $R3
  IntOp $UiE $UiD - $R4
  IntOp $R1 $UiC - $R1
  IntOp $R1 $R1 + $UiA   ; largura com a moldura
  IntOp $R2 $UiE - $R2
  IntOp $R2 $R2 + $UiB   ; altura com a barra de título
  IntOp $R3 $R3 + $R5
  IntOp $R3 $R3 - $R1
  IntOp $R3 $R3 / 2
  IntOp $R4 $R4 + $UiD
  IntOp $R4 $R4 - $R2
  IntOp $R4 $R4 / 2
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i R3, i R4, i R1, i R2, i 0x14)'
  GetDlgItem $R0 $HWNDPARENT 1018
  System::Call 'user32::MoveWindow(p R0, i 0, i 0, i $UiA, i $UiB, i 0)'
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; 0xAARRGGBB na pilha vira COLORREF (0x00BBGGRR)
Function ${UN}UiColorRef
  Exch $0
  Push $1
  Push $2
  IntOp $1 $0 & 0xFF
  IntOp $1 $1 << 16
  IntOp $2 $0 & 0xFF00
  IntOp $1 $1 | $2
  IntOp $2 $0 >> 16
  IntOp $2 $2 & 0xFF
  IntOp $0 $1 | $2
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; Fecha o GDI+, que segura os arquivos das fontes.
Function ${DOT}onGUIEnd
  ${If} $UiToken != ""
    System::Call 'gdiplus::GdipDeleteFontFamily(p $UiRegular)'
    System::Call 'gdiplus::GdipDeleteFontFamily(p $UiSemiBold)'
    System::Call 'gdiplus::GdipDeletePrivateFontCollection(*p $UiFonts)'
    System::Call 'gdiplus::GdiplusShutdown(p $UiToken)'
    StrCpy $UiToken ""
  ${EndIf}
FunctionEnd

; A parte que não muda: o ícone e o nome, na página em $UiPage.
Function ${UN}UiHero
  StrCpy $Ui1Wnd 0
  StrCpy $Ui2Wnd 0
  StrCpy $Ui3Wnd 0
  ; O NSIS junta o nome da página ao título.
  SendMessage $HWNDPARENT ${WM_SETTEXT} 0 "STR:${PRODUCTNAME}"
  !insertmacro UiBackground $UiPage
  ; Só os botões desenhados aqui existem para o leitor de tela. O NSIS mostra os dele de novo a cada página.
  !insertmacro UiHide 1
  !insertmacro UiHide 2
  !insertmacro UiHide 3

  Push $R0
  Push $R1
  Push $R2
  !insertmacro UiStatic $R0 "${PRODUCTNAME}" 0 160
  ${UiPx} $UiW ${UI_W}
  ${UiPx} $UiH 160
  !insertmacro UiBegin $UiW $UiH
  ${UiPx} $UiC 128
  ${UiPx} $UiD 22
  ${UiPx} $UiE 84
  !insertmacro UiGrid $UiC $UiD $UiE ${UI_GRID_LOGO}
  ; assets/app-icon.svg, sem a margem de 64
  !insertmacro UiBox 0 0 896 896 200 0xFF1F6FEB
  !insertmacro UiBox 168 160 250 576 36 0xFFFFFFFF
  !insertmacro UiBox 478 160 250 258 36 0xFFFFFFFF
  !insertmacro UiBox 478 478 250 258 36 0xB8FFFFFF
  !insertmacro UiGridEnd
  !insertmacro UiFont $UiSemiBold 26 1
  ${UiPx} $R1 128
  ${UiPx} $R2 32
  !insertmacro UiString "${PRODUCTNAME}" 0 $R1 $UiW $R2 $UiText
  !insertmacro UiFontEnd
  !insertmacro UiEnd $R0 0x172
  Pop $R2
  Pop $R1
  Pop $R0

  StrCpy $UiSubWnd 0
FunctionEnd

; A linha embaixo do nome. Na pilha: o texto e, em cima, o ícone (ok, erro, aviso ou nenhum).
Function ${UN}UiSubtitle
  Exch $R1 ; ícone
  Exch
  Exch $R0 ; texto
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  ; Um STATIC com desenho não aceita texto novo, e é o texto que o leitor de tela lê: cria outro no lugar.
  ${If} $UiSubWnd <> 0
    System::Call 'user32::DestroyWindow(p $UiSubWnd)'
  ${EndIf}
  !insertmacro UiStatic $UiSubWnd "$R0" 162 24
  ${UiPx} $UiW ${UI_W}
  ${UiPx} $UiH 24
  !insertmacro UiBegin $UiW $UiH

  ; A largura do texto, para centralizar o conjunto com o ícone
  !insertmacro UiFont $UiRegular 14 0
  ${UiPx} $R5 14
  IntOp $R4 $UiW - $R5
  IntOp $R4 $R4 - $R5 ; largura que cabe
  ${If} $R1 != ""
    ${UiPx} $UiA 22
    IntOp $R4 $R4 - $UiA
  ${EndIf}
  !insertmacro UiRectF $UiG 0 0 $R4 $UiH
  System::Call '*(i 0, i 0, i 0, i 0) p .R2'
  System::Call 'gdiplus::GdipMeasureString(p $UiGfx, w R0, i -1, p $UiE, p $UiG, p $UiF, p R2, p 0, p 0)'
  System::Call '*$R2(i, i, i .R3, i)'
  System::Free $R2
  System::Free $UiG
  System::Call 'oleaut32::VarI4FromR4(i R3, *i .R3)'
  IntOp $R3 $R3 + 2
  ${If} $R3 > $R4
    StrCpy $R3 $R4
  ${EndIf}

  StrCpy $UiA $R3
  ${If} $R1 != ""
    ${UiPx} $UiB 22
    IntOp $UiA $UiA + $UiB
  ${EndIf}
  IntOp $R5 $UiW - $UiA
  IntOp $R5 $R5 / 2 ; onde o conjunto começa
  StrCpy $R2 $R5
  ${If} $R1 != ""
    ${UiPx} $UiA 22
    IntOp $R2 $R5 + $UiA
  ${EndIf}
  !insertmacro UiString "$R0" $R2 0 $R3 $UiH $UiMuted
  !insertmacro UiFontEnd

  ${If} $R1 != ""
    ${UiPx} $UiC 16
    ${UiPx} $UiD 4
    !insertmacro UiGrid $R5 $UiD $UiC ${UI_GRID_ICON}
    ${If} $R1 == "ok"
      !insertmacro UiCircle $UiSuccess
      !insertmacro UiLine 90 120 110 140
      !insertmacro UiLine 110 140 150 100
    ${Else}
      ${If} $R1 == "erro"
        !insertmacro UiCircle $UiDanger
      ${Else}
        !insertmacro UiCircle $UiAttention
      ${EndIf}
      !insertmacro UiLine 120 80 120 120
      System::Call 'gdiplus::GdipStartPathFigure(p $UiF)'
      !insertmacro UiLine 120 160 121 160
    ${EndIf}
    !insertmacro UiStroke
    !insertmacro UiGridEnd
  ${EndIf}
  !insertmacro UiEnd $UiSubWnd 0x172
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R0
  Pop $R1
FunctionEnd

; Desenha em $UiGfx o botão descrito em $UiKind, $UiLabel, $UiOn, $UiState, $UiW e $UiH.
Function ${UN}UiDrawButton
  Push $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  !insertmacro UiBegin $UiW $UiH
  ${UiPx} $R0 ${UI_RING}
  IntOp $R1 $R0 * 2
  IntOp $R2 $UiH - $R1 ; altura do botão
  IntOp $R1 $UiW - $R1 ; largura do botão
  ${UiPx} $R3 6        ; raio dos cantos

  ${If} $UiState = 2
    ${UiPx} $R4 2
    ${UiPx} $R5 9
    !insertmacro UiFramed 0 0 $UiW $UiH $R5 $UiRing $UiBg $R4
  ${EndIf}

  ${If} $UiKind == "primary"
  ${OrIf} $UiKind == "danger"
    StrCpy $R4 $UiAccent
    ${If} $UiKind == "danger"
      StrCpy $R4 $UiDangerFill
    ${EndIf}
    ${If} $UiState = 1
      StrCpy $R4 $UiAccentHot
      ${If} $UiKind == "danger"
        StrCpy $R4 $UiDangerHot
      ${EndIf}
    ${EndIf}
    !insertmacro UiBox $R0 $R0 $R1 $R2 $R3 $R4
    !insertmacro UiFont $UiSemiBold 15 1
    !insertmacro UiString "$UiLabel" $R0 $R0 $R1 $R2 0xFFFFFFFF
    !insertmacro UiFontEnd
  ${ElseIf} $UiKind == "text"
    StrCpy $R4 $UiMuted
    ${If} $UiState = 1
      !insertmacro UiBox $R0 $R0 $R1 $R2 $R3 $UiHover
      StrCpy $R4 $UiText
    ${EndIf}
    !insertmacro UiFont $UiSemiBold 14 1
    !insertmacro UiString "$UiLabel" $R0 $R0 $R1 $R2 $R4
    !insertmacro UiFontEnd
  ${ElseIf} $UiKind == "icon"
    StrCpy $R4 $UiSurface
    ${If} $UiState = 1
      StrCpy $R4 $UiHover
    ${EndIf}
    ${UiPx} $R5 1
    !insertmacro UiFramed $R0 $R0 $R1 $R2 $R3 $UiBorder $R4 $R5
    ${UiPx} $UiC 16
    IntOp $UiD $UiW - $UiC
    IntOp $UiD $UiD / 2
    StrCpy $R4 $UiMuted
    ${If} $UiState = 1
      StrCpy $R4 $UiText
    ${EndIf}
    !insertmacro UiGrid $UiD $UiD $UiC ${UI_GRID_ICON}
    !insertmacro UiFolder $R4
    !insertmacro UiGridEnd
  ${Else}
    ; Caixa de marcar: 16 px, com o rótulo ao lado
    ${UiPx} $R4 16
    IntOp $R5 $UiH - $R4
    IntOp $R5 $R5 / 2
    ${UiPx} $R3 4
    ${If} $UiOn = 1
      !insertmacro UiBox $R0 $R5 $R4 $R4 $R3 $UiAccent
      ${UiPx} $UiC 12
      ${UiPx} $UiD 2
      IntOp $UiE $R0 + $UiD
      IntOp $UiF $R5 + $UiD
      StrCpy $UiD $UiE
      StrCpy $UiE $UiF
      !insertmacro UiGrid $UiD $UiE $UiC ${UI_GRID_ICON}
      !insertmacro UiCheckMark 0xFFFFFFFF
      !insertmacro UiGridEnd
    ${Else}
      StrCpy $UiC $UiControl
      ${If} $UiState = 1
        StrCpy $UiC $UiMuted
      ${EndIf}
      StrCpy $R1 $UiC
      ${UiPx} $R2 1
      !insertmacro UiFramed $R0 $R5 $R4 $R4 $R3 $R1 $UiBg $R2
    ${EndIf}
    !insertmacro UiFont $UiRegular 13 0
    ${UiPx} $R1 30
    IntOp $R2 $UiW - $R1
    !insertmacro UiString "$UiLabel" $R1 0 $R2 $UiH $UiText
    !insertmacro UiFontEnd
  ${EndIf}
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; Acompanha o mouse e o foco: o NSIS não avisa quando eles mudam.
Function ${UN}UiTick
  Push $R0
  Push $R1
  System::Call '*(i, i) p .s'
  Pop $UiA
  System::Call 'user32::GetCursorPos(p $UiA)'
  System::Call '*$UiA(i .R0, i .R1)'
  System::Free $UiA
  System::Call 'user32::WindowFromPoint(i R0, i R1) p .s'
  Pop $UiHot
  System::Call 'user32::GetFocus() p .s'
  Pop $UiFocus
  ; Como no aplicativo, o contorno só aparece para quem está usando o teclado: começa no Tab e some no clique.
  System::Call 'user32::GetAsyncKeyState(i 9) i .s'
  Pop $UiA
  ${If} $UiA <> 0
    StrCpy $UiKeyboard 1
  ${EndIf}
  System::Call 'user32::GetAsyncKeyState(i 1) i .s'
  Pop $UiA
  ${If} $UiA <> 0
    StrCpy $UiKeyboard 0
  ${EndIf}
  ${If} $UiKeyboard <> 1
    StrCpy $UiFocus 0
  ${EndIf}
  !insertmacro UiTrack 1
  !insertmacro UiTrack 2
  !insertmacro UiTrack 3
  Pop $R1
  Pop $R0
FunctionEnd

; O mesmo que apertar Enter: segue para a próxima página, ou fecha na última.
Function ${UN}UiNext
  Pop $UiA
  System::Call 'user32::PostMessageW(p $HWNDPARENT, i ${WM_COMMAND}, p 1, p 0)'
FunctionEnd

; Na última página o NSIS desliga o X: liga de novo, e fechar vale como terminar (ver UiAbort).
Function ${UN}UiLast
  StrCpy $UiDone 1
  GetDlgItem $UiA $HWNDPARENT 2
  EnableWindow $UiA 1
  System::Call 'user32::GetSystemMenu(p $HWNDPARENT, i 0) p .s'
  Pop $UiA
  System::Call 'user32::EnableMenuItem(p $UiA, i 0xF060, i 0)'
FunctionEnd
Function ${UN}UiAbort
  ${If} $UiDone = 1
    Push 0
    Call ${UN}UiNext
    Abort
  ${EndIf}
FunctionEnd

; Mostra a página montada e espera a pessoa.
Function ${UN}UiShow
  ${NSD_SetFocus} $Ui1Wnd
  GetFunctionAddress $UiA ${UN}UiTick
  nsDialogs::CreateTimer $UiA 40
  nsDialogs::Show
  GetFunctionAddress $UiA ${UN}UiTick
  nsDialogs::KillTimer $UiA
FunctionEnd

; A página do NSIS que roda a instalação: fica só a barra de progresso, com as cores do aplicativo.
Function ${UN}UiProgress
  Push $R0
  Push $R1
  Push $R2
  FindWindow $UiPage "#32770" "" $HWNDPARENT
  ${UiPx} $UiA ${UI_W}
  ${UiPx} $UiB ${UI_H}
  System::Call 'user32::MoveWindow(p $UiPage, i 0, i 0, i $UiA, i $UiB, i 0)'
  GetDlgItem $R0 $UiPage 1006
  ShowWindow $R0 ${SW_HIDE}
  GetDlgItem $R0 $UiPage 1016
  ShowWindow $R0 ${SW_HIDE}
  GetDlgItem $R0 $UiPage 1027
  ShowWindow $R0 ${SW_HIDE}
  Call ${UN}UiHero
  Push $UiBusy
  Push ""
  Call ${UN}UiSubtitle

  GetDlgItem $R0 $UiPage 1004
  System::Call 'uxtheme::SetWindowTheme(p R0, w " ", w " ")'
  System::Call 'user32::GetWindowLongW(p R0, i -20) i .R1'
  IntOp $R1 $R1 & 0xFFFDFCFF ; sem as bordas em relevo
  System::Call 'user32::SetWindowLongW(p R0, i -20, i R1)'
  System::Call 'user32::GetWindowLongW(p R0, i -16) i .R1'
  IntOp $R1 $R1 & 0xFF7FFFFF
  System::Call 'user32::SetWindowLongW(p R0, i -16, i R1)'
  Push $UiBar
  Call ${UN}UiColorRef
  Pop $UiA
  SendMessage $R0 0x409 0 $UiA
  Push $UiBorder
  Call ${UN}UiColorRef
  Pop $UiA
  SendMessage $R0 0x2001 0 $UiA
  ${UiPx} $UiA 28
  ${UiPx} $UiB 232
  ${UiPx} $UiC 284
  ${UiPx} $UiD 4
  System::Call 'user32::SetWindowPos(p R0, p 0, i $UiA, i $UiB, i $UiC, i $UiD, i 0x24)'
  IntOp $R1 $UiC + 1
  IntOp $R2 $UiD + 1
  System::Call 'gdi32::CreateRoundRectRgn(i 0, i 0, i R1, i R2, i $UiD, i $UiD) p .s'
  Pop $UiA
  System::Call 'user32::SetWindowRgn(p R0, p $UiA, i 0)'
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; $UiRunning = 1 se o programa em $INSTDIR está aberto
Function ${UN}UiCheckRunning
  Push $0
  Push $1
  Push $2
  Push $3
  Push $R0
  StrCpy $UiRunning 0
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 != ""
    !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\${MAINBINARYNAME}.exe"
    ${If} $0 = 0
      System::Call 'RSTRTMGR::RmGetList(p R0, *i .r1, *i .r2, p 0, *i .r3) i .r0'
      ${If} $0 = 234 ; ERROR_MORE_DATA: há programas na lista
        StrCpy $UiRunning 1
      ${EndIf}
    ${EndIf}
    !insertmacro RestartManager_EndSession $R0
  ${EndIf}
  Pop $R0
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Fecha o programa. $UiRunning continua 1 se não conseguiu.
Function ${UN}UiCloseApp
  Push $0
  Push $1
  Push $2
  Push $3
  Push $R0
  Call ${UN}UiCheckRunning
  ${If} $UiRunning = 1
    !insertmacro RestartManager_StartSession $R0
    ${If} $R0 != ""
      !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\${MAINBINARYNAME}.exe"
      System::Call 'RSTRTMGR::RmShutdown(p R0, i ${RmForceShutdown}, p 0) i .r0'
      ${If} $0 = 0
        StrCpy $UiRunning 0
      ${EndIf}
      !insertmacro RestartManager_EndSession $R0
    ${EndIf}
  ${EndIf}
  Pop $R0
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

!macroend

!macro UiHide id
  GetDlgItem $UiA $HWNDPARENT ${id}
  ShowWindow $UiA ${SW_HIDE}
!macroend

!macro UiGone id
  GetDlgItem $UiA $HWNDPARENT ${id}
  ${If} $UiA <> 0
    System::Call 'user32::GetWindowLongW(p $UiA, i -16) i .s'
    Pop $UiB
    IntOp $UiB $UiB & 0xFFFEFFFF ; sem WS_TABSTOP
    System::Call 'user32::SetWindowLongW(p $UiA, i -16, i $UiB)'
    System::Call 'user32::SetWindowPos(p $UiA, p 0, i -9000, i -9000, i 0, i 0, i 0x15)'
  ${EndIf}
!macroend

; Numa seção: guarda o motivo e sai dela. A última página mostra o motivo e oferece tentar de novo.
; Sem janela, aborta como qualquer instalador do NSIS, com o código de saída 2.
!macro UiFail message
  StrCpy $UiFailure "${message}"
  ${If} ${Silent}
    System::Call 'kernel32::AttachConsole(i -1) i .s'
    Pop $UiA
    ${If} $UiA <> 0
      System::Call 'kernel32::GetStdHandle(i -11) i .s'
      Pop $UiA
      FileWrite $UiA "$UiFailure$\n"
    ${EndIf}
    Abort "$UiFailure"
  ${EndIf}
  Return
!macroend
