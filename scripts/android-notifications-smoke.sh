#!/usr/bin/env bash
# Confere no emulador o ícone das notificações, depois do android-widgets-smoke.sh (o app já está instalado): a dos downloads,
# feita em Kotlin, e a dos avisos, que passa pelo plugin do Tauri, saem com a logo do Prancha. O plugin acha o desenho pelo
# nome e, sem ele, usa um "i" genérico sem dar erro. Uso: scripts/android-notifications-smoke.sh <pasta para as imagens>
set -euo pipefail
out="$1"
mkdir -p "$out"

snapshot() {
  adb shell screencap -p "/sdcard/$1.png" && adb pull "/sdcard/$1.png" "$out/$1.png" > /dev/null || true
  echo "$1.png em base64, para conferir sem baixar o artefato:"
  base64 -w 0 "$out/$1.png" || true
  echo
}
fail() {
  echo "::error::$1"
  snapshot notificacao-falha
  grep -oE '(text|content-desc)="[^"]+"[^>]*bounds="[^"]+"' "$out/tela.xml" | sed -E 's/" .*bounds=/" /' || true
  adb shell dumpsys notification --noredact | grep -A12 'NotificationRecord.*app\.prancha' || true
  exit 1
}
# O centro do primeiro item da tela com este texto ou esta descrição (expressão regular), em "x y". Vazio se não houver.
find_item() {
  adb shell uiautomator dump /sdcard/tela.xml > /dev/null 2>&1 || true
  adb shell cat /sdcard/tela.xml > "$out/tela.xml" 2> /dev/null || true
  tr '>' '\n' < "$out/tela.xml" | grep -E "(text|content-desc)=\"($1)\"" | head -n 1 |
    sed -nE 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/p' |
    awk '{ print int(($1 + $3) / 2), int(($2 + $4) / 2) }' || true
}
# Toca em $1 até $2 aparecer: um toque durante a animação de uma tela se perde.
tap_until() {
  local at
  for _ in 1 2 3 4; do
    at="$(find_item "$1")"
    # shellcheck disable=SC2086
    [ -z "$at" ] || adb shell input tap $at
    for _ in 1 2 3; do
      sleep 1
      [ -z "$(find_item "$2")" ] || return 0
    done
  done
  return 1
}
# O desenho da notificação do app neste canal: os recursos do app começam por 0x7f, e os genéricos do Android, por 0x01.
small_icon() {
  adb shell dumpsys notification --noredact | tr -d '\r' | grep -A12 "NotificationRecord.*pkg=app\.prancha.*channel=$1 " |
    grep -m 1 -oE 'icon=Icon\([^)]*\)' | grep -oE 'id=0x[0-9a-f]+' | cut -d= -f2 || true
}

# Com o Google Play Services desligado (android-smoke.sh), o Android avisa disso num balão por cima do topo da tela, e os
# toques cairiam nele. Sem balões, as notificações vão direto para a lista.
adb shell settings put global heads_up_notifications_enabled 0
adb shell pm grant app.prancha android.permission.POST_NOTIFICATIONS
adb shell am force-stop app.prancha
adb shell am start -W -n app.prancha/.MainActivity > /dev/null
sleep 8
adb shell am start-foreground-service -n app.prancha/.DownloadService > /dev/null
# O Android pode segurar por uns 10 segundos a notificação de um serviço.
downloads=""
for _ in $(seq 20); do
  downloads="$(small_icon downloads)"
  [ -z "$downloads" ] || break
  sleep 1
done
[[ "$downloads" == 0x7f* ]] || fail "A notificação dos downloads não usa um desenho do app: '$downloads'."

# O aviso de teste fica em Mais › Configurações › Notificações, depois das boas-vindas da primeira abertura.
open_settings() {
  tap_until 'Pular configuração' 'Mais' && tap_until 'Mais' 'Configurações[^"]*' &&
    tap_until 'Configurações[^"]*' 'Aparência[^"]*' && tap_until 'Notificações[^"]*' 'Capítulos novos[^"]*'
}
open_settings || fail "As configurações de notificações não abriram."
# O botão de teste é o último da tela.
read -r width height <<< "$(adb shell wm size | tr -d '\r' | sed -nE 's/.*: ([0-9]+)x([0-9]+).*/\1 \2/p' | tail -n 1)"
for _ in 1 2 3 4; do
  adb shell input swipe $((width / 2)) $((height * 7 / 10)) $((width / 2)) $((height * 2 / 10)) 200
  sleep 1
done
notice=""
for _ in 1 2 3 4; do
  at="$(find_item 'Enviar notificação de teste')"
  # shellcheck disable=SC2086
  [ -z "$at" ] || adb shell input tap $at
  sleep 3
  notice="$(small_icon default)"
  [ -z "$notice" ] || break
done
[ -n "$notice" ] || fail "O aviso de teste não apareceu."
[ "$notice" = "$downloads" ] || fail "A notificação de aviso usa o desenho '$notice', e a dos downloads, '$downloads'."
# Numa tela maior, a lista inteira cabe na imagem.
adb shell wm size $((width * 2))x$((height * 2))
adb shell wm density 200
sleep 5
adb shell cmd statusbar expand-notifications
sleep 3
snapshot notificacoes
adb shell cmd statusbar collapse
adb shell wm size reset
adb shell wm density reset
echo "As notificações saem com a logo do Prancha."
