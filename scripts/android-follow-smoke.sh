#!/usr/bin/env bash
# Confere no emulador a verificação das obras acompanhadas com o app fechado (FollowWorker), depois do
# android-exits-smoke.sh: o processo que o Android acorda sem a interface precisa alcançar as extensões do Mihon. A obra de
# teste é de uma fonte que não está no aparelho, e quem sabe dizer isso é o lado Kotlin das extensões: o aviso com essa
# frase prova que a pergunta chegou lá, sem depender de site nenhum. Precisa de um emulador que aceite `adb root`.
set -euo pipefail
data=/data/data/app.prancha
work="$data/no_backup/androidx.work.workdb"

pid() { adb shell pidof app.prancha | tr -d '\r' || true; }
# Como o próprio app: um arquivo do banco criado pelo root não abriria nele.
sql() { adb shell "su $owner sqlite3 -cmd '.timeout 5000' $1" | tr -d '\r'; }
fail() {
  echo "::error::$1"
  echo "Avisos no banco:"
  sql "$db" <<< "SELECT kind, body, payload FROM notifications ORDER BY id DESC LIMIT 5;" || true
  echo "Trabalhos do WorkManager:"
  sql "$work" <<< "SELECT worker_class_name, state, run_attempt_count, last_enqueue_time FROM workspec;" || true
  adb logcat -d | grep -E 'Prancha|WM-|JobScheduler.*app\.prancha|AndroidRuntime|panicked at' | tail -n 80 || true
  exit 1
}
close_app() {
  adb shell input keyevent KEYCODE_HOME
  sleep 3
  adb shell am kill app.prancha
  for _ in $(seq 10); do [ -z "$(pid)" ] && return 0; sleep 1; done
  fail "O app não fechou para o teste."
}

adb root > /dev/null
adb wait-for-device
db="$(adb shell find $data/ -name prancha.db | tr -d '\r' | head -n 1)"
[ -n "$db" ] || { echo "::error::O banco do app não foi encontrado."; exit 1; }
owner="$(adb shell stat -c %u "$db" | tr -d '\r')"
close_app
sql "$db" <<'SQL'
INSERT OR REPLACE INTO settings (key, value) VALUES ('plugins.online', 'true');
INSERT INTO installed_extensions (id, repository_id, repository_name, public_key, key_fingerprint, name, version, entry, file_name, sha256, installed_at, updated_at)
VALUES ('teste.fumaca', 'r', 'R', 'k', 'f', 'Teste', '1.0.0', '{"id":"teste.fumaca","name":"Teste","version":"1.0.0","languages":["pt-BR"],"runtime":"suwayomi","apiVersion":"1","minAppVersion":"0.1.0","artifactUrl":"https://exemplo.invalid/a.apk","size":1,"sha256":"h","signatureUrl":"","contentRating":"general","sources":[{"id":"424242","name":"Teste","language":"pt-BR","contentRating":"general"}],"capabilities":{"network":true,"storage":false,"authentication":false}}', 'e', 'h', 1, 1);
INSERT INTO extension_sources (extension_id, source_id, name, language, rating, direction, supports_latest, supports_search)
VALUES ('teste.fumaca', '424242', 'Teste', 'pt-BR', 'general', 'ltr', 1, 1);
INSERT INTO online_series (extension_id, source_id, remote_id, title, following, created_at, updated_at)
VALUES ('teste.fumaca', '424242', '424242:/obra', 'Obra de teste', 1, 1, 1);
SQL
# A hora marcada passa a ser agora: sem isto, o WorkManager adia a tarefa que o teste adianta.
sql "$work" <<< "UPDATE workspec SET last_enqueue_time = 0, run_attempt_count = 0 WHERE worker_class_name = 'app.prancha.FollowWorker';"
job="$(sql "$work" <<< "SELECT i.system_id FROM SystemIdInfo i JOIN workspec w ON w.id = i.work_spec_id WHERE w.worker_class_name = 'app.prancha.FollowWorker' LIMIT 1;")"
[ -n "$job" ] || fail "A verificação em segundo plano não está agendada."

adb logcat -c
# O Android 14 separa as tarefas do WorkManager num espaço próprio.
adb shell cmd jobscheduler run -f -n androidx.work.systemjobscheduler app.prancha "$job" || adb shell cmd jobscheduler run -f app.prancha "$job"
notice=""
for _ in $(seq 45); do
  notice="$(sql "$db" <<< "SELECT body FROM notifications WHERE kind = 'sync_failed' AND body LIKE 'Obra de teste%';")"
  [ -z "$notice" ] || break
  sleep 1
done
[ -n "$notice" ] || fail "A verificação com o app fechado não terminou."
echo "Aviso: $notice"
adb shell dumpsys activity activities | grep -E 'Task\{[^}]*app\.prancha[^}]*visible=true' && fail "A interface abriu: o teste precisa dela fechada."
grep -q 'não está instalada no celular' <<< "$notice" || fail "Com o app fechado, a verificação não alcançou as extensões do Mihon."
crash="$(adb logcat -d | grep -E 'Fatal signal.*app\.prancha|Process: app\.prancha,|panicked at' || true)"
[ -z "$crash" ] || fail "A verificação derrubou o app: $crash"

# Os testes seguintes contam com a biblioteca vazia.
close_app
sql "$db" <<'SQL'
DELETE FROM notifications WHERE body LIKE 'Obra de teste%';
DELETE FROM online_series WHERE extension_id = 'teste.fumaca';
DELETE FROM extension_sources WHERE extension_id = 'teste.fumaca';
DELETE FROM installed_extensions WHERE id = 'teste.fumaca';
DELETE FROM settings WHERE key = 'plugins.online';
SQL
echo "Com o app fechado, a verificação das obras acompanhadas alcança as extensões do Mihon."
