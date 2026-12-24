//! O identificador das obras e dos capítulos das fontes do Mihon: `<fonte>:<endereço>`, igual no Windows e no Android.
//! No Mihon tudo é um endereço dentro de uma fonte, e o número da fonte sai do nome, do idioma e da versão dela, então
//! o par vale em qualquer aparelho. É ele que a sincronização e o backup carregam.
//!
//! Até a 0.15, o PC guardava o número da obra no banco do Suwayomi daquele PC. Ver `identity.rs`.

use crate::error::{AppError, AppResult};

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// As fontes do Mihon têm números como identificador, então o primeiro `:` separa.
pub fn encode(source_id: &str, payload: &str) -> String {
    format!("{source_id}:{payload}")
}

/// A fonte e o endereço.
pub fn decode(id: &str) -> AppResult<(&str, &str)> {
    id.split_once(':').filter(|(source, _)| digits(source)).ok_or_else(|| AppError::user("source_data", "Esta obra veio de outra instalação do Prancha."))
}

/// O identificador vale em qualquer aparelho e é mesmo desta fonte.
pub fn is_portable(source_id: &str, remote_id: &str) -> bool {
    decode(remote_id).is_ok_and(|(source, address)| source == source_id && !address.is_empty())
}

/// Um número do banco do Suwayomi, como o PC guardava até a 0.15.
pub fn is_local_number(remote_id: &str) -> bool {
    digits(remote_id)
}

/// A capa que o Android guarda, com o endereço da imagem no site.
pub fn cover_address(cover: &str) -> Option<&str> {
    decode(cover).ok().and_then(|(_, payload)| payload.strip_prefix("capa ")).filter(|url| url.starts_with("https://") || url.starts_with("http://"))
}

/// A capa que qualquer aparelho consegue abrir: o endereço da imagem, sozinho ou com a fonte do Mihon na frente.
pub fn is_portable_cover(cover: &str) -> bool {
    cover.starts_with("https://") || cover.starts_with("http://") || cover_address(cover).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_carry_the_source_in_front() {
        let id = encode("9124545289113350724", "/manga/a:b?c=1");
        assert_eq!(decode(&id).unwrap(), ("9124545289113350724", "/manga/a:b?c=1"));
        assert_eq!(decode("7").unwrap_err().code(), "source_data");
        assert_eq!(decode("abc:/x").unwrap_err().code(), "source_data", "id de outra fonte");
        assert!(is_portable("9124545289113350724", &id));
        assert!(!is_portable("1", &id), "de outra fonte");
        assert!(!is_portable("45", "45") && is_local_number("45") && !is_local_number(&id));
    }
}
