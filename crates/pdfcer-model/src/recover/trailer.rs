//! Trailer recovery: the last `trailer` keyword, else a recovered
//! cross-reference stream's dictionary, else one synthesized from a scanned
//! catalog (module docs of [`super`]).

use std::collections::HashMap;

use super::{
    Confirmed, RecoverError, TrailerSource, dict_of, find_bytes, is_catalog, is_object_stream,
};
use crate::lexer::{is_delimiter, is_regular, is_whitespace};
use crate::object::{Dict, Name, ObjId, Object};
use crate::objstm::ObjectStream;
use crate::parser::Parser;

/// Recover the trailer dictionary and record where it came from.
///
/// Priority: the last `trailer` keyword → a recovered cross-reference
/// stream's own dictionary → synthesis from a scanned `/Type /Catalog`.
/// The result is normalized to the trailer-semantic keys only.
///
/// # Errors
///
/// [`RecoverError::NoCatalog`] if no `/Root`/`/Catalog` is reachable by any
/// route.
pub(super) fn recover_trailer(
    buf: &[u8],
    confirmed: &HashMap<u32, Confirmed>,
) -> Result<(Dict, TrailerSource), RecoverError> {
    // 1. The last `trailer` keyword's dictionary (classic files).
    if let Some(dict) = last_trailer_dict(buf)
        && dict.get(b"Root").and_then(Object::as_reference).is_some()
    {
        return Ok((normalize_trailer(&dict), TrailerSource::TrailerKeyword));
    }

    // 2. A recovered cross-reference stream's own dictionary carries the
    //    trailer keys (§7.5.8.1). Prefer one that actually has `/Root`.
    if let Some(dict) = xref_stream_trailer_dict(confirmed) {
        return Ok((normalize_trailer(dict), TrailerSource::XrefStreamDict));
    }

    // 3. Synthesize from a scanned catalog. `/ID`, `/Encrypt` and `/Info`
    //    come from any recovered xref-stream dictionary: §7.6 key derivation
    //    needs the first two (R39). An encrypted file's object streams are
    //    ciphertext, so its catalog is looked for at file level only.
    let mut trailer = Dict::new();
    if let Some(src) = any_xref_or_trailer_dict(buf, confirmed) {
        for key in [&b"ID"[..], b"Info", b"Encrypt"] {
            if let Some(v) = src.get(key) {
                trailer.insert(Name::from(key), v.clone());
            }
        }
    }
    if let Some(root) = find_catalog_ref(buf, confirmed, !trailer.contains_key(b"Encrypt")) {
        trailer.insert(Name::from(b"Root"), Object::Reference(root));
        return Ok((trailer, TrailerSource::SynthesizedFromCatalog));
    }

    Err(RecoverError::NoCatalog)
}

/// Copy a source dictionary down to just the trailer-semantic keys
/// (`/Root`, `/Size`, `/Info`, `/Encrypt`, `/ID`), dropping the physical
/// cross-reference-stream keys (`/Type`, `/W`, `/Index`, `/Filter`,
/// `/DecodeParms`, `/Length`, `/Prev`, `/XRefStm`).
///
/// A recovered file's base cross-reference was invalid, so §5.6's
/// "never normalize" does not bind it — emitting a clean trailer is the
/// correct, honest output (decision 013 §3.3.4).
fn normalize_trailer(src: &Dict) -> Dict {
    let mut out = Dict::new();
    for key in [&b"Root"[..], b"Size", b"Info", b"Encrypt", b"ID"] {
        if let Some(v) = src.get(key) {
            out.insert(Name::from(key), v.clone());
        }
    }
    out
}

/// Find the last `trailer` keyword at a token boundary and parse the
/// dictionary that follows it.
fn last_trailer_dict(buf: &[u8]) -> Option<Dict> {
    const KW: &[u8] = b"trailer";
    let mut found = None;
    let mut from = 0usize;
    while let Some(p) = find_bytes(buf, from, KW) {
        from = p + KW.len();
        let before_ok = p == 0
            || buf
                .get(p - 1)
                .is_some_and(|&b| is_whitespace(b) || is_delimiter(b));
        let after_ok = !buf.get(p + KW.len()).is_some_and(|&b| is_regular(b));
        if before_ok && after_ok {
            found = Some(p + KW.len());
        }
    }
    match Parser::at(buf, found?).parse_object() {
        Ok(Object::Dict(d)) => Some(d),
        _ => None,
    }
}

/// A recovered cross-reference **stream** object's own dictionary, if one
/// carries `/Root` — the trailer for a pure xref-stream file whose stream
/// data was unreadable but whose Table 17 dictionary parsed.
fn xref_stream_trailer_dict(confirmed: &HashMap<u32, Confirmed>) -> Option<&Dict> {
    // Deterministic: highest object number wins (the newest xref stream).
    let mut candidates: Vec<&Confirmed> = confirmed
        .values()
        .filter(|c| {
            dict_of(&c.value).is_some_and(|d| {
                d.get(b"Type").and_then(Object::as_name).map(Name::as_bytes) == Some(b"XRef")
                    && d.get(b"Root").and_then(Object::as_reference).is_some()
            })
        })
        .collect();
    candidates.sort_by_key(|c| c.id.num);
    candidates.last().and_then(|c| dict_of(&c.value))
}

/// Any recovered cross-reference-stream (or the parsed trailer) dictionary,
/// as a donor for `/ID`/`/Info`/`/Encrypt` during synthesis.
fn any_xref_or_trailer_dict<'a>(
    buf: &'a [u8],
    confirmed: &'a HashMap<u32, Confirmed>,
) -> Option<Dict> {
    if let Some(d) = confirmed.values().find_map(|c| {
        dict_of(&c.value).filter(|d| {
            d.get(b"Type").and_then(Object::as_name).map(Name::as_bytes) == Some(b"XRef")
        })
    }) {
        return Some(d.clone());
    }
    last_trailer_dict(buf)
}

/// Find a document catalog: a scanned file-level object, else (when
/// `compressed`) a member of a recovered object stream.
fn find_catalog_ref(
    buf: &[u8],
    confirmed: &HashMap<u32, Confirmed>,
    compressed: bool,
) -> Option<ObjId> {
    // File-level: highest object number wins (deterministic).
    let mut file_level: Vec<&Confirmed> = confirmed
        .values()
        .filter(|c| is_catalog(&c.value))
        .collect();
    file_level.sort_by_key(|c| c.id.num);
    if let Some(c) = file_level.last() {
        return Some(c.id);
    }
    if !compressed {
        return None;
    }

    // Compressed: scan object-stream members (§7.5.7 permits the catalog in
    // an object stream except in linearized files).
    let mut containers: Vec<&Confirmed> = confirmed
        .values()
        .filter(|c| is_object_stream(&c.value))
        .collect();
    containers.sort_by_key(|c| c.id.num);
    for container in containers {
        let Object::Stream(stream) = &container.value else {
            continue;
        };
        let Some(raw) = stream.data_span.slice(buf) else {
            continue;
        };
        let Ok(objstm) = ObjectStream::parse(&stream.dict, raw) else {
            continue;
        };
        for index in 0..objstm.len() {
            if let Ok((num, value)) = objstm.object_at(index)
                && is_catalog(&value)
            {
                // Compressed objects are generation 0 (§7.5.7).
                return Some(ObjId::new(num, 0));
            }
        }
    }
    None
}
