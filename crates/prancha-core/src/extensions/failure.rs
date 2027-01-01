//! O que uma falha da fonte quer dizer. As extensões do Mihon devolvem só a frase da exceção, que vem do site, da rede
//! ou da própria extensão; aqui ela vira um código, uma frase que a pessoa entende e, quando o site respondeu, o status.
//! Vale para os dois lados que rodam essas extensões: o Suwayomi (`suwayomi.rs`) e o Android (`mihon.rs`).

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::net::Cancel;
use crate::error::{AppError, AppResult};

const MAX_MESSAGE_CHARS: usize = 300;
/// Uma falha passageira ganha outra chance depois desta pausa.
const RETRY_AFTER: Duration = Duration::from_millis(1500);
/// "Espere um pouco" do site: insistir logo só piora.
const RETRY_AFTER_LIMIT: Duration = Duration::from_secs(4);
/// Quem já esperou muito pela primeira tentativa não espera por outra.
const WORTH_RETRYING: Duration = Duration::from_secs(20);
const RETRY_STEP: Duration = Duration::from_millis(100);

fn has(text: &str, any: &[&str]) -> bool {
    any.iter().any(|part| text.contains(part))
}

/// O status em "HTTP error 503", a frase do Mihon e das extensões para uma resposta que não é de sucesso.
fn http_status(sentence: &str) -> Option<u16> {
    let lower = sentence.to_lowercase();
    let rest = &lower[lower.find("http error ")? + "http error ".len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|status| (400..600).contains(status))
}

fn http_message(status: u16) -> String {
    let why = match status {
        401 | 403 => "O site recusou o acesso",
        404 | 410 => "O site não tem mais esta página",
        429 => "O site pediu para esperar um pouco antes de tentar de novo",
        500..=599 => "O site está com problema agora",
        _ => "O site não aceitou o pedido",
    };
    format!("{why} (erro {status}).")
}

/// Sem a classe da exceção na frente (`java.net.SocketTimeoutException: timeout`).
fn without_class(sentence: &str) -> &str {
    match sentence.split_once(": ") {
        Some((class, rest)) if class.contains('.') && !class.contains(' ') && class.chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) && (class.ends_with("Exception") || class.ends_with("Error")) => without_class(rest),
        _ => sentence,
    }
}

/// `sentence` é a frase da exceção; `exceptions`, as linhas que dizem as classes dela e das que a causaram (sem a pilha).
pub fn describe(sentence: &str, exceptions: &str) -> AppError {
    let sentence = without_class(sentence.trim()).trim();
    if let Some(status) = http_status(sentence) {
        return AppError::site(status, http_message(status));
    }
    let all = format!("{sentence}\n{exceptions}").to_lowercase();
    if has(&all, &["unknownhostexception", "unable to resolve host", "no address associated with hostname"]) {
        return AppError::user("source_network", "Não foi possível encontrar o site desta fonte. Confira a internet; se ela estiver funcionando, o site pode ter mudado de endereço.");
    }
    if has(&all, &["sockettimeoutexception", "timed out", "interruptedioexception"]) || sentence.eq_ignore_ascii_case("timeout") {
        return AppError::user("source_network", "O site demorou demais para responder.");
    }
    if has(&all, &["connectexception", "connection reset", "connection refused", "failed to connect", "unexpected end of stream", "stream was reset", "connection closed", "software caused connection abort", "network is unreachable"]) {
        return AppError::user("source_network", "A conexão com o site caiu.");
    }
    if has(&all, &["serializationexception", "jsondecodingexception", "unexpected json token", "nullpointerexception"]) {
        return AppError::user("source_data", "O site respondeu de um jeito que esta extensão não entende. Ele pode ter mudado; veja se há uma versão nova da extensão.");
    }
    if has(&all, &["no chapters found"]) {
        return AppError::user("source_error", "A fonte não tem capítulos desta obra agora.");
    }
    AppError::user("source_error", format!("A fonte respondeu com erro: {}", sentence.chars().take(MAX_MESSAGE_CHARS).collect::<String>()))
}

/// Falhas que costumam passar sozinhas: o site engasgou ou a conexão caiu. Uma recusa ou uma página que não existe, não.
fn pause_before_retry(code: &str, http_status: u16) -> Option<Duration> {
    match (code, http_status) {
        (_, 429) => Some(RETRY_AFTER_LIMIT),
        (_, 408 | 500 | 502 | 503 | 504 | 520..=524) => Some(RETRY_AFTER),
        ("source_network", _) => Some(RETRY_AFTER),
        _ => None,
    }
}

/// A falha costuma passar sozinha: vale perguntar de novo mais tarde, antes de dizer que não deu.
pub fn is_passing(code: &str, http_status: u16) -> bool {
    pause_before_retry(code, http_status).is_some()
}

/// A falha é desta obra, e não da fonte: as outras obras da mesma fonte ainda podem responder.
pub fn is_of_one_work(code: &str, http_status: u16) -> bool {
    matches!(http_status, 404 | 410) || matches!(code, "series_not_located" | "series_blocked")
}

/// Faz o pedido e, numa falha passageira, tenta mais uma vez. Para o que a pessoa está esperando e para as obras
/// acompanhadas, em que uma falha vira aviso.
pub fn retrying<T>(cancel: Option<&Cancel>, attempt: impl Fn() -> AppResult<T>) -> AppResult<T> {
    let started = Instant::now();
    let error = match attempt() {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    let Some(pause) = pause_before_retry(error.code(), error.http_status()).filter(|_| started.elapsed() < WORTH_RETRYING) else { return Err(error) };
    let until = Instant::now() + pause;
    while Instant::now() < until {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(AppError::user("extension_cancelled", "Operação cancelada."));
        }
        std::thread::sleep(RETRY_STEP);
    }
    attempt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn each_kind_of_failure_gets_its_code_status_and_plain_words() {
        for (sentence, exceptions, code, status, says) in [
            ("HTTP error 503", "", "source_error", 503, "está com problema"),
            ("java.io.IOException: HTTP error 429", "", "source_error", 429, "esperar"),
            ("HTTP error 404", "", "source_error", 404, "não tem mais"),
            ("HTTP error 403", "", "source_error", 403, "recusou"),
            ("Unable to resolve host \"site.com\": No address associated with hostname", "", "source_network", 0, "encontrar o site"),
            ("site.com", "java.net.UnknownHostException: site.com", "source_network", 0, "encontrar o site"),
            ("timeout", "", "source_network", 0, "demorou"),
            ("java.net.SocketTimeoutException: Read timed out", "", "source_network", 0, "demorou"),
            ("Connection reset", "", "source_network", 0, "caiu"),
            ("Unexpected JSON token at offset 0", "", "source_data", 0, "versão nova"),
            ("No chapters found", "", "source_error", 0, "não tem capítulos"),
            ("Obra: não encontrada", "", "source_error", 0, "A fonte respondeu com erro: Obra: não encontrada"),
        ] {
            let error = describe(sentence, exceptions);
            assert_eq!((error.code(), error.http_status()), (code, status), "{sentence}");
            assert!(error.to_string().contains(says), "{sentence}: {error}");
            assert!(!error.to_string().contains("java."), "{error}");
        }
        assert!(describe(&"x".repeat(MAX_MESSAGE_CHARS + 50), "").to_string().chars().count() < MAX_MESSAGE_CHARS + 40);
    }

    #[test]
    fn only_a_passing_failure_gets_another_try() {
        let tries = AtomicUsize::new(0);
        let answer = retrying(None, || if tries.fetch_add(1, Ordering::Relaxed) == 0 { Err(describe("HTTP error 503", "")) } else { Ok(7) });
        assert_eq!((answer.unwrap(), tries.load(Ordering::Relaxed)), (7, 2));

        for refused in ["HTTP error 404", "HTTP error 403", "outra coisa"] {
            let tries = AtomicUsize::new(0);
            let _ = retrying::<()>(None, || {
                tries.fetch_add(1, Ordering::Relaxed);
                Err(describe(refused, ""))
            });
            assert_eq!(tries.load(Ordering::Relaxed), 1, "{refused}");
        }

        // Quem saiu da tela não espera a segunda tentativa.
        let left = Cancel::default();
        left.store(true, Ordering::Relaxed);
        let error = retrying::<()>(Some(&left), || Err(describe("timeout", ""))).unwrap_err();
        assert_eq!(error.code(), "extension_cancelled");
    }
}
