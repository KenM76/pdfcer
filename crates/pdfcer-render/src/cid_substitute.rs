//! Drawing a non-embedded composite font through Unicode (decision 012 FF2).
//!
//! A substitute face's glyph IDs mean nothing for an arbitrary CID, so the
//! only sound bridge is the one decision 012 §4.3 records:
//! `code → CID` (the font's CMap, §9.7.5) and `code → Unicode` (its
//! `ToUnicode` CMap, §9.10.3), then `Unicode → GID` in the substitute.
//! It recovers the character, not the producer's glyph, so the caller
//! discloses the font as substituted. A font with no `ToUnicode` stays a
//! hard skip (R64), and a CID with no single-character mapping draws as
//! `.notdef`; nothing is guessed from a GID.

use std::collections::HashMap;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::source::ObjectSource;
use pdfcer_model::view::DocumentView;
use pdfcer_text::text_extract::cmap::ToUnicodeCMap;

use crate::cid_cmap::CidCmap;
use crate::font::coredata;
use crate::font::program::FontProgram;
use crate::text::CidToGid;

/// The largest CID a `/CIDToGIDMap`-shaped table can index: two bytes per
/// entry, so at most 128 KiB per font however large the `ToUnicode` is.
const MAX_CID: u32 = u16::MAX as u32;

/// Build the CID → GID table for `program`, a substitute face standing in
/// for the non-embedded composite font `font_dict` encoded by `cmap`.
///
/// `None` when the font has no usable `ToUnicode` or no CID reaches a
/// glyph of `program`: the caller keeps the `CompositeNotEmbedded` skip.
pub(crate) fn cid_to_gid(
    doc: &DocumentView<'_>,
    font_dict: &Dict,
    cmap: &CidCmap,
    program: &FontProgram<'_>,
) -> Option<CidToGid> {
    let Object::Stream(stream) = doc.resolve(font_dict.get(b"ToUnicode")?) else {
        return None;
    };
    let to_unicode = ToUnicodeCMap::parse(&doc.decoded_stream(stream).ok()?);
    let inverse = to_unicode.partial_inverse().ok()?;
    let width = to_unicode
        .codespace_widths()
        .first()
        .map_or(2, |&w| usize::from(w).clamp(1, 4));
    let by_char = char_index(program);
    let mut map: Vec<u8> = Vec::new();
    let pairs = inverse.unambiguous.iter().map(|(ch, code)| (*ch, *code));
    let shared = inverse
        .ambiguous
        .iter()
        .flat_map(|(ch, codes)| codes.iter().map(move |code| (*ch, *code)));
    for (ch, code) in pairs.chain(shared) {
        let Some(cid) = cid_of(cmap, code, width).filter(|&c| c <= MAX_CID) else {
            continue;
        };
        let Some(gid) = gid_for_char(program, &by_char, ch).and_then(|g| u16::try_from(g).ok())
        else {
            continue;
        };
        let at = usize::try_from(cid).ok()? * 2;
        if map.len() < at + 2 {
            map.resize(at + 2, 0);
        }
        if let Some(slot) = map.get_mut(at..at + 2) {
            slot.copy_from_slice(&gid.to_be_bytes());
        }
    }
    map.iter().any(|&b| b != 0).then_some(CidToGid::Stream(map))
}

/// The CID `cmap` gives the `width`-byte code `code`, if it is a valid code.
fn cid_of(cmap: &CidCmap, code: u32, width: usize) -> Option<u32> {
    let bytes = code.to_be_bytes();
    let codes = cmap.codes(bytes.get(4 - width..)?);
    match codes.as_slice() {
        [one] if one.value == code => Some(one.selector),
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
