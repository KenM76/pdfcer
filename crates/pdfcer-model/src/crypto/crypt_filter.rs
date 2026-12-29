//! Crypt-filter routing: which cipher governs a given stream (ISO 32000-1
//! §7.6.5, Table 20 `/StmF` `/StrF` `/EFF`; §7.4.10 the `/Crypt` filter).
//!
//! §7.6.5 routes each stream through one of three levels: a stream whose
//! `/Filter` begins with `/Crypt` uses the crypt filter its `/DecodeParms`
//! `/Name` names (default `/Identity`, Table 14); an embedded file stream with
//! no such filter uses `/EFF` (default `/StmF`); every other stream uses
//! `/StmF`. `/RF` related files "shall use the same crypt filter as the
//! embedded file" (§7.11.4.2).

use std::collections::HashSet;

use crate::crypto::standard::{Cipher, EncryptionUnsupported};
use crate::object::{Dict, Name, ObjId, Object};

/// A stream's bytes are still encrypted under a crypt filter this open could
/// not apply, so they cannot be read.
///
/// Raised instead of handing out ciphertext as content. The usual cause is a
/// document whose pages are in the clear (`/StmF` and `/StrF` `/Identity`)
/// but whose embedded files are encrypted (`/EFF`, ISO 32000-1 §7.6.5),
/// opened without its password: §7.6.5 requires a reader to "treat any
/// attempt to access a stream for which authorization has failed as an
/// error". Re-open the document with its password to read the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "object {id} is encrypted and this open has no key for it; open the document with its password to read it"
)]
#[non_exhaustive]
pub struct StreamLocked {
    /// The locked stream object.
    pub id: ObjId,
}

impl StreamLocked {
    /// The refusal for stream `id`.
    #[must_use]
    pub const fn new(id: ObjId) -> Self {
        Self { id }
    }
}

/// Refuse to read stream `id` when its `/Filter` still begins with a `/Crypt`
/// filter naming a real crypt filter.
///
/// Load decrypts every stream it holds a key for and drops the `/Crypt`
/// entry from the in-memory dictionary as it does, and marks every stream it
/// could not decrypt with one. So a remaining non-`/Identity` `/Crypt` filter
/// means "these bytes are ciphertext". Call it before decoding bytes that a
/// caller will hand on as content.
///
/// # Errors
///
/// [`StreamLocked`] when the stream is locked.
pub fn check_unlocked(id: ObjId, dict: &Dict) -> Result<(), StreamLocked> {
    match explicit_crypt_name(dict) {
        Some(name) if name != b"Identity" => Err(StreamLocked::new(id)),
        _ => Ok(()),
    }
}

/// The crypt filter a stream names for itself: `Some(name)` when its
/// `/Filter` begins with `/Crypt` (§7.4.10 requires it first), with `/Name`
/// defaulting to `Identity` (Table 14). `None` when it has no `/Crypt` filter.
pub(crate) fn explicit_crypt_name(dict: &Dict) -> Option<Vec<u8>> {
    let is_crypt = |o: &Object| matches!(o, Object::Name(n) if n.as_bytes() == b"Crypt");
    let first_is_crypt = match dict.get(b"Filter") {
        Some(o @ Object::Name(_)) => is_crypt(o),
        Some(Object::Array(items)) => items.first().is_some_and(is_crypt),
        _ => false,
    };
    if !first_is_crypt {
        return None;
    }
    let parms = match dict.get(b"DecodeParms") {
        Some(Object::Dict(d)) => Some(d),
        Some(Object::Array(items)) => match items.first() {
            Some(Object::Dict(d)) => Some(d),
            _ => None,
        },
        _ => None,
    };
    Some(match parms.and_then(|d| d.get(b"Name")) {
        Some(Object::Name(n)) => n.as_bytes().to_vec(),
        _ => b"Identity".to_vec(),
    })
}

/// Resolve the crypt filter `name` against `/CF` to a cipher.
///
/// `/Identity` is [`Cipher::None`]; `/CFM` defaults to `/None` (Table 25).
pub(crate) fn resolve_filter(
    name: &[u8],
    cf: &Dict,
    resolve: &dyn Fn(ObjId) -> Option<Object>,
) -> Result<Cipher, EncryptionUnsupported> {
    if name == b"Identity" {
        return Ok(Cipher::None);
    }
    let entry = match cf.get(name) {
        Some(Object::Reference(id)) => resolve(*id),
        Some(other) => Some(other.clone()),
        None => None,
    };
    let Some(Object::Dict(fd)) = entry else {
        // N10: the standard is silent on a name absent from /CF. Treating it
        // as Identity would hand ciphertext to the content parser, so refuse.
        return Err(EncryptionUnsupported::Malformed(
            "/StmF, /StrF or /EFF names a crypt filter absent from /CF",
        ));
    };
    match fd.get(b"CFM") {
        Some(Object::Name(n)) => match n.as_bytes() {
            b"None" => Ok(Cipher::None),
            b"V2" => Ok(Cipher::Rc4),
            b"AESV2" => Ok(Cipher::Aes128),
            b"AESV3" => Ok(Cipher::Aes256),
            other => Err(EncryptionUnsupported::UnknownCfm(
                String::from_utf8_lossy(other).into_owned(),
            )),
        },
        _ => Ok(Cipher::None),
    }
}

/// Whether `cipher` is legal under the handler's `/V`: version 4 takes V2 or
/// AESV2, version 5 takes AESV3 (Adobe supplement §3.5.2). `/Identity` is
/// legal at both.
pub(crate) const fn fits_version(cipher: Cipher, is_r5: bool) -> bool {
    match cipher {
        Cipher::None => true,
        Cipher::Rc4 | Cipher::Aes128 => !is_r5,
        Cipher::Aes256 => is_r5,
    }
}

/// The crypt filters a document's `/CF` defines, beyond the three defaults.
///
/// A per-stream `/Crypt` filter may name any of them. Entries that do not
/// resolve, or do not fit `/V`, are left out rather than refusing the
/// document: a stream naming one stays locked ([`StreamLocked`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CryptFilters {
    /// The `/EFF` name, when it names a real filter. Marks a locked embedded
    /// file that has no `/Crypt` filter of its own.
    pub(crate) eff_name: Option<Vec<u8>>,
    /// `/CF` entries that resolved, by name.
    pub(crate) named: Vec<(Vec<u8>, Cipher)>,
}

impl CryptFilters {
    /// Read every usable `/CF` entry.
    pub(crate) fn read(
        cf: &Dict,
        eff_name: Option<Vec<u8>>,
        resolve: &dyn Fn(ObjId) -> Option<Object>,
        is_r5: bool,
    ) -> Self {
        let named = cf
            .iter()
            .filter_map(|(name, _)| {
                let cipher = resolve_filter(name.as_bytes(), cf, resolve).ok()?;
                fits_version(cipher, is_r5).then(|| (name.as_bytes().to_vec(), cipher))
            })
            .collect();
        Self { eff_name, named }
    }

    /// The cipher `name` resolves to; `None` when `/CF` has no usable entry.
    pub(crate) fn get(&self, name: &[u8]) -> Option<Cipher> {
        if name == b"Identity" {
            return Some(Cipher::None);
        }
        self.named.iter().find(|(n, _)| n == name).map(|(_, c)| *c)
    }
}

/// How load treats one stream's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    /// Decrypt with this cipher (never [`Cipher::None`]).
    Decrypt(Cipher),
    /// Leave the bytes as they are: the governing filter is `/Identity`.
    Clear,
    /// The bytes are encrypted under the named filter and cannot be
    /// decrypted by this open.
    Locked(Vec<u8>),
}

/// Whether a stream is an embedded file stream (Table 45 `/Type
/// /EmbeddedFile`, optional) or is referenced from an `/EF` or `/RF` entry.
pub(crate) fn is_embedded_file(id: ObjId, dict: &Dict, referenced: &HashSet<ObjId>) -> bool {
    referenced.contains(&id)
        || matches!(dict.get(b"Type"), Some(Object::Name(n)) if n.as_bytes() == b"EmbeddedFile")
}

/// Collect every object an `/EF` or `/RF` entry anywhere in `value` points at.
pub(crate) fn embedded_file_refs(value: &Object, out: &mut HashSet<ObjId>) {
    fn refs(value: &Object, out: &mut HashSet<ObjId>) {
        match value {
            Object::Reference(id) => {
                out.insert(*id);
            }
            Object::Array(items) => items.iter().for_each(|o| refs(o, out)),
            Object::Dict(d) => d.iter().for_each(|(_, o)| refs(o, out)),
            _ => {}
        }
    }
    let dict = match value {
        Object::Dict(d) => d,
        Object::Stream(s) => &s.dict,
        Object::Array(items) => {
            items.iter().for_each(|o| embedded_file_refs(o, out));
            return;
        }
        _ => return,
    };
    for (key, entry) in dict.iter() {
        if matches!(key.as_bytes(), b"EF" | b"RF") {
            refs(entry, out);
        } else {
            embedded_file_refs(entry, out);
        }
    }
}

/// Record on `dict` that its bytes are encrypted under crypt filter `name`:
/// a `/Crypt` filter is prepended (§7.4.10), with its `/DecodeParms` entry.
///
/// This is the same statement `/EFF` makes for the stream implicitly, made
/// explicit so that every decoder refuses the bytes rather than decoding
/// ciphertext. Load does it when it cannot decrypt the stream, and a save
/// never writes that stream again. A keyless save uses it with `/Identity`
/// to write a new embedded file `/EFF` must not claim (§7.6.5).
pub(crate) fn mark_locked(dict: &mut Dict, name: &[u8]) {
    let crypt = Object::Name(Name::from(b"Crypt".as_slice()));
    let mut parms = Dict::new();
    parms.insert(
        Name::from(b"Name".as_slice()),
        Object::Name(Name::from(name)),
    );
    let (filters, old_parms) = match (dict.remove(b"Filter"), dict.remove(b"DecodeParms")) {
        (Some(Object::Array(items)), p) => (items, p),
        (Some(single), p) => (vec![single], p),
        (None, p) => (Vec::new(), p),
    };
    let mut parm_list = match old_parms {
        Some(Object::Array(items)) => items,
        Some(single) => vec![single],
        None => Vec::new(),
    };
    parm_list.resize(filters.len(), Object::Null);
    parm_list.insert(0, Object::Dict(parms));
    let mut new_filters = vec![crypt];
    new_filters.extend(filters);
    dict.insert(Name::from(b"Filter".as_slice()), Object::Array(new_filters));
    dict.insert(
        Name::from(b"DecodeParms".as_slice()),
        Object::Array(parm_list),
    );
}

/// Drop a leading `/Crypt` filter and its `/DecodeParms` entry from `dict`,
/// once load has decrypted the bytes it governed.
pub(crate) fn strip_crypt(dict: &mut Dict) {
    let filters = match dict.remove(b"Filter") {
        Some(Object::Array(mut items)) if !items.is_empty() => {
            items.remove(0);
            items
        }
        _ => Vec::new(),
    };
    let parms = match dict.remove(b"DecodeParms") {
        Some(Object::Array(mut items)) if !items.is_empty() => {
            items.remove(0);
            items
        }
        _ => Vec::new(),
    };
    match filters.len() {
        0 => {}
        1 => {
            let mut filters = filters;
            let mut parms = parms;
            dict.insert(Name::from(b"Filter".as_slice()), filters.remove(0));
            if let Some(p) = parms
                .drain(..)
                .next()
                .filter(|p| !matches!(p, Object::Null))
            {
                dict.insert(Name::from(b"DecodeParms".as_slice()), p);
            }
        }
        _ => {
            dict.insert(Name::from(b"Filter".as_slice()), Object::Array(filters));
            if parms.iter().any(|p| !matches!(p, Object::Null)) {
                dict.insert(Name::from(b"DecodeParms".as_slice()), Object::Array(parms));
            }
        }
    }
}

/// The three default ciphers (Table 20 `/StmF`, `/StrF`, `/EFF`) and the
/// named filters a per-stream `/Crypt` may pick.
pub(crate) struct Routing {
    pub(crate) stream: Cipher,
    pub(crate) string: Cipher,
    pub(crate) embedded_file: Cipher,
    pub(crate) filters: CryptFilters,
}

/// Read the crypt-filter routing of an encryption dictionary.
///
/// At `/V` < 4 there are no crypt filters and everything is RC4. Otherwise
/// `/StmF` and `/StrF` default to `/Identity` and `/EFF` to `/StmF`
/// (Table 20); `/V` 4 with no `/CF` resolves every name to `/Identity`.
///
/// # Errors
///
/// [`EncryptionUnsupported`] when a default names a filter absent from
/// `/CF`, a `/CFM` is unknown, or a `/CFM` does not fit `/V`.
pub(crate) fn read_routing(
    version: i64,
    get: &dyn Fn(&[u8]) -> Option<Object>,
    resolve: &dyn Fn(ObjId) -> Option<Object>,
    is_r5: bool,
) -> Result<Routing, EncryptionUnsupported> {
    if version < 4 {
        return Ok(Routing {
            stream: Cipher::Rc4,
            string: Cipher::Rc4,
            embedded_file: Cipher::Rc4,
            filters: CryptFilters::default(),
        });
    }
    let cf = match get(b"CF") {
        Some(Object::Dict(d)) => d,
        _ => Dict::new(),
    };
    let name_of = |which: &[u8]| match get(which) {
        Some(Object::Name(n)) => Some(n.as_bytes().to_vec()),
        _ => None,
    };
    let stm_name = name_of(b"StmF").unwrap_or_else(|| b"Identity".to_vec());
    let str_name = name_of(b"StrF").unwrap_or_else(|| b"Identity".to_vec());
    let eff_name = name_of(b"EFF").unwrap_or_else(|| stm_name.clone());
    let stream = resolve_filter(&stm_name, &cf, resolve)?;
    let string = resolve_filter(&str_name, &cf, resolve)?;
    let embedded_file = resolve_filter(&eff_name, &cf, resolve)?;
    // Adobe supplement §3.5.2: a /CFM that does not fit /V would run the
    // wrong key length through the cipher and decrypt nothing, silently.
    if ![stream, string, embedded_file]
        .into_iter()
        .all(|c| fits_version(c, is_r5))
    {
        return Err(EncryptionUnsupported::Malformed(
            "/CFM does not match /V: version 4 takes V2 or AESV2, version 5 takes AESV3",
        ));
    }
    let eff_name = (embedded_file != Cipher::None).then_some(eff_name);
    let filters = CryptFilters::read(&cf, eff_name, resolve, is_r5);
    Ok(Routing {
        stream,
        string,
        embedded_file,
        filters,
    })
}
