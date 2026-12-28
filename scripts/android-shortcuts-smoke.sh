#!/usr/bin/env bash
# Confere no emulador os atalhos do toque longo no ícone, depois do android-exits-smoke.sh (o app já está instalado e aberto):
# cada ícone traz os próprios atalhos e abre o app, trocar o ícone não derruba o app com um erro, e os atalhos que abrem o
# app aproveitam o que já estava aberto. Na troca, o app aberto pelo ícone que sai encerra (ShortcutActivity.kt).
# Precisa de um emulador que aceite `adb root`, porque a ShortcutActivity não abre para outros apps.
set -euo pipefail
adb root > /dev/null
adb wait-for-device
sleep 2

fail() {
  echo "::error::$1"
  adb shell cmd shortcut get-shortcuts --flags 1 app.prancha || true
  adb shell dumpsys activity activities | grep -E 'Task\{|ActivityRecord\{' | grep prancha || true
  # Por que o Android diz que cada processo do app terminou, e o que o registro conta disso.
  adb shell dumpsys activity exit-info app.prancha | head -n 40 || true
  adb logcat -d | grep -E 'FATAL EXCEPTION|Fatal signal|panicked at|(Killing|Process|died|kill).*app\.prancha|lowmemorykiller' | tail -n 40 || true
  exit 1
}
pid() { adb shell pidof app.prancha | tr -d '\r' || true; }
# O ícone que a tela inicial do celular abre agora.
icon() { adb shell cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER app.prancha | tail -n 1 | tr -d '\r'; }
open_icon() { adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -f 0x10200000 -n "$1" > /dev/null; }
shortcut() { adb shell am start -a "app.prancha.action.$1" -n app.prancha/.ShortcutActivity > /dev/null; }
# Os atalhos que o Android tem do app, em ordem alfabética.
shortcuts() { adb shell cmd shortcut get-shortcuts --flags 1 app.prancha | grep -oE '\bid=[a-z_]+' | sort -u | cut -d= -f2 | paste -sd' '; }
# Quantas vezes o app abriu achando que tinha caído, pelo registro dele.
unclean() { adb shell "find /data/data/app.prancha/ -name 'prancha*.log' -exec cat {} +" | grep -c 'terminou sem fechar o Prancha' || true; }
screens() { adb shell dumpsys activity activities | grep -cE '\* Hist .* app\.prancha/' || true; }

[ "$(icon)" = "app.prancha/.MainActivity" ] || fail "O ícone instalado deveria ser o azul, e é $(icon)."
[ "$(shortcuts)" = "continue icon_dark icon_light search" ] || fail "Atalhos do ícone azul: $(shortcuts)"

adb shell am force-stop app.prancha
open_icon app.prancha/.MainActivity
sleep 10
[ -n "$(pid)" ] || fail "O ícone azul não abriu o app."
# A queda provocada pelo android-exits-smoke.sh, que roda antes, prova que o registro está sendo lido.
unclean_before="$(unclean)"
[ "$unclean_before" -ge 1 ] || fail "O registro do app não mostra a queda do teste anterior."
adb shell input keyevent KEYCODE_HOME
sleep 2
adb logcat -c
for step in "ICON_DARK .IconDark continue icon_blue icon_light search" "ICON_LIGHT .IconLight continue icon_blue icon_dark search" "ICON_BLUE .MainActivity continue icon_dark icon_light search"; do
  read -r action alias expected <<< "$step"
  shortcut "$action"
  sleep 5
  [ "$(icon)" = "app.prancha/$alias" ] || fail "Depois de $action, o ícone é $(icon)."
  [ "$(shortcuts)" = "$expected" ] || fail "Atalhos depois de $action: $(shortcuts)"
  open_icon "app.prancha/$alias"
  sleep 6
  [ -n "$(pid)" ] || fail "O ícone $alias não abriu o app."
  [ "$(screens)" = 1 ] || fail "O ícone $alias deixou $(screens) telas do app abertas."
  adb shell input keyevent KEYCODE_HOME
  sleep 2
done

[ "$(unclean)" = "$unclean_before" ] || fail "O app abriu achando que tinha caído depois da troca do ícone."

before="$(pid)"
for action in SEARCH CONTINUE; do
  shortcut "$action"
  sleep 3
  adb shell dumpsys activity activities | grep -E 'topResumedActivity=.* app\.prancha/' > /dev/null || fail "O atalho $action não abriu o app."
  [ "$(pid)" = "$before" ] || fail "O atalho $action reiniciou o app."
  [ "$(screens)" = 1 ] || fail "O atalho $action deixou $(screens) telas do app abertas."
done
crash="$(adb logcat -d | grep -E 'Fatal signal.*app\.prancha|Process: app\.prancha,|panicked at' || true)"
[ -z "$crash" ] || fail "O app caiu durante as trocas: $crash"
echo "Os atalhos do ícone funcionam: os três ícones trocam e abrem o app, e cada um traz os próprios atalhos."
