#!/usr/bin/env bash
# Confere no emulador os atalhos do toque longo no ícone, depois do android-smoke.sh (o app já está instalado e aberto):
# trocar o ícone não pode fechar o app, o ícone novo precisa abrir o mesmo app aberto e cada ícone traz os próprios
# atalhos. Precisa de um emulador que aceite `adb root`, porque a ShortcutActivity não abre para outros apps.
set -euo pipefail
adb root > /dev/null
adb wait-for-device
sleep 2

fail() {
  echo "::error::$1"
  adb shell cmd shortcut get-shortcuts --flags 1 app.prancha || true
  adb shell dumpsys activity activities | grep -E 'Task\{|ActivityRecord\{' | grep prancha || true
  exit 1
}
pid() { adb shell pidof app.prancha | tr -d '\r' || true; }
# O ícone que a tela inicial do celular abre agora.
icon() { adb shell cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER app.prancha | tail -n 1 | tr -d '\r'; }
open_icon() { adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -f 0x10200000 -n "$1" > /dev/null; }
shortcut() { adb shell am start -a "app.prancha.action.$1" -n app.prancha/.ShortcutActivity > /dev/null; }
# Os atalhos que o Android tem do app, em ordem alfabética.
shortcuts() { adb shell cmd shortcut get-shortcuts --flags 1 app.prancha | grep -oE '\bid=[a-z_]+' | sort -u | cut -d= -f2 | paste -sd' '; }
screens() { adb shell dumpsys activity activities | grep -cE '\* Hist .*app\.prancha/\.PranchaActivity' || true; }

[ "$(icon)" = "app.prancha/.MainActivity" ] || fail "O ícone instalado deveria ser o azul, e é $(icon)."
[ "$(shortcuts)" = "continue icon_dark icon_light search" ] || fail "Atalhos do ícone azul: $(shortcuts)"

adb shell am force-stop app.prancha
open_icon app.prancha/.MainActivity
sleep 10
before="$(pid)"
adb shell input keyevent KEYCODE_HOME
sleep 2
for step in "ICON_DARK .IconDark continue icon_blue icon_light search" "ICON_LIGHT .IconLight continue icon_blue icon_dark search" "ICON_BLUE .MainActivity continue icon_dark icon_light search"; do
  read -r action alias expected <<< "$step"
  shortcut "$action"
  sleep 5
  [ "$(icon)" = "app.prancha/$alias" ] || fail "Depois de $action, o ícone é $(icon)."
  [ "$(shortcuts)" = "$expected" ] || fail "Atalhos depois de $action: $(shortcuts)"
  [ "$(pid)" = "$before" ] || fail "$action fechou o app."
  [ "$(screens)" = 1 ] || fail "$action deixou $(screens) telas do app abertas, e não a que estava."
  open_icon "app.prancha/$alias"
  sleep 3
  [ "$(pid)" = "$before" ] || fail "O ícone $alias não abriu o app que já estava aberto."
  [ "$(screens)" = 1 ] || fail "O ícone $alias abriu outra tela do app: são $(screens)."
  adb shell input keyevent KEYCODE_HOME
  sleep 2
done

for action in SEARCH CONTINUE; do
  shortcut "$action"
  sleep 3
  adb shell dumpsys activity activities | grep -E 'topResumedActivity=.*app\.prancha/\.PranchaActivity' > /dev/null || fail "O atalho $action não abriu o app."
  [ "$(pid)" = "$before" ] || fail "O atalho $action reiniciou o app."
  [ "$(screens)" = 1 ] || fail "O atalho $action deixou $(screens) telas do app abertas."
done
echo "Os atalhos do ícone funcionam: os três ícones trocam com o app aberto, sem fechar nada."
