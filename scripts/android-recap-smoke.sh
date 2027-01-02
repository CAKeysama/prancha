#!/usr/bin/env bash
# Confere no emulador o Recap do ano, com o app já instalado (android-smoke.sh): ele abre com um histórico de teste, vai até
# a última tela, e a imagem chega à galeria e ao compartilhar do sistema. Precisa de um emulador que aceite `adb root`. Uso: scripts/android-recap-smoke.sh <pasta para as imagens>
set -euo pipefail
out="$1"
mkdir -p "$out"
data=/data/data/app.prancha
# Em janeiro e fevereiro é o ano passado que abre; depois, ele é o único ano com leituras.
year=$(($(date +%Y) - 1))

snapshot() {
  adb shell screencap -p "/sdcard/$1.png" && adb pull "/sdcard/$1.png" "$out/$1.png" > /dev/null || true
  echo "$1.png em base64, para conferir sem baixar o artefato:"
  base64 -w 0 "$out/$1.png" || true
  echo
}
fail() {
  echo "::error::$1"
  snapshot recap-falha
  grep -oE '(text|content-desc)="[^"]+"[^>]*bounds="[^"]+"' "$out/tela.xml" | sed -E 's/" .*bounds=/" /' | head -n 60 || true
  adb logcat -d | grep -E 'FATAL EXCEPTION|Fatal signal|panicked at|chromium.*ERROR|Tauri/Console' | tail -n 30 || true
  exit 1
}
# Como o próprio app: um arquivo do banco criado pelo root não abriria nele.
sql() { adb shell "su $owner sqlite3 -cmd '.timeout 5000' $db" | tr -d '\r'; }
# O centro do primeiro item da tela com este texto ou esta descrição (expressão regular), em "x y". Vazio se não houver.
find_item() {
  adb shell rm -f /sdcard/tela.xml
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
    for _ in 1 2 3 4; do
      sleep 1
      [ -z "$(find_item "$2")" ] || return 0
    done
  done
  return 1
}

adb root > /dev/null
adb wait-for-device
# Sem balões: o aviso do Google Play Services desligado (android-smoke.sh) cobre o topo da tela e fica com os toques.
adb shell settings put global heads_up_notifications_enabled 0
adb shell am force-stop app.prancha
sleep 2
db="$(adb shell find $data/ -name prancha.db | tr -d '\r' | head -n 1)"
[ -n "$db" ] || { echo "::error::O banco do app não foi encontrado."; exit 1; }
owner="$(adb shell stat -c %u "$db" | tr -d '\r')"
# Oito obras e 60 leituras à noite, em dezembro.
sql <<SQL
WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 7)
INSERT INTO reading_works (kind, work_key, title, author, genres, updated_at)
SELECT 'series', json_array('série', 'teste.recap', 'f', 'obra-' || i), 'Obra de teste ' || (i + 1), 'Autor ' || (i % 3 + 1), '["Ação","Drama"]', 1 FROM n;
WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 59)
INSERT INTO reading_log (uid, work_id, item_key, item_title, item_number, started_at, ended_at, active_ms, pages, page_count, finished, mode, platform, utc_offset)
SELECT 'teste-recap-' || i, (SELECT id FROM reading_works WHERE work_key = json_array('série', 'teste.recap', 'f', 'obra-' || (i % 8 * (i % 3) / 2))),
       'cap-' || i, 'Capítulo ' || (i + 1), i + 1, t, t + 900000, 900000, 20, 20, 1, 'webtoon', 'android', 0
  FROM (SELECT i, (strftime('%s', '$year-12-02') + i / 3 * 86400 + 75600 + i % 3 * 1200) * 1000 AS t FROM n);
SQL
[ "$(sql <<< "SELECT count(*) FROM reading_log WHERE uid LIKE 'teste-recap-%';")" = 60 ] || fail "O histórico de teste não foi gravado."

adb logcat -c
adb shell am start -W -n app.prancha/.MainActivity > /dev/null
sleep 8
# As boas-vindas, se outro teste não passou por elas, e a pergunta da telemetria cobrem o menu.
for cover in 'Pular configuração' 'Agora não'; do
  for _ in 1 2 3; do
    at="$(find_item "$cover")"
    # shellcheck disable=SC2086
    [ -z "$at" ] || { adb shell input tap $at; sleep 2; break; }
    sleep 1
  done
done
tap_until 'Mais' 'Recap' || fail "O Recap não está em Mais."
tap_until 'Recap' 'Fechar o Recap' || fail "O Recap não abriu."
sleep 3
snapshot recap-capa
read -r width height <<< "$(adb shell wm size | tr -d '\r' | sed -nE 's/.*: ([0-9]+)x([0-9]+).*/\1 \2/p' | tail -n 1)"
save=""
for step in $(seq 20); do
  adb shell input swipe $((width * 8 / 10)) $((height / 2)) $((width * 2 / 10)) $((height / 2)) 150
  sleep 4
  [ "$step" != 1 ] && [ "$step" != 3 ] && [ "$step" != 6 ] || snapshot "recap-$step"
  save="$(find_item 'Salvar imagem')"
  [ -z "$save" ] || break
done
[ -n "$save" ] || fail "A última tela do Recap não apareceu."
echo "A última tela apareceu depois de $step toques."
[ "$step" -ge 6 ] || fail "O Recap mostrou só $step telas com um histórico completo."
# A câmera mostra o ano todo antes de chegar à imagem.
sleep 6
snapshot recap-imagem

file="/sdcard/Pictures/Prancha/Prancha Recap $year.png"
save="$(find_item 'Salvar imagem')"
# shellcheck disable=SC2086
adb shell input tap $save
for _ in $(seq 20); do
  adb shell "ls '$file'" > /dev/null 2>&1 && break
  sleep 1
done
adb pull "$file" "$out/recap-galeria.png" > /dev/null || fail "A imagem não chegou à galeria."
[ "$(head -c 4 "$out/recap-galeria.png" | tail -c 3)" = PNG ] || fail "A imagem da galeria não é um PNG."
sleep 4

share="$(find_item 'Compartilhar')"
[ -n "$share" ] || fail "O botão de compartilhar não apareceu."
# shellcheck disable=SC2086
adb shell input tap $share
chooser=""
for _ in $(seq 20); do
  chooser="$(adb shell dumpsys activity activities | grep -E 'topResumedActivity.*Chooser' || true)"
  [ -z "$chooser" ] || break
  sleep 1
done
[ -n "$chooser" ] || fail "O compartilhar do Android não abriu."
snapshot recap-compartilhar
adb shell input keyevent KEYCODE_BACK
sleep 2
crash="$(adb logcat -d | grep -E 'Fatal signal.*app\.prancha|Process: app\.prancha,|panicked at' || true)"
[ -z "$crash" ] || fail "O Recap derrubou o app: $crash"

adb shell am force-stop app.prancha
sql <<< "DELETE FROM reading_log WHERE uid LIKE 'teste-recap-%'; DELETE FROM reading_works WHERE work_key LIKE '%teste.recap%';"
echo "O Recap abre, e a imagem vai para a galeria e para o compartilhar."
