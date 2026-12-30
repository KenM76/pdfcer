//! Applying the file key to a loaded document's objects, stream by stream,
//! through the crypt-filter routing of ISO 32000-1 §7.6.5.

use super::*;
use crate::crypto::crypt_filter::{self, Route};
use crate::crypto::{Cipher, EncryptionConfig, FileKey, apply};

impl Document {
    /// Decrypt every file-level object in place and return the streams left
    /// encrypted, sorted.
    ///
    /// `key` is `None` for a keyless open: then only streams routed to
    /// `/Identity` are readable and every other stream is marked locked
    /// ([`crypt_filter::mark_locked`]). Strings are decrypted only under a key;
    /// a keyless open has `/StrF` `/Identity`.
    pub(super) fn apply_key(
        buf: &mut [u8],
        objects: &mut HashMap<ObjId, IndirectObject>,
        config: &EncryptionConfig,
        key: Option<&FileKey>,
        encrypt_dict_id: Option<u32>,
    ) -> Vec<ObjId> {
        let mut referenced = HashSet::new();
        if config.embedded_file_cipher != config.stream_cipher {
            for io in objects.values() {
                crypt_filter::embedded_file_refs(&io.value, &mut referenced);
            }
        }
        let mut locked = Vec::new();
        // Order does not matter: each object's key depends only on its own
        // identity (Algorithm 1).
        for (id, obj) in objects.iter_mut() {
            match apply::skip(obj, encrypt_dict_id, config.encrypt_metadata) {
                // §7.4.10: `/Crypt` only routes; the decoder never sees it.
                Some(apply::Skip::IdentityCryptFilter) => {
                    if let Object::Stream(stream) = &mut obj.value {
                        crypt_filter::strip_crypt(&mut stream.dict);
                    }
                    continue;
                }
                Some(_) => continue,
                None => {}
            }
            if let Object::Stream(stream) = &mut obj.value {
                let route = route(*id, &stream.dict, config, &referenced);
                if !decrypt_stream(buf, *id, stream, route, config, key) {
                    locked.push(*id);
                }
            }
            if let Some(key) = key.filter(|k| k.strings_encrypted()) {
                apply::decrypt_strings(&mut obj.value, *id, key);
            }
        }
        locked.sort_unstable();
        locked
    }

    /// Route the embedded file streams only an object stream refers to.
    ///
    /// Phase 1 sees only file-level filespecs; a filespec inside an object
    /// stream is parsed after decryption, so an untyped embedded file it
    /// names was routed to `/StmF`. When `/StmF` is `/Identity` its bytes are
    /// untouched and are routed to `/EFF` here. When both are real ciphers
    /// the stream was already decrypted under `/StmF`; the `/Type
    /// /EmbeddedFile` entry Table 45 provides avoids that case.
    pub(super) fn route_late_embedded(
        buf: &mut [u8],
        compressed: &[(u32, u32, u32)],
        objects: &mut HashMap<ObjId, IndirectObject>,
        encryption: Option<&mut DocumentEncryption>,
    ) {
        let Some(enc) = encryption else { return };
        let config = &enc.config;
        if config.embedded_file_cipher == config.stream_cipher
            || config.stream_cipher != Cipher::None
            || compressed.is_empty()
        {
            return;
        }
        let inner: HashSet<u32> = compressed.iter().map(|c| c.0).collect();
        let (mut early, mut late) = (HashSet::new(), HashSet::new());
        for io in objects.values() {
            let set = if inner.contains(&io.id.num) {
                &mut late
            } else {
                &mut early
            };
            crypt_filter::embedded_file_refs(&io.value, set);
        }
        for id in late.difference(&early) {
            let Some(Object::Stream(stream)) = objects.get_mut(id).map(|io| &mut io.value) else {
                continue;
            };
            let untyped_plain = !crypt_filter::is_embedded_file(*id, &stream.dict, &early)
                && crypt_filter::explicit_crypt_name(&stream.dict).is_none()
                && !stream.dict.contains_key(b"F");
            let route = Route::Decrypt(config.embedded_file_cipher);
            if untyped_plain && !decrypt_stream(buf, *id, stream, route, config, enc.key.as_ref()) {
                enc.locked.push(*id);
            }
        }
        enc.locked.sort_unstable();
    }
}

/// Which crypt filter governs stream `id` (§7.6.5).
fn route(id: ObjId, dict: &Dict, config: &EncryptionConfig, referenced: &HashSet<ObjId>) -> Route {
    if let Some(name) = crypt_filter::explicit_crypt_name(dict) {
        return match config.crypt_filters.get(&name) {
            Some(Cipher::None) => Route::Clear,
            Some(cipher) => Route::Decrypt(cipher),
            None => Route::Locked(name),
        };
    }
    let cipher = if crypt_filter::is_embedded_file(id, dict, referenced) {
        config.embedded_file_cipher
    } else {
        config.stream_cipher
    };
    if cipher == Cipher::None {
        Route::Clear
    } else {
        Route::Decrypt(cipher)
    }
}

/// Apply `route` to one stream; `false` when its bytes stay encrypted.
fn decrypt_stream(
    buf: &mut [u8],
    id: ObjId,
    stream: &mut crate::object::Stream,
    route: Route,
    config: &EncryptionConfig,
    key: Option<&FileKey>,
) -> bool {
    let explicit = crypt_filter::explicit_crypt_name(&stream.dict).is_some();
    let (cipher, key) = match (route, key) {
        (Route::Clear, _) => {
            if explicit {
                crypt_filter::strip_crypt(&mut stream.dict);
            }
            return true;
        }
        (Route::Locked(_), _) => return false,
        (Route::Decrypt(_), None) => {
            if !explicit {
                let name = config
                    .crypt_filters
                    .eff_name
                    .as_deref()
                    .unwrap_or(b"Locked");
                crypt_filter::mark_locked(&mut stream.dict, name);
            }
            return false;
        }
        (Route::Decrypt(cipher), Some(key)) => (cipher, key),
    };
    let span = stream.data_span;
    let end = span.start.saturating_add(span.len);
    // `data_span` comes from an untrusted `/Length`; a span that does not
    // fit is left alone and fails to decode later, about this object.
    let Some(cipher_text) = buf.get(span.start..end) else {
        return true;
    };
    let plain = key.decrypt_stream_as(cipher, id, cipher_text);
    // AES plaintext is shorter than its ciphertext (IV plus padding), so it
    // fits at `span.start` and only the span shrinks; every reader slices
    // `data_span`, never the dictionary's `/Length`. Longer is impossible
    // for every implemented cipher.
    if plain.len() <= span.len
        && let Some(slot) = buf.get_mut(span.start..span.start + plain.len())
    {
        slot.copy_from_slice(&plain);
        stream.data_span.len = plain.len();
    }
    if explicit {
        crypt_filter::strip_crypt(&mut stream.dict);
    }
    true
}
