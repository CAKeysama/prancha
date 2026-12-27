#!/usr/bin/env bash
# Confere no emulador os widgets da tela inicial, depois do android-shortcuts-smoke.sh: o Android conhece os onze, e um
# deles vai para a tela inicial como a pessoa faz (segurar o ícone, Widgets, arrastar), é desenhado pelo app e abre o app
# no toque. O desenho de cada tamanho não é conferido aqui. Uso: scripts/android-widgets-smoke.sh <pasta para as imagens>
set -euo pipefail
out="$1"
mkdir -p "$out"

snapshot() { adb shell screencap -p "/sdcard/$1.png" && adb pull "/sdcard/$1.png" "$out/$1.png" > /dev/null || true; }
fail() {
  echo "::error::$1"
  snapshot widget-falha
  echo "widget-falha.png em base64:"
  base64 -w 0 "$out/widget-falha.png" || true
  echo
  grep -oE '(text|content-desc)="[^"]+"[^>]*bounds="[^"]+"' "$out/tela.xml" | sed -E 's/" .*bounds=/" /' || true
  adb logcat -d | grep -E 'Prancha|AppWidget|RemoteViews' | tail -n 60 || true
  exit 1
}
# O centro do primeiro item da tela com este texto ou esta descrição (expressão regular), em "x y".
find_item() {
  for _ in 1 2 3 4 5; do
    adb shell uiautomator dump /sdcard/tela.xml > /dev/null 2>&1 || true
    adb shell cat /sdcard/tela.xml > "$out/tela.xml" 2> /dev/null || true
    local at
    at="$(tr '>' '\n' < "$out/tela.xml" | grep -E "(text|content-desc)=\"($1)\"" | head -n 1 | sed -nE 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/p')"
    if [ -n "$at" ]; then
      awk '{ print int(($1 + $3) / 2), int(($2 + $4) / 2) }' <<< "$at"
      return 0
    fi
    sleep 2
  done
  return 1
}
placed() { adb shell dumpsys appwidget | tr -d '\r' | awk '/^Widgets:/ { on = 1 } /^Hosts:/ { on = 0 } on' | grep -c 'app\.prancha/' || true; }

providers="$(adb shell dumpsys appwidget | tr -d '\r' | awk '/^Providers:/ { on = 1 } /^Widgets:/ { on = 0 } on' | grep -oE 'app\.prancha/[A-Za-z.]*Widget' | sort -u | wc -l)"
[ "$providers" = 11 ] || fail "O Android conhece $providers widgets do Prancha, e são 11."

adb logcat -c
adb shell input keyevent KEYCODE_HOME
sleep 2
# A gaveta de apps abre arrastando para cima.
read -r width height <<< "$(adb shell wm size | tr -d '\r' | sed -nE 's/.*: ([0-9]+)x([0-9]+).*/\1 \2/p' | tail -n 1)"
adb shell input swipe $((width / 2)) $((height * 8 / 10)) $((width / 2)) $((height * 2 / 10)) 300
sleep 2
at="$(find_item 'Prancha')" && read -r x y <<< "$at" || fail "O ícone do Prancha não apareceu na gaveta de apps."
adb shell input swipe "$x" "$y" "$x" "$y" 1500
sleep 2
at="$(find_item 'Widgets')" && read -r x y <<< "$at" || fail "O menu do ícone não mostrou Widgets."
adb shell input tap "$x" "$y"
sleep 3
snapshot widget-lista
at="$(find_item 'Cápsula')" && read -r x y <<< "$at" || fail "A lista de widgets do Prancha não apareceu."
# A imagem do widget fica acima do nome.
adb shell input draganddrop "$x" $((y - height * 15 / 100)) $((width / 2)) $((height / 2)) 2500
for _ in 1 2 3 4 5 6 7 8 9 10; do
  [ "$(placed)" = 0 ] || break
  sleep 1
done
[ "$(placed)" != 0 ] || fail "O widget não foi para a tela inicial."
# Ao soltar, a tela inicial mostra as alças de redimensionar, que escondem o widget do leitor de tela até Voltar.
adb shell input keyevent KEYCODE_BACK
sleep 1
adb shell input keyevent KEYCODE_HOME
sleep 2

at="$(find_item 'Abrir o Prancha|Continuar .*')" && read -r x y <<< "$at" || fail "O app não desenhou o widget."
snapshot widget
echo "widget.png em base64, para conferir sem baixar o artefato:"
base64 -w 0 "$out/widget.png" || true
echo
adb shell find /data/data/app.prancha -name estado.json | grep . > /dev/null || fail "O núcleo não gravou o que os widgets mostram."
adb shell input tap "$x" "$y"
sleep 5
adb shell dumpsys activity activities | grep -E 'topResumedActivity=.* app\.prancha/' > /dev/null || fail "O toque no widget não abriu o app."
# Com o dobro da resolução, o mesmo widget passa do limite de memória que o Android mediu ao ligar: tem que caber mesmo assim.
# Fica por último: ao mudar a resolução, a tela inicial do emulador às vezes troca de grade e volta ao arranjo padrão.
adb shell input keyevent KEYCODE_HOME
sleep 2
density="$(adb shell wm density | tr -d '\r' | grep -oE '[0-9]+' | tail -n 1)"
adb shell wm size $((width * 2))x$((height * 2))
adb shell wm density $((density * 2))
sleep 8
adb shell wm size reset
adb shell wm density reset
sleep 5
crash="$(adb logcat -d | grep -E 'Fatal signal.*app\.prancha|Process: app\.prancha,|panicked at|Prancha *: widget' || true)"
[ -z "$crash" ] || fail "Os widgets deram erro: $crash"
echo "Os widgets funcionam: o Android conhece os onze, e um deles foi para a tela inicial, foi desenhado e abriu o app."
