//! O cofre do Linux. O chaveiro do sistema (Secret Service: GNOME Keyring, KWallet, KeePassXC) guarda uma chave
//! aleatória do Prancha, e os tokens ficam no banco cifrados por ela (AES-256-GCM). Assim o formato é o mesmo dos outros
//! sistemas, com os dados no banco, e uma cópia do banco levada para outra máquina não abre.

use std::collections::HashMap;
use std::sync::Mutex;

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use secret_service::EncryptionType;
use secret_service::blocking::SecretService;

use super::vault::{LOCKED, Vault, unavailable};
use crate::error::{AppError, AppResult};

const PREFIX: &[u8] = b"PL1";
const CONTEXT: &[u8] = b"Prancha/MyAnimeList/tokens";
const KEY_BYTES: usize = 32;

fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([("application", "app.prancha.desktop"), ("purpose", "session-key")])
}

#[derive(Default)]
struct State {
    key: Option<[u8; KEY_BYTES]>,
    /// A pessoa já recusou abrir o chaveiro nesta sessão: a sincronização, que roda sozinha, não pergunta de novo.
    refused: bool,
}

#[derive(Default)]
pub struct Keyring {
    state: Mutex<State>,
}

fn locked() -> AppError {
    AppError::user(LOCKED, "O chaveiro do sistema está trancado. Destranque para o Prancha usar a sua conta.")
}

fn missing() -> AppError {
    AppError::user("mal_vault", "Não encontrei um chaveiro do sistema para guardar a conexão. Instale e abra o GNOME Keyring, o KWallet ou o KeePassXC e tente de novo.")
}

fn describe(error: secret_service::Error) -> AppError {
    use secret_service::Error;
    log::warn!("chaveiro do sistema: {error}");
    match error {
        Error::Locked | Error::Prompt | Error::PromptDisconnected => locked(),
        Error::Unavailable | Error::Zbus(_) | Error::ZbusFdo(_) => missing(),
        _ => unavailable(),
    }
}

/// A chave do Prancha no chaveiro. Com `create`, cria a que faltar.
fn fetch(create: bool) -> AppResult<Option<[u8; KEY_BYTES]>> {
    let service = SecretService::connect(EncryptionType::Dh).map_err(describe)?;
    let found = service.search_items(attributes()).map_err(describe)?;
    if let Some(item) = found.unlocked.first().or(found.locked.first()) {
        item.ensure_unlocked().or_else(|_| item.unlock()).map_err(describe)?;
        // Um segredo com outro tamanho não é nosso: melhor falhar do que trocar a chave de quem já tem dados cifrados.
        let secret = item.get_secret().map_err(describe)?;
        return secret.try_into().map(Some).map_err(|_| unavailable());
    }
    if !create {
        return Ok(None);
    }
    let mut key = [0u8; KEY_BYTES];
    getrandom::fill(&mut key).map_err(|_| unavailable())?;
    let collection = service.get_any_collection().map_err(describe)?;
    collection.ensure_unlocked().or_else(|_| collection.unlock()).map_err(describe)?;
    collection.create_item("Prancha", attributes(), &key, false, "application/octet-stream").map_err(describe)?;
    Ok(Some(key))
}

impl Keyring {
    fn key(&self, create: bool) -> AppResult<[u8; KEY_BYTES]> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(key) = state.key {
            return Ok(key);
        }
        // Conectar a conta é um pedido da pessoa, e aí vale perguntar de novo.
        if state.refused && !create {
            return Err(locked());
        }
        match fetch(create) {
            Ok(Some(key)) => {
                *state = State { key: Some(key), refused: false };
                Ok(key)
            }
            Ok(None) => Err(unavailable()),
            Err(e) => {
                state.refused = e.code() == LOCKED;
                Err(e)
            }
        }
    }
}

fn cipher(key: &[u8; KEY_BYTES]) -> AppResult<LessSafeKey> {
    Ok(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|_| unavailable())?))
}

fn seal_with(key: &[u8; KEY_BYTES], plain: &[u8]) -> AppResult<Vec<u8>> {
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|_| unavailable())?;
    let mut body = plain.to_vec();
    cipher(key)?.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(CONTEXT), &mut body).map_err(|_| unavailable())?;
    Ok([PREFIX, &nonce, &body].concat())
}

fn open_with(key: &[u8; KEY_BYTES], sealed: &[u8]) -> AppResult<Vec<u8>> {
    let rest = sealed.strip_prefix(PREFIX).ok_or_else(unavailable)?;
    let (nonce, body) = rest.split_at_checked(NONCE_LEN).ok_or_else(unavailable)?;
    let mut body = body.to_vec();
    let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| unavailable())?;
    let plain = cipher(key)?.open_in_place(nonce, Aad::from(CONTEXT), &mut body).map_err(|_| unavailable())?;
    Ok(plain.to_vec())
}

impl Vault for Keyring {
    fn seal(&self, plain: &[u8]) -> AppResult<Vec<u8>> {
        seal_with(&self.key(true)?, plain)
    }
    fn open(&self, sealed: &[u8]) -> AppResult<Vec<u8>> {
        open_with(&self.key(false)?, sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_key_opens_and_nothing_goes_in_clear() {
        let (key, other) = ([1u8; KEY_BYTES], [2u8; KEY_BYTES]);
        let sealed = seal_with(&key, b"token-secreto").unwrap();
        assert!(!sealed.windows(5).any(|w| w == b"token"));
        assert_ne!(sealed, seal_with(&key, b"token-secreto").unwrap(), "cada gravação usa um nonce novo");
        assert_eq!(open_with(&key, &sealed).unwrap(), b"token-secreto");
        assert!(open_with(&other, &sealed).is_err());
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(open_with(&key, &changed).is_err());
        for short in [&b""[..], b"PL1", b"PL1abc", b"outra coisa"] {
            assert!(open_with(&key, short).is_err());
        }
    }

    // Rode dentro de uma sessão com o chaveiro aberto: `cargo test --lib linux_vault -- --ignored`.
    #[test]
    #[ignore = "depende de um chaveiro do sistema aberto"]
    fn the_key_survives_in_the_system_keyring() {
        let sealed = Keyring::default().seal(b"token").unwrap();
        assert_eq!(Keyring::default().open(&sealed).unwrap(), b"token");
    }
}
