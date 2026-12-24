#!/usr/bin/env bash
# Abre o APK no emulador e confere que o app continua aberto: o APK de release passa pelo R8, que pode remover ou
# renomear o que as extensões do Mihon e a JNI chamam pelo nome, e aí o app fecha ao abrir (o APK de teste não passa
# pelo R8 e nunca mostra isso). Uso: scripts/android-smoke.sh <apk> <pasta para o logcat>
set -euo pipefail
apk="$1"
out="$2"
mkdir -p "$out"
adb wait-for-device
adb install -r "$apk"
adb logcat -c
adb shell am start -W -n app.prancha/.MainActivity
# O núcleo, as extensões do Mihon e a interface sobem nos primeiros segundos; 45 s cobrem um emulador lento.
sleep 45
adb logcat -d > "$out/logcat.txt" || true
adb shell screencap -p /sdcard/prancha.png && adb pull /sdcard/prancha.png "$out/tela.png" || true
pid="$(adb shell pidof app.prancha | tr -d '\r' || true)"
crash="$(grep -E 'FATAL EXCEPTION|Fatal signal|panicked at|Process app\.prancha .* has died|Force finishing activity app\.prancha' "$out/logcat.txt" || true)"
if [ -n "$crash" ]; then
  echo "::error::O app caiu no emulador:"
  grep -E -A25 'FATAL EXCEPTION|Fatal signal|panicked at' "$out/logcat.txt" | head -n 80 || true
  exit 1
fi
if [ -z "$pid" ]; then
  echo "::error::O app não está mais aberto 45 s depois de abrir."
  tail -n 80 "$out/logcat.txt"
  exit 1
fi
echo "O app abriu e continua aberto (processo $pid)."
