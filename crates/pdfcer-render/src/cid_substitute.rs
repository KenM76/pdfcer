//! Drawing a non-embedded composite font through Unicode (decision 012
//! FF2, decision 240).
//!
//! A substitute face's glyph IDs mean nothing for an arbitrary CID, so the
//! bridge is `code → CID` (the font's CMap, §9.7.5), `CID → Unicode`, then
//! `Unicode → GID` in the substitute. `CID → Unicode` comes from the
//! font's `ToUnicode` (§9.10.3) and, for a CID it leaves unmapped, from
//! the font's Adobe character collection (§9.10.2 third method,
//! `cid_collection`). It recovers the character, not the producer's glyph,
//! so the caller discloses the font as substituted. A font with neither
//! stays a hard skip (R64), and a CID with no mapping, or one the face
//! lacks, draws as `.notdef`; nothing is guessed from a GID.

use std::collections::HashMap;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::source::ObjectSource;
use pdfcer_model::view::DocumentView;
use pdfcer_text::text_extract::cmap::ToUnicodeCMap;

use crate::cid_cmap::CidCmap;
use crate::font::CidCollection;
use crate::font::coredata;
use crate::font::program::FontProgram;
use crate::text::CidToGid;

/// The largest CID a `/CIDToGIDMap`-shaped table can index: two bytes per
/// entry, so at most 128 KiB per font however large the `ToUnicode` is.
const MAX_CID: u32 = u16::MAX as u32;

/// Build the CID → GID table for `program`, a substitute face standing in
/// for the non-embedded composite font `font_dict` encoded by `cmap`, whose
/// descendant names `collection`.
///
/// `None` when no CID reaches a glyph of `program`: the caller keeps the
/// `CompositeNotEmbedded` skip.
pub(crate) fn cid_to_gid(
    doc: &DocumentView<'_>,
    font_dict: &Dict,
    cmap: &CidCmap,
    program: &FontProgram<'_>,
    collection: Option<CidCollection>,
) -> Option<CidToGid> {
    let by_char = char_index(program);
    let mut map: Vec<u8> = Vec::new();
    for (cid, ch) in to_unicode_pairs(doc, font_dict, cmap) {
        place(&mut map, cid, gid_for_char(program, &by_char, ch));
    }
    if let Some(table) = collection.and_then(crate::cid_collection::cid_to_unicode) {
        for (&cid, &ch) in table.iter() {
            if slot(&map, cid).is_none_or(|g| g == 0) {
                place(&mut map, cid, gid_for_char(program, &by_char, ch));
            }
        }
    }
    map.iter().any(|&b| b != 0).then_some(CidToGid::Stream(map))
}

/// `(CID, char)` for every code the font's `ToUnicode` maps to one
/// character; empty without a `ToUnicode` stream.
fn to_unicode_pairs(doc: &DocumentView<'_>, font_dict: &Dict, cmap: &CidCmap) -> Vec<(u32, char)> {
    let Some(Object::Stream(stream)) = font_dict.get(b"ToUnicode").map(|o| doc.resolve(o)) else {
        return Vec::new();
    };
    let Ok(bytes) = doc.decoded_stream(stream) else {
        return Vec::new();
    };
    let to_unicode = ToUnicodeCMap::parse(&bytes);
    let Ok(inverse) = to_unicode.partial_inverse() else {
        return Vec::new();
    };
    let width = to_unicode
        .codespace_widths()
        .first()
        .map_or(2, |&w| usize::from(w).clamp(1, 4));
    let pairs = inverse.unambiguous.iter().map(|(ch, code)| (*ch, *code));
    let shared = inverse
        .ambiguous
        .iter()
        .flat_map(|(ch, codes)| codes.iter().map(move |code| (*ch, *code)));
    pairs
        .chain(shared)
        .filter_map(|(ch, code)| Some((cid_of(cmap, code, width)?, ch)))
        .collect()
}

/// The GID stored for `cid`, `None` past the table's end.
fn slot(map: &[u8], cid: u32) -> Option<u16> {
    let at = usize::try_from(cid).ok()?.checked_mul(2)?;
    let pair = map.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([*pair.first()?, *pair.get(1)?]))
}

/// Store `gid` for `cid`, growing the table; a CID past [`MAX_CID`] or a
/// glyph past `u16` is dropped.
fn place(map: &mut Vec<u8>, cid: u32, gid: Option<u32>) {
    let Some(gid) = gid.and_then(|g| u16::try_from(g).ok()) else {
        return;
    };
    let Some(at) = (cid <= MAX_CID)
        .then(|| usize::try_from(cid).ok())
        .flatten()
        .map(|c| c * 2)
    else {
        return;
    };
    if map.len() < at + 2 {
        map.resize(at + 2, 0);
    }
    if let Some(slot) = map.get_mut(at..at + 2) {
        slot.copy_from_slice(&gid.to_be_bytes());
    }
}

/// The CID `cmap` gives the `width`-byte code `code`, if it is a valid code.
fn cid_of(cmap: &CidCmap, code: u32, width: usize) -> Option<u32> {
    let bytes = code.to_be_bytes();
    let codes = cmap.codes(bytes.get(4 - width..)?);
    match codes.as_slice() {
        [one] if one.value == code && one.selector <= MAX_CID => Some(one.selector),
        _ => None,
    }
}

/// Unicode → GID for a name-keyed program (bare CFF, Type 1), read off its
/// glyph names through the Adobe Glyph List; empty for an sfnt, whose
/// Unicode cmap answers directly. The lowest GID wins a shared character.
fn char_index(program: &FontProgram<'_>) -> HashMap<char, u32> {
    let names: Vec<(u32, String)> = match program {
        FontProgram::Sfnt(_) => Vec::new(),
        FontProgram::Cff(cff) => cff
            .charset()
            .map(|charset| {
                charset
                    .iter()
                    .filter_map(|(gid, sid)| {
                        let name = std::str::from_utf8(cff.string(sid)?).ok()?;
                        Some((gid.to_u32(), name.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        FontProgram::Type1(t1) => t1
            .glyph_names()
            .map(|(gid, name)| (gid.to_u32(), name.to_owned()))
            .collect(),
    };
    let mut index = HashMap::new();
    for (gid, name) in names.into_iter().filter(|(gid, _)| *gid != 0) {
        if let Some(ch) = coredata::glyph_name_to_unicode(&name) {
            index.entry(ch).or_insert(gid);
        }
    }
    index
}

/// `ch`'s glyph in `program`: the `(3, 1)` cmap for an sfnt, else `by_char`.
fn gid_for_char(program: &FontProgram<'_>, by_char: &HashMap<char, u32>, ch: char) -> Option<u32> {
    program
        .glyph_for_char(ch)
        .or_else(|| by_char.get(&ch).copied())
        .filter(|&gid| gid != 0)
}
