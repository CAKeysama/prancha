//! Os arquivos de um repositório do Mihon, lidos como o Mihon e o Suwayomi leem.
//!
//! Desde 2026 o Mihon chama o repositório de "loja de extensões" (extension store). Três documentos existem:
//! - a loja (`index.pb`): protobuf, em geral comprimido em gzip, ou o mesmo conteúdo em JSON (`index.json` do Keiyoushi).
//!   Traz nome, chave e a lista de extensões, ou o endereço da lista em outro arquivo (`extensionListUrl`);
//! - a lista em arquivo separado: só as extensões;
//! - o `repo.json` legado: `meta` com nome e chave, e `index_v2` com o endereço da loja nova.
//!
//! Referências: mihonapp/mihon `data/src/main/java/mihon/data/extension/service/ExtensionStoreService.kt` e
//! `model/NetworkExtensionStore.kt` (commit e432937); Suwayomi-Server v2.4.2366 `ExtensionStoreService.kt` e
//! `github/NetworkExtensionStore.kt`, que acrescenta o `jarUrl` no campo 501.
//!
//! O protobuf é lido à mão: são poucos campos, e uma biblioteca inteira só para isto seria mais código de terceiros
//! rodando sobre um arquivo da internet. Campos desconhecidos são pulados, como em qualquer leitor de protobuf.

use std::io::Read;

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Depois de descomprimido, passa do limite.
    TooLarge,
    Invalid(String),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::TooLarge => f.write_str("o conteúdo descomprimido passa do limite"),
            DecodeError::Invalid(why) => f.write_str(why),
        }
    }
}

fn invalid(why: impl Into<String>) -> DecodeError {
    DecodeError::Invalid(why.into())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Document {
    Legacy(Legacy),
    Store(Store),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Legacy {
    pub name: String,
    pub website: Option<String>,
    pub fingerprint: String,
    pub index_v2: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    pub name: String,
    pub website: Option<String>,
    pub signing_key: String,
    /// `None` quando a lista fica em `extension_list_url`.
    pub extensions: Option<Vec<Extension>>,
    pub extension_list_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    Unspecified,
    Safe,
    Mixed,
    Nsfw,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Extension {
    pub name: String,
    pub package_name: String,
    pub version_name: String,
    pub warning: Warning,
    pub apk_url: String,
    /// Pacote para o Suwayomi. Sem ele, o Suwayomi converte o `.apk`.
    pub jar_url: Option<String>,
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub language: String,
}

// ---------------------------------------------------------------------------
// Entrada: gzip, JSON ou protobuf, como o `ExtensionStoreService` do Mihon decide
// ---------------------------------------------------------------------------

/// Descomprime se começar com a assinatura do gzip. O limite vale para os bytes já descomprimidos.
fn inflate(bytes: &[u8], max: u64) -> Result<std::borrow::Cow<'_, [u8]>, DecodeError> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return if bytes.len() as u64 > max { Err(DecodeError::TooLarge) } else { Ok(bytes.into()) };
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes).take(max + 1).read_to_end(&mut out).map_err(|e| invalid(format!("o gzip está corrompido ({e})")))?;
    if out.len() as u64 > max {
        return Err(DecodeError::TooLarge);
    }
    Ok(out.into())
}

fn first_byte(bytes: &[u8]) -> Option<u8> {
    bytes.iter().copied().find(|b| !b.is_ascii_whitespace())
}

/// A loja, ou o `repo.json` legado.
pub fn decode_document(bytes: &[u8], max: u64) -> Result<Document, DecodeError> {
    let bytes = inflate(bytes, max)?;
    match first_byte(&bytes) {
        Some(b'{') => {
            let value: Value = serde_json::from_slice(&bytes).map_err(|e| invalid(format!("o JSON não é válido ({e})")))?;
            if value.get("meta").is_some() { legacy_from_json(value).map(Document::Legacy) } else { store_from_json(value).map(Document::Store) }
        }
        Some(b'[') => Err(invalid("é a lista antiga (index.min.json), sem a chave do repositório")),
        Some(_) => store_from_pb(&bytes).map(Document::Store),
        None => Err(invalid("o arquivo está vazio")),
    }
}

/// A lista guardada em `extensionListUrl`.
pub fn decode_list(bytes: &[u8], max: u64) -> Result<Vec<Extension>, DecodeError> {
    let bytes = inflate(bytes, max)?;
    match first_byte(&bytes) {
        Some(b'{') => {
            let value: Value = serde_json::from_slice(&bytes).map_err(|e| invalid(format!("o JSON não é válido ({e})")))?;
            // A lista separada vem sozinha (`{"extensions": [...]}`) ou dentro de uma loja inteira (`extensionList`).
            extensions_from_json(&value)
                .or_else(|| value.get("extensionList").and_then(extensions_from_json))
                .ok_or_else(|| invalid("falta a lista `extensions`"))
        }
        Some(_) => list_from_pb(&bytes),
        None => Err(invalid("o arquivo está vazio")),
    }
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyJson {
    #[serde(rename = "index_v2", default)]
    index_v2: Option<String>,
    meta: LegacyMeta,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyMeta {
    name: String,
    #[serde(default)]
    website: Option<String>,
    signing_key_fingerprint: String,
}

fn legacy_from_json(value: Value) -> Result<Legacy, DecodeError> {
    let legacy: LegacyJson = serde_json::from_value(value).map_err(|e| invalid(format!("o repo.json está incompleto ({e})")))?;
    Ok(Legacy { name: legacy.meta.name, website: legacy.meta.website, fingerprint: legacy.meta.signing_key_fingerprint, index_v2: legacy.index_v2 })
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn store_from_json(value: Value) -> Result<Store, DecodeError> {
    let name = text(&value["name"]).ok_or_else(|| invalid("a loja não tem nome"))?;
    let signing_key = text(&value["signingKey"]).ok_or_else(|| invalid("a loja não tem a chave de assinatura"))?;
    let extensions = value.get("extensionList").map(|list| extensions_from_json(list).ok_or_else(|| invalid("a lista de extensões não é válida"))).transpose()?;
    let extension_list_url = text(&value["extensionListUrl"]);
    if extensions.is_none() && extension_list_url.is_none() {
        return Err(invalid("a loja não traz extensões nem o endereço da lista"));
    }
    Ok(Store { name, website: text(&value["contact"]["website"]), signing_key, extensions, extension_list_url })
}

/// Uma lista com `extensions`. Um item estranho fica de fora sem derrubar os outros.
fn extensions_from_json(list: &Value) -> Option<Vec<Extension>> {
    Some(list.get("extensions")?.as_array()?.iter().filter_map(extension_from_json).collect())
}

/// O Mihon aceita o nome do enum (`SAFE`) e o do protobuf (`CONTENT_WARNING_SAFE`).
fn warning_from_name(name: &str) -> Warning {
    match name.strip_prefix("CONTENT_WARNING_").unwrap_or(name) {
        "SAFE" => Warning::Safe,
        "MIXED" => Warning::Mixed,
        "NSFW" => Warning::Nsfw,
        _ => Warning::Unspecified,
    }
}

pub fn extension_from_json(value: &Value) -> Option<Extension> {
    let resources = &value["resources"];
    let sources = value["sources"]
        .as_array()?
        .iter()
        .filter_map(|s| {
            // O id é um Long: o Keiyoushi publica como texto, outros como número.
            let id = s["id"].as_str().map(str::to_string).or_else(|| s["id"].as_i64().map(|n| n.to_string()))?;
            Some(Source { id, name: text(&s["name"])?, language: text(&s["language"])? })
        })
        .collect();
    Some(Extension {
        name: text(&value["name"])?,
        package_name: text(&value["packageName"])?,
        version_name: text(&value["versionName"])?,
        warning: value["contentWarning"].as_str().map_or(Warning::Unspecified, warning_from_name),
        apk_url: text(&resources["apkUrl"])?,
        jar_url: text(&resources["jarUrl"]),
        sources,
    })
}

// ---------------------------------------------------------------------------
// Protobuf (proto3), com os números de campo de `NetworkExtensionStore`
// ---------------------------------------------------------------------------

enum Wire<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

struct Fields<'a> {
    rest: &'a [u8],
}

fn fields(bytes: &[u8]) -> Fields<'_> {
    Fields { rest: bytes }
}

impl<'a> Fields<'a> {
    fn varint(&mut self) -> Result<u64, DecodeError> {
        let mut value = 0u64;
        for (at, byte) in self.rest.iter().enumerate().take(10) {
            value |= u64::from(byte & 0x7f) << (7 * at);
            if byte & 0x80 == 0 {
                self.rest = &self.rest[at + 1..];
                return Ok(value);
            }
        }
        Err(invalid("o protobuf tem um número cortado"))
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], DecodeError> {
        if length > self.rest.len() {
            return Err(invalid("o protobuf termina no meio de um campo"));
        }
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        Ok(taken)
    }

    fn next_field(&mut self) -> Option<Result<(u64, Wire<'a>), DecodeError>> {
        if self.rest.is_empty() {
            return None;
        }
        Some((|| {
            let key = self.varint()?;
            let wire = match key & 7 {
                0 => Wire::Varint(self.varint()?),
                1 => {
                    self.take(8)?;
                    Wire::Fixed
                }
                2 => {
                    let length = usize::try_from(self.varint()?).map_err(|_| invalid("o protobuf tem um tamanho impossível"))?;
                    Wire::Bytes(self.take(length)?)
                }
                5 => {
                    self.take(4)?;
                    Wire::Fixed
                }
                other => return Err(invalid(format!("o protobuf usa um tipo de campo desconhecido ({other})"))),
            };
            Ok((key >> 3, wire))
        })())
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u64, Wire<'a>), DecodeError>;

    fn next(&mut self) -> Option<Self::Item> {
        let item = self.next_field();
        if matches!(item, Some(Err(_))) {
            self.rest = &[];
        }
        item
    }
}

fn utf8(bytes: &[u8]) -> Result<String, DecodeError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| invalid("o protobuf tem texto que não é UTF-8"))
}

fn store_from_pb(bytes: &[u8]) -> Result<Store, DecodeError> {
    let (mut name, mut signing_key, mut website, mut extensions, mut extension_list_url) = (None, None, None, None, None);
    for field in fields(bytes) {
        match field? {
            (1, Wire::Bytes(b)) => name = Some(utf8(b)?),
            (3, Wire::Bytes(b)) => signing_key = Some(utf8(b)?),
            (4, Wire::Bytes(b)) => {
                for field in fields(b) {
                    if let (1, Wire::Bytes(b)) = field? {
                        website = Some(utf8(b)?);
                    }
                }
            }
            (101, Wire::Bytes(b)) => extensions = Some(list_from_pb(b)?),
            (102, Wire::Bytes(b)) => extension_list_url = Some(utf8(b)?),
            _ => {}
        }
    }
    let name = name.ok_or_else(|| invalid("a loja não tem nome"))?;
    let signing_key = signing_key.ok_or_else(|| invalid("a loja não tem a chave de assinatura"))?;
    if extensions.is_none() && extension_list_url.is_none() {
        return Err(invalid("a loja não traz extensões nem o endereço da lista"));
    }
    Ok(Store { name, website, signing_key, extensions, extension_list_url })
}

/// `ExtensionList`: o campo 1 repetido. Um item estranho fica de fora sem derrubar os outros; um arquivo quebrado, não.
fn list_from_pb(bytes: &[u8]) -> Result<Vec<Extension>, DecodeError> {
    let mut out = Vec::new();
    for field in fields(bytes) {
        if let (1, Wire::Bytes(b)) = field? {
            if let Ok(Some(extension)) = extension_from_pb(b) {
                out.push(extension);
            }
        }
    }
    Ok(out)
}

fn extension_from_pb(bytes: &[u8]) -> Result<Option<Extension>, DecodeError> {
    let (mut name, mut package_name, mut version_name, mut apk_url, mut jar_url) = (None, None, None, None, None);
    let mut warning = Warning::Unspecified;
    let mut sources = Vec::new();
    for field in fields(bytes) {
        match field? {
            (1, Wire::Bytes(b)) => name = Some(utf8(b)?),
            (2, Wire::Bytes(b)) => package_name = Some(utf8(b)?),
            (3, Wire::Bytes(b)) => {
                for field in fields(b) {
                    match field? {
                        (1, Wire::Bytes(b)) => apk_url = Some(utf8(b)?),
                        (501, Wire::Bytes(b)) => jar_url = Some(utf8(b)?),
                        _ => {}
                    }
                }
            }
            (6, Wire::Bytes(b)) => version_name = Some(utf8(b)?),
            (7, Wire::Varint(n)) => {
                warning = match n {
                    1 => Warning::Safe,
                    2 => Warning::Mixed,
                    3 => Warning::Nsfw,
                    _ => Warning::Unspecified,
                }
            }
            (8, Wire::Bytes(b)) => {
                let (mut id, mut source_name, mut language) = (None, None, None);
                for field in fields(b) {
                    match field? {
                        // int64: um id negativo chega como complemento de dois em 10 bytes.
                        (1, Wire::Varint(n)) => id = Some((n as i64).to_string()),
                        (2, Wire::Bytes(b)) => source_name = Some(utf8(b)?),
                        (3, Wire::Bytes(b)) => language = Some(utf8(b)?),
                        _ => {}
                    }
                }
                // proto3 não escreve o valor padrão: um id 0 vem sem o campo.
                if let (Some(name), Some(language)) = (source_name, language) {
                    sources.push(Source { id: id.unwrap_or_else(|| "0".into()), name, language });
                }
            }
            _ => {}
        }
    }
    let (Some(name), Some(package_name), Some(version_name), Some(apk_url)) = (name, package_name, version_name, apk_url) else { return Ok(None) };
    Ok(Some(Extension { name, package_name, version_name, warning, apk_url, jar_url, sources }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut value: u64, out: &mut Vec<u8>) {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    fn bytes(field: u64, value: &[u8], out: &mut Vec<u8>) {
        varint(field << 3 | 2, out);
        varint(value.len() as u64, out);
        out.extend_from_slice(value);
    }

    fn sample_extension(source_id: i64) -> Vec<u8> {
        let mut e = Vec::new();
        bytes(1, b"Astratoons", &mut e);
        bytes(2, b"eu.kanade.tachiyomi.extension.pt.astratoons", &mut e);
        let mut r = Vec::new();
        bytes(1, b"https://x/a.apk", &mut r);
        bytes(2, b"https://x/a.png", &mut r);
        bytes(501, b"https://x/a.jar", &mut r);
        bytes(3, &r, &mut e);
        bytes(6, b"1.6.3", &mut e);
        varint(7 << 3, &mut e);
        varint(1, &mut e);
        let mut s = Vec::new();
        varint(1 << 3, &mut s);
        varint(source_id as u64, &mut s);
        bytes(2, b"Astratoons", &mut s);
        bytes(3, b"pt-BR", &mut s);
        bytes(9, b"campo novo", &mut s);
        bytes(8, &s, &mut e);
        e
    }

    fn sample_store(extensions: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        bytes(1, b"Keiyoushi", &mut out);
        bytes(3, b"9add", &mut out);
        let mut contact = Vec::new();
        bytes(1, b"https://keiyoushi.github.io", &mut contact);
        bytes(4, &contact, &mut out);
        let mut list = Vec::new();
        for e in extensions {
            bytes(1, e, &mut list);
        }
        bytes(101, &list, &mut out);
        out
    }

    #[test]
    fn a_protobuf_store_is_read_with_the_suwayomi_jar() {
        let Document::Store(store) = decode_document(&sample_store(&[sample_extension(551_908_063_793_499_841), b"\x0a\x01x".to_vec()]), 1 << 20).unwrap() else { panic!() };
        assert_eq!((store.name.as_str(), store.signing_key.as_str(), store.website.as_deref()), ("Keiyoushi", "9add", Some("https://keiyoushi.github.io")));
        let extensions = store.extensions.unwrap();
        assert_eq!(extensions.len(), 1, "o item sem pacote e versão fica de fora");
        let e = &extensions[0];
        assert_eq!((e.version_name.as_str(), e.jar_url.as_deref(), e.warning), ("1.6.3", Some("https://x/a.jar"), Warning::Safe));
        assert_eq!(e.sources, [Source { id: "551908063793499841".into(), name: "Astratoons".into(), language: "pt-BR".into() }]);
    }

    #[test]
    fn negative_source_ids_keep_their_sign() {
        let Document::Store(store) = decode_document(&sample_store(&[sample_extension(-42)]), 1 << 20).unwrap() else { panic!() };
        assert_eq!(store.extensions.unwrap()[0].sources[0].id, "-42");
    }

    #[test]
    fn a_cut_protobuf_is_refused_instead_of_read_in_part() {
        let whole = sample_store(&[sample_extension(1), sample_extension(2)]);
        for cut in [whole.len() - 1, whole.len() / 2, 3] {
            assert!(matches!(decode_document(&whole[..cut], 1 << 20), Err(DecodeError::Invalid(_))), "{cut}");
        }
    }

    #[test]
    fn json_and_protobuf_agree() {
        let json = br#"{"name":"Keiyoushi","signingKey":"9add","contact":{"website":"https://keiyoushi.github.io"},"extensionList":{"extensions":[
            {"name":"Astratoons","packageName":"eu.kanade.tachiyomi.extension.pt.astratoons","resources":{"apkUrl":"https://x/a.apk","iconUrl":"https://x/a.png","jarUrl":"https://x/a.jar"},
             "extensionLib":"1.6","versionCode":"106003","versionName":"1.6.3","contentWarning":"CONTENT_WARNING_SAFE",
             "sources":[{"id":"551908063793499841","name":"Astratoons","language":"pt-BR","homeUrl":"https://astratoons.com"}]}]}}"#;
        assert_eq!(decode_document(json, 1 << 20).unwrap(), decode_document(&sample_store(&[sample_extension(551_908_063_793_499_841)]), 1 << 20).unwrap());
    }

    #[test]
    fn the_legacy_repo_json_points_to_the_store() {
        let legacy = br#"{"index_v2":"https://github.com/keiyoushi/extensions/raw/repo/index.pb","meta":{"name":"Keiyoushi","website":"https://keiyoushi.github.io","signingKeyFingerprint":"9add"}}"#;
        let Document::Legacy(legacy) = decode_document(legacy, 1 << 16).unwrap() else { panic!() };
        assert_eq!(legacy.index_v2.as_deref(), Some("https://github.com/keiyoushi/extensions/raw/repo/index.pb"));
        assert!(matches!(decode_document(b"[{\"pkg\":\"x\"}]", 1 << 16), Err(DecodeError::Invalid(_))));
    }

    #[test]
    fn the_limit_applies_after_unpacking() {
        let raw = sample_store(&[sample_extension(1)]);
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &raw).unwrap();
        let packed = encoder.finish().unwrap();
        assert!(decode_document(&packed, raw.len() as u64).is_ok());
        assert_eq!(decode_document(&packed, raw.len() as u64 - 1), Err(DecodeError::TooLarge));
        assert_eq!(decode_document(&raw, raw.len() as u64 - 1), Err(DecodeError::TooLarge));
        assert!(matches!(decode_document(&packed[..packed.len() / 2], 1 << 20), Err(DecodeError::Invalid(_))));
    }
}
