#!/usr/bin/env bash
# Confere no emulador o que conta como queda, depois do android-smoke.sh (o app já está instalado): o Android encerrar o app
# parado, a pessoa tirá-lo dos recentes ou forçar a parada não é queda; um erro que derruba o app é, e deixa no registro
# onde foi (Exits.kt e crates/prancha-core/src/exit_reason.rs). Com downloads correndo, tirá-lo dos recentes não encerra nada. Precisa de um emulador que aceite `adb root`.
set -euo pipefail
adb root > /dev/null
adb wait-for-device
sleep 2
# A caixa "O app parou" ficaria por cima dos testes seguintes.
adb shell settings put global hide_error_dialogs 1

failed=0
pid() { adb shell pidof app.prancha | tr -d '\r' || true; }
log() { adb shell "find /data/data/app.prancha/ -name 'prancha*.log' -exec cat {} +"; }
# Quantas vezes o registro do app diz isto.
count() { log | grep -c "$1" || true; }
open_app() {
  local ready before
  before="$(count ' iniciando')"
  adb shell am start -W -n app.prancha/.MainActivity > /dev/null
  for _ in $(seq 20); do
    ready="$(count ' iniciando')"
    [ "$ready" -gt "$before" ] && break
    sleep 1
  done
  sleep 5
}
leave_app() { adb shell input keyevent KEYCODE_HOME; sleep 3; }
remove_from_recents() {
  local task
  task="$(adb shell dumpsys activity activities | grep -oE 'Task\{[^}]*app\.prancha[^}]*\}' | grep -oE '#[0-9]+' | head -n 1 | tr -d '#' || true)"
  adb shell am stack remove "$task"
}
# Encerra o app do jeito pedido, abre de novo e compara: check <nome> <0 se não é queda, 1 se é> <comando...>
check() {
  local name="$1" expected="$2" before after
  shift 2
  before="$(count 'terminou sem fechar o Prancha')"
  "$@" > /dev/null || true
  for _ in $(seq 10); do [ -z "$(pid)" ] && break; sleep 1; done
  if [ -n "$(pid)" ]; then
    echo "::error::$name: o app não encerrou."
    failed=1
    return
  fi
  open_app
  after="$(count 'terminou sem fechar o Prancha')"
  if [ "$((after - before))" = "$expected" ]; then
    echo "$name: certo."
  else
    echo "::error::$name: contou $((after - before)) queda(s), e deveria contar $expected."
    failed=1
  fi
  log | grep -E 'o Android (encerrou|registrou)|sem registro de queda' | tail -n 1 || true
}

adb shell am force-stop app.prancha
open_app
leave_app
check "Encerrado pelo Android com o app parado" 0 adb shell am kill app.prancha
leave_app
check "Tirado dos recentes" 0 remove_from_recents
# Com downloads correndo, o serviço segura o processo quando a tela sai dos recentes, e abrir o app de novo troca o
# processo sem contar queda (PranchaActivity.kt).
adb shell am start-foreground-service -n app.prancha/.DownloadService > /dev/null
leave_app
kept="$(pid)"
before="$(count 'terminou sem fechar o Prancha')"
remove_from_recents
sleep 10
if [ -n "$kept" ] && [ "$(pid)" = "$kept" ]; then
  echo "Tirado dos recentes com downloads: o processo continua."
else
  echo "::error::Tirado dos recentes com downloads: o processo era '$kept' e ficou '$(pid)'."
  failed=1
fi
log | tail -n 25
open_app
sleep 5
adb shell uiautomator dump /sdcard/t.xml > /dev/null 2>&1; sleep 2; adb shell uiautomator dump /sdcard/t.xml > /dev/null 2>&1 || true
adb shell cat /sdcard/t.xml | grep -oE 'text="[^"]+"' | head -n 12 || true
adb logcat -d | grep -E "FATAL|Fatal signal|panicked|PranchaActivity" | tail -n 20 || true
if [ -z "$(pid)" ] || [ "$(pid)" = "$kept" ]; then
  echo "::error::O app não abriu de novo depois dos downloads sem a tela: processo '$(pid)'."
  failed=1
fi
[ "$(count 'terminou sem fechar o Prancha')" = "$before" ] || { echo "::error::Abrir o app depois dos downloads sem a tela contou queda."; failed=1; }
adb shell dumpsys activity activities | grep -E 'topResumedActivity=.* app\.prancha/' > /dev/null || { echo "::error::A tela do app não voltou depois dos downloads."; failed=1; }
check "Parada forçada" 0 adb shell am force-stop app.prancha
# Pelo número: pelo nome, o comando derruba também o processo do WebView, e aí é o WebView que derruba o app.
check "Queda de verdade" 1 adb shell am crash "$(pid)"
log | grep -A8 'o Android registrou uma queda: erro não tratado' | tail -n 9 | grep -q 'at ' || { echo "::error::O registro não diz onde o app caiu."; failed=1; }

if [ "$failed" != 0 ]; then
  adb shell dumpsys activity exit-info app.prancha | head -n 80 || true
  adb logcat -b crash -d | tail -n 80 || true
  log | tail -n 60 || true
  exit 1
fi
echo "Só a queda de verdade conta como queda."
