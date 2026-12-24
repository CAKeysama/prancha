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
# Os apps do sistema também escrevem muito nos primeiros segundos: com o espaço padrão, o registro da queda some.
adb logcat -G 16M || true
# O Google Play Services do emulador se atualiza nos primeiros minutos, e o Android fecha junto quem estiver pedindo algo
# a ele, até o WebView do sistema, que busca fontes lá ao abrir. Só nesse caso, que o próprio Android informa como motivo
# da saída, o app é aberto de novo e precisa continuar aberto como na primeira vez.
for attempt in 1 2 3; do
  adb logcat -c
  adb shell am start -W -n app.prancha/.MainActivity
  # O núcleo, as extensões do Mihon e a interface sobem nos primeiros segundos; 45 s cobrem um emulador lento.
  sleep 45
  adb logcat -d > "$out/logcat.txt" || true
  adb shell screencap -p /sdcard/prancha.png && adb pull /sdcard/prancha.png "$out/tela.png" || true
  pid="$(adb shell pidof app.prancha | tr -d '\r' || true)"
  if [ -n "$pid" ] || [ "$attempt" = 3 ] \
    || ! grep -qE 'ActivityManager: Killing [0-9]+:app\.prancha/.*depends on provider com\.google\.android\.gms/.* in dying proc' "$out/logcat.txt"; then
    break
  fi
  cp "$out/logcat.txt" "$out/logcat-play-services-$attempt.txt"
  echo "::notice::O Google Play Services do emulador se atualizou e o Android fechou o app junto. Abrindo de novo."
done
crash="$(grep -E 'FATAL EXCEPTION|Fatal signal|panicked at|Process app\.prancha .* has died|Force finishing activity app\.prancha' "$out/logcat.txt" || true)"
if [ -n "$crash" ]; then
  echo "::error::O app caiu no emulador:"
  grep -E -A25 'FATAL EXCEPTION|Fatal signal|panicked at' "$out/logcat.txt" | head -n 80 || true
  exit 1
fi
if [ -z "$pid" ]; then
  echo "::error::O app não está mais aberto 45 s depois de abrir."
  # O próprio Android guarda por que cada processo terminou: falta de memória, sinal, saída pelo app.
  adb shell dumpsys activity exit-info app.prancha | tee "$out/saida.txt" || true
  echo "O que o registro diz do app:"
  grep -E 'app\.prancha|lowmemorykiller|lmkd|am_kill|am_proc_died|libprancha' "$out/logcat.txt" | tail -n 80 || true
  exit 1
fi
echo "O app abriu e continua aberto (processo $pid)."
# O processo aberto não garante a tela: a primeira abertura mostra as boas-vindas, e o texto delas vem do núcleo e da
# interface prontos. O WebView só entrega o texto depois do primeiro pedido de acessibilidade, por isso as tentativas.
for _ in 1 2 3 4 5 6; do
  adb shell uiautomator dump /sdcard/tela.xml > /dev/null 2>&1 || true
  adb shell cat /sdcard/tela.xml > "$out/tela.xml" 2> /dev/null || true
  if grep -q 'Boas-vindas' "$out/tela.xml"; then
    echo "A tela de boas-vindas apareceu."
    exit 0
  fi
  sleep 5
done
echo "::warning::O app continua aberto, mas o texto das boas-vindas não foi encontrado. Veja tela.png no artefato."
echo "Textos na tela:"
grep -oE 'text="[^"]+"' "$out/tela.xml" | head -n 30 || true
# A imagem também no registro, para conferir sem baixar o artefato.
echo "tela.png em base64:"
base64 -w 0 "$out/tela.png" || true
echo
