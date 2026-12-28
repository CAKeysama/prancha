//! Por que o Android encerrou a sessão anterior. Lá o fechamento normal quase nunca acontece: o sistema encerra o app
//! parado quando quer a memória, ou quando a pessoa o tira dos recentes, e nada disso é uma queda. O Android guarda o
//! motivo de cada encerramento (`ApplicationExitInfo`, Android 11 ou mais novo), e aqui fica só a decisão; quem lê o
//! registro é o Kotlin (`Exits.kt`).

use rusqlite::Connection;
use serde::Deserialize;

use crate::error::AppResult;
use crate::{diagnostics, telemetry};

// Os motivos de `android.app.ApplicationExitInfo` que podem ser uma queda.
const EXIT_SELF: i32 = 1;
const SIGNALED: i32 = 2;
const LOW_MEMORY: i32 = 3;
const CRASH: i32 = 4;
const CRASH_NATIVE: i32 = 5;
const ANR: i32 = 6;
const INITIALIZATION_FAILURE: i32 = 7;
const EXCESSIVE_RESOURCE_USAGE: i32 = 9;
const DEPENDENCY_DIED: i32 = 12;

/// `RunningAppProcessInfo.IMPORTANCE_FOREGROUND`: o app estava na tela.
const ON_SCREEN: i32 = 100;
/// Sinais com que o sistema encerra um processo; os outros vêm de um erro do próprio app.
const SIGKILL: i32 = 9;
const SIGTERM: i32 = 15;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ending {
    pub reason: i32,
    /// Código de saída ou número do sinal, conforme o motivo.
    #[serde(default)]
    pub status: i32,
    #[serde(default)]
    pub importance: i32,
    #[serde(default)]
    pub description: Option<String>,
    /// Onde o app parou, quando o Android ou o Kotlin guardou.
    #[serde(default)]
    pub trace: Option<String>,
}

impl Ending {
    /// O nome da queda, ou `None` quando o encerramento é a vida normal de um app no Android.
    pub fn crash(&self) -> Option<&'static str> {
        let on_screen = self.importance > 0 && self.importance <= ON_SCREEN;
        match self.reason {
            CRASH => Some("erro não tratado"),
            CRASH_NATIVE => Some("erro no código nativo"),
            ANR => Some("parou de responder"),
            INITIALIZATION_FAILURE => Some("não terminou de abrir"),
            EXIT_SELF if self.status != 0 => Some("encerrou com erro"),
            SIGNALED if !matches!(self.status, SIGKILL | SIGTERM) => Some("encerrado por um erro"),
            // Com o app na tela, a pessoa vê o app sumir; fora dela, é o sistema abrindo espaço.
            LOW_MEMORY if on_screen => Some("faltou memória com o app na tela"),
            SIGNALED | EXCESSIVE_RESOURCE_USAGE | DEPENDENCY_DIED if on_screen => Some("encerrado pelo sistema com o app na tela"),
            _ => None,
        }
    }
}

/// Antes de conferir as marcas da sessão anterior: apaga as duas quando o encerramento não foi queda. `find` recebe o
/// processo e a hora de abertura daquela sessão, e só é chamado se ela não fechou normalmente. Sem registro do
/// encerramento (o celular desligou, ou o Android é antigo), na dúvida não houve queda.
pub fn settle(conn: &Connection, find: impl FnOnce(&diagnostics::Session) -> Option<Ending>) -> AppResult<()> {
    let Some(session) = diagnostics::open_session(conn)? else { return Ok(()) };
    let ending = find(&session);
    if let Some((ending, what)) = ending.as_ref().and_then(|e| Some((e, e.crash()?))) {
        let more = [&ending.description, &ending.trace].into_iter().flatten().map(|t| format!("\n{}", t.trim_end())).collect::<String>();
        log::error!("o Android registrou uma queda: {what} (motivo {}, código {}){more}", ending.reason, ending.status);
        return Ok(());
    }
    match ending {
        Some(e) => log::info!("o Android encerrou a sessão anterior (motivo {}, código {}); não foi queda", e.reason, e.status),
        None => log::info!("a sessão anterior terminou sem registro de queda"),
    }
    diagnostics::on_exit(conn)?;
    telemetry::forget_running(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db, library};
    use serde_json::json;

    fn ending(reason: i32, status: i32, importance: i32) -> Ending {
        Ending { reason, status, importance, ..Default::default() }
    }

    #[test]
    fn only_failures_are_crashes() {
        // Guardado (400), com o serviço de downloads (125) e na tela (100).
        for importance in [400, 125, 100] {
            for (reason, status) in [(CRASH, 0), (CRASH_NATIVE, 6), (ANR, 0), (INITIALIZATION_FAILURE, 0), (EXIT_SELF, 101), (SIGNALED, 11)] {
                assert!(ending(reason, status, importance).crash().is_some(), "motivo {reason}, importância {importance}");
            }
            // Saída pedida, pessoa que fechou, permissão trocada, atualização, usuário trocado, congelado, desconhecido.
            for reason in [0, EXIT_SELF, 8, 10, 11, 13, 14, 15, 16, 99] {
                assert_eq!(ending(reason, 0, importance).crash(), None, "motivo {reason}, importância {importance}");
            }
        }
    }

    #[test]
    fn the_system_taking_the_app_back_only_counts_on_screen() {
        for (reason, status) in [(LOW_MEMORY, 0), (SIGNALED, SIGKILL), (EXCESSIVE_RESOURCE_USAGE, 0), (DEPENDENCY_DIED, 0)] {
            assert!(ending(reason, status, 100).crash().is_some(), "motivo {reason}");
            for importance in [0, 125, 200, 400] {
                assert_eq!(ending(reason, status, importance).crash(), None, "motivo {reason}, importância {importance}");
            }
        }
    }

    #[test]
    fn the_marks_survive_only_a_real_crash() {
        let conn = db::open_in_memory().unwrap();
        let reopen = |found: Option<Ending>| {
            settle(&conn, |session| {
                assert_eq!(session.pid, std::process::id());
                assert!(session.started_at > 0);
                found
            })
            .unwrap();
            let telemetry_crash = library::get_setting(&conn, "telemetry.running").unwrap().is_some();
            library::set_setting(&conn, "telemetry.running", &json!(true)).unwrap();
            (diagnostics::on_launch(&conn).unwrap(), telemetry_crash)
        };
        settle(&conn, |_| panic!("sem sessão aberta, não há o que procurar")).unwrap();
        diagnostics::on_launch(&conn).unwrap();
        assert_eq!(reopen(Some(ending(LOW_MEMORY, 0, 400))), (false, false));
        assert_eq!(reopen(None), (false, false));
        assert_eq!(reopen(Some(ending(CRASH, 0, 100))), (true, true));
        diagnostics::on_exit(&conn).unwrap();
        settle(&conn, |_| panic!("fechou normalmente")).unwrap();
    }

    #[test]
    fn reads_what_the_kotlin_side_sends() {
        let full: Ending = serde_json::from_value(json!({ "reason": 6, "status": 0, "importance": 100, "description": "Input dispatching timed out", "trace": "\"main\"" })).unwrap();
        assert_eq!((full.crash(), full.description.as_deref()), (Some("parou de responder"), Some("Input dispatching timed out")));
        let old_android: Ending = serde_json::from_value(json!({ "reason": 4 })).unwrap();
        assert!(old_android.crash().is_some());
    }
}
