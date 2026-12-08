//! A web-loadable subset of an embedded sfnt program, for SVG `<text>`
//! export (G033).
//!
//! A font embedded in a PDF is built for a PDF reader. It is often
//! subsetted, often has no `cmap` (a PDF maps codes to glyphs itself), and
//! may lack `OS/2`, `name` or `post`. A browser loads an `@font-face` only
//! after its sanitiser (OTS) accepts the file, and OTS rejects a TrueType
//! or CFF-flavoured sfnt missing any of `cmap`, `head`, `hhea`, `hmtx`,
//! `maxp`, `name`, `OS/2` or `post`.
//!
//! So [`build`]:
//!
//! 1. subsets the program to the glyphs actually shown (`subsetter`, which
//!    keeps `glyf`/`loca` or `CFF `, `head`, `hhea`, `hmtx`, `maxp`,
//!    `name`, `post` and the hinting tables, and drops `cmap` and `OS/2`);
//! 2. writes a fresh `cmap` from the Unicode → glyph mapping the export
//!    observed (format 4, under both (0,3) and (3,1));
//! 3. carries the source `OS/2` with its first/last character index
//!    patched, or synthesises a version-4 one from `head`/`hhea`;
//! 4. adds a minimal `name` when the subset has none, and rewrites `post`
//!    as version 3;
//! 5. rewrites the table directory, table checksums and
//!    `head.checkSumAdjustment`.
//!
//! A bare CFF program (`FontFile3 /Type1C` or `/CIDFontType0C`, and the
//! bundled Standard-14 substitutes) is first framed as a CFF-flavoured
//! OpenType font by [`wrap_cff`]: the `CFF ` table verbatim plus `head`,
//! `hhea`, `hmtx` and `maxp` 0.5, from the charstrings' own advances and
//! bounds. Glyph ids are the charstring indices, so they are unchanged.
//! A Type 1 program (PFB or PFA) is first re-encoded as bare CFF by
//! [`super::type1_cff`], then framed the same way.
//!
//! A font collection (`ttcf`, a `.ttc` or `.otc`) contributes face 0, the
//! face the renderer draws with; `subsetter` writes it out as a plain sfnt.
//!
//! A font whose `OS/2.fsType` sets the restricted-licence bit (0x0002) is
//! refused: re-embedding it in another file is exactly what that bit
//! forbids. Only BMP characters are mapped, which is all format 4 can carry;
//! the caller already refuses anything else.

use std::collections::{BTreeMap, BTreeSet};

use super::program::FontProgram;
use super::sfnt::{Directory, assemble, format4, read_i16, read_u16};
use super::type1_cff;

/// Why a font could not be turned into a web font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WebFontError {
    /// Not an sfnt, or its table directory is unreadable.
    NotSfnt,
    /// `OS/2.fsType` forbids embedding (restricted licence).
    Restricted,
    /// `subsetter` refused the program.
    Subset,
    /// `head` or `hhea` missing or too short.
    MissingMetrics,
    /// More glyphs or characters than the formats written can carry.
    TooLarge,
    /// A bare CFF program that could not be framed as OpenType.
    CffFrame,
    /// A Type 1 program that could not be re-encoded as CFF (an em other
    /// than 1000 units, a skewed `FontMatrix`, or a glyph that fails).
    Type1Convert,
}

/// A built web font.
#[derive(Debug, Clone)]
pub(crate) struct WebFont {
    /// The sfnt bytes.
    pub data: Vec<u8>,
    /// `true` for a CFF-flavoured (`OTTO`) font, `false` for TrueType.
    pub cff: bool,
}

/// Build a web font holding the glyphs in `chars` (character → glyph id in
/// the source program), named `family` if the program carries no `name`.
pub(crate) fn build(
    program: &[u8],
    chars: &BTreeMap<char, u16>,
    family: &str,
) -> Result<WebFont, WebFontError> {
    let gids = chars.values().copied().collect();
    subset_face(program, &gids, chars, Naming::IfMissing(family)).map(|b| b.font)
}

/// Where a subset's `name` table comes from.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Naming<'a> {
    /// The source's, or a minimal one naming this family if it has none.
    IfMissing(&'a str),
    /// Always a minimal one naming this family.
    Replace(&'a str),
}

/// A subset and where each source glyph id landed in it.
#[derive(Debug, Clone)]
pub(crate) struct Subset {
    pub font: WebFont,
    /// Source glyph id → subset glyph id, for every id in `gids`.
    pub remap: BTreeMap<u16, u16>,
}

/// Subset `program` to `gids` (plus glyph 0) with a `cmap` from `chars`;
/// see the module docs for the tables written.
pub(crate) fn subset_face(
    program: &[u8],
    gids: &BTreeSet<u16>,
    chars: &BTreeMap<char, u16>,
    naming: Naming<'_>,
) -> Result<Subset, WebFontError> {
    let converted;
    let program = match FontProgram::parse(program) {
        Ok(FontProgram::Type1(font)) => {
            converted = type1_cff::convert(&font, gids.iter().copied())
                .ok_or(WebFontError::Type1Convert)?;
            converted.as_slice()
        }
        _ => program,
    };
    let framed;
    let program = if program.starts_with(&[1, 0]) {
        framed = wrap_cff(program, gids.iter().copied()).ok_or(WebFontError::CffFrame)?;
        framed.as_slice()
    } else {
        program
    };
    let source = Directory::parse(program).ok_or(WebFontError::NotSfnt)?;
    let source_os2 = source.table(*b"OS/2");
    if fs_type(program).is_some_and(|fs| fs & 0x000F == 0x0002) {
        return Err(WebFontError::Restricted);
    }

    let mut mapper = subsetter::GlyphRemapper::new();
    // Glyphs first, in id order: keeping every glyph then keeps every id.
    let remap = gids.iter().map(|&g| (g, mapper.remap(g))).collect();
    let mut new_map = BTreeMap::new();
    for (&c, &gid) in chars {
        let c16 = u16::try_from(u32::from(c)).map_err(|_| WebFontError::TooLarge)?;
        new_map.insert(c16, mapper.remap(gid));
    }
    let subset = subsetter::subset(program, 0, &mapper).map_err(|_| WebFontError::Subset)?;
    let dir = Directory::parse(&subset).ok_or(WebFontError::Subset)?;

    let head = dir.table(*b"head").filter(|h| h.len() >= 54);
    let hhea = dir.table(*b"hhea").filter(|h| h.len() >= 36);
    let (Some(head), Some(hhea)) = (head, hhea) else {
        return Err(WebFontError::MissingMetrics);
    };

    let replace_name = matches!(naming, Naming::Replace(_));
    let mut tables: Vec<([u8; 4], Vec<u8>)> = dir
        .tables
        .iter()
        .filter(|(tag, _)| !matches!(tag, b"cmap" | b"OS/2" | b"post"))
        .filter(|(tag, _)| !(replace_name && tag == b"name"))
        .map(|(tag, data)| (*tag, data.to_vec()))
        .collect();
    tables.push((*b"cmap", cmap(&new_map)?));
    let first = new_map.keys().next().copied().unwrap_or(0x20);
    let last = new_map.keys().next_back().copied().unwrap_or(0x20);
    let os2 = subset_os2(source_os2, head, hhea, first, last);
    tables.push((*b"OS/2", os2));
    match naming {
        Naming::IfMissing(family) if dir.table(*b"name").is_none() => {
            tables.push((*b"name", name_table(family)));
        }
        Naming::Replace(family) => tables.push((*b"name", name_table(family))),
        Naming::IfMissing(_) => {}
    }
    tables.push((*b"post", post_v3(dir.table(*b"post"))));
    let font = WebFont {
        data: assemble(dir.flavor, tables),
        cff: dir.flavor == u32::from_be_bytes(*b"OTTO"),
    };
    Ok(Subset { font, remap })
}

/// The subset's `OS/2`: the source's with its char range updated, or a
/// synthesized one.
fn subset_os2(source: Option<&[u8]>, head: &[u8], hhea: &[u8], first: u16, last: u16) -> Vec<u8> {
    match source.filter(|t| t.len() >= 78) {
        Some(src) => {
            let mut t = src.to_vec();
            if let Some(d) = t.get_mut(64..66) {
                d.copy_from_slice(&first.to_be_bytes());
            }
            if let Some(d) = t.get_mut(66..68) {
                d.copy_from_slice(&last.to_be_bytes());
            }
            // GDI refuses a face whose usWinAscent and usWinDescent are both 0.
            if let Some(d) = t.get_mut(74..78).filter(|d| **d == [0; 4]) {
                let up = read_i16(hhea, 4).unsigned_abs();
                let down = read_i16(hhea, 6).unsigned_abs();
                d.copy_from_slice(&[up.to_be_bytes(), down.to_be_bytes()].concat());
            }
            t
        }
        None => synthesize_os2(head, hhea, first, last),
    }
}

/// `OS/2.fsType` of an sfnt program (face 0 of a collection); `None` for a
/// bare CFF or Type 1 program, or an sfnt with no `OS/2`.
pub(crate) fn fs_type(program: &[u8]) -> Option<u16> {
    read_u16(Directory::parse(program)?.table(*b"OS/2")?, 8)
}

/// The glyph count in an sfnt program's `maxp`.
pub(crate) fn glyph_count(program: &[u8]) -> Option<u16> {
    read_u16(Directory::parse(program)?.table(*b"maxp")?, 4)
}

/// Frame a bare CFF program as an `OTTO` sfnt: `CFF ` verbatim, `head`,
/// `hhea`, `hmtx` and `maxp` version 0.5.
///
/// Only glyph 0 and the glyphs in `used` get their advance; every other
/// `hmtx` entry is zero, since [`build`] subsets to `used` straight after.
/// `head` and `hhea` extents are those glyphs' bounds. `None` when the
/// program does not parse as CFF, its em is not 1000 units (the `head`
/// written here would then disagree with the CFF `FontMatrix`), it has more
/// than 65,535 glyphs, or a used glyph does not evaluate.
pub(crate) fn wrap_cff(cff: &[u8], used: impl IntoIterator<Item = u16>) -> Option<Vec<u8>> {
    let program = crate::font::program::FontProgram::parse(cff).ok()?;
    #[allow(clippy::float_cmp)] // `upem` is an integer carried as f32
    if program.upem() != 1000.0 {
        return None;
    }
    let count = u16::try_from(program.num_glyphs())
        .ok()
        .filter(|&n| n > 0)?;
    let mut advances = vec![0u16; usize::from(count)];
    let mut lsbs = vec![0i16; usize::from(count)];
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut max_advance = 0u16;
    for gid in std::iter::once(0).chain(used) {
        if gid >= count {
            return None;
        }
        let (advance, bounds) = program.cff_metrics(u32::from(gid))?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let advance = advance.round().clamp(0.0, 65535.0) as u16;
        if let Some(a) = advances.get_mut(usize::from(gid)) {
            *a = advance;
        }
        max_advance = max_advance.max(advance);
        if let Some(b) = bounds {
            #[allow(clippy::cast_possible_truncation)]
            {
                if let Some(l) = lsbs.get_mut(usize::from(gid)) {
                    *l = b.left().round().clamp(-32768.0, 32767.0) as i16;
                }
            }
            x0 = x0.min(b.left());
            y0 = y0.min(b.top());
            x1 = x1.max(b.right());
            y1 = y1.max(b.bottom());
        }
    }
    if x0 > x1 {
        (x0, y0, x1, y1) = (0.0, 0.0, 0.0, 0.0);
    }
    #[allow(clippy::cast_possible_truncation)]
    let i16_of = |v: f32| v.round().clamp(-32768.0, 32767.0) as i16;
    let (x_min, y_min, x_max, y_max) = (i16_of(x0), i16_of(y0), i16_of(x1), i16_of(y1));

    let mut head = Vec::with_capacity(54);
    head.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // version
    head.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // fontRevision
    head.extend_from_slice(&0u32.to_be_bytes()); // checkSumAdjustment
    head.extend_from_slice(&0x5F0F_3CF5u32.to_be_bytes()); // magicNumber
    head.extend_from_slice(&0x0003u16.to_be_bytes()); // flags: baseline y=0, lsb x=0
    head.extend_from_slice(&1000u16.to_be_bytes()); // unitsPerEm
    head.extend_from_slice(&[0; 16]); // created, modified
    for v in [x_min, y_min, x_max, y_max] {
        head.extend_from_slice(&v.to_be_bytes());
    }
    head.extend_from_slice(&0u16.to_be_bytes()); // macStyle
    head.extend_from_slice(&3u16.to_be_bytes()); // lowestRecPPEM
    head.extend_from_slice(&2i16.to_be_bytes()); // fontDirectionHint
    head.extend_from_slice(&0i16.to_be_bytes()); // indexToLocFormat
    head.extend_from_slice(&0i16.to_be_bytes()); // glyphDataFormat

    let mut hhea = Vec::with_capacity(36);
    hhea.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea.extend_from_slice(&y_max.to_be_bytes()); // ascender
    hhea.extend_from_slice(&y_min.to_be_bytes()); // descender
    hhea.extend_from_slice(&0i16.to_be_bytes()); // lineGap
    hhea.extend_from_slice(&max_advance.to_be_bytes());
    hhea.extend_from_slice(&x_min.to_be_bytes()); // minLeftSideBearing
    hhea.extend_from_slice(&0i16.to_be_bytes()); // minRightSideBearing
    hhea.extend_from_slice(&x_max.to_be_bytes()); // xMaxExtent
    hhea.extend_from_slice(&1i16.to_be_bytes()); // caretSlopeRise
    hhea.extend_from_slice(&[0; 12]); // caretSlopeRun, caretOffset, reserved ×4
    hhea.extend_from_slice(&0i16.to_be_bytes()); // metricDataFormat
    hhea.extend_from_slice(&count.to_be_bytes()); // numberOfHMetrics

    let mut hmtx = Vec::with_capacity(4 * usize::from(count));
    for (a, l) in advances.iter().zip(&lsbs) {
        hmtx.extend_from_slice(&a.to_be_bytes());
        hmtx.extend_from_slice(&l.to_be_bytes());
    }

    let mut maxp = Vec::with_capacity(6);
    maxp.extend_from_slice(&0x0000_5000u32.to_be_bytes());
    maxp.extend_from_slice(&count.to_be_bytes());

    Some(assemble(
        u32::from_be_bytes(*b"OTTO"),
        vec![
            (*b"CFF ", cff.to_vec()),
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"hmtx", hmtx),
            (*b"maxp", maxp),
        ],
    ))
}

/// A `cmap` with one format-4 subtable shared by (0,3) and (3,1).
fn cmap(map: &BTreeMap<u16, u16>) -> Result<Vec<u8>, WebFontError> {
    let sub = format4(map).ok_or(WebFontError::TooLarge)?;
    let mut out = Vec::new();
    for v in [0u16, 2] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    // Records sorted by (platformID, encodingID); both at offset 20.
    for (platform, encoding) in [(0u16, 3u16), (3, 1)] {
        out.extend_from_slice(&platform.to_be_bytes());
        out.extend_from_slice(&encoding.to_be_bytes());
        out.extend_from_slice(&20u32.to_be_bytes());
    }
    out.extend_from_slice(&sub);
    Ok(out)
}

/// A version-4 `OS/2` (96 bytes) from `head` and `hhea`, for a program
/// that carried none. Weight 400, width 5, `fsType` 0 (installable),
/// `fsSelection` REGULAR; vertical metrics copied from `hhea`.
fn synthesize_os2(head: &[u8], hhea: &[u8], first: u16, last: u16) -> Vec<u8> {
    let upem = read_u16(head, 18).unwrap_or(1000);
    let ascender = read_i16(hhea, 4);
    let descender = read_i16(hhea, 6);
    let line_gap = read_i16(hhea, 8);
    let y_max = read_i16(head, 42);
    let y_min = read_i16(head, 38);
    let upem_i = i16::try_from(upem).unwrap_or(i16::MAX);
    let sub_size = upem_i / 2;

    let mut t = Vec::with_capacity(96);
    let mut w16 = |v: u16| t.extend_from_slice(&v.to_be_bytes());
    w16(4); // version
    w16((upem / 2).max(1)); // xAvgCharWidth (not recomputed; see module docs)
    w16(400); // usWeightClass
    w16(5); // usWidthClass
    w16(0); // fsType
    for v in [sub_size, sub_size, 0, upem_i / 7] {
        w16(v as u16); // ySubscript X/Y size, X/Y offset
    }
    for v in [sub_size, sub_size, 0, upem_i / 3] {
        w16(v as u16); // ySuperscript X/Y size, X/Y offset
    }
    w16((upem / 20).max(1)); // yStrikeoutSize
    w16((upem_i / 4) as u16); // yStrikeoutPosition
    w16(0); // sFamilyClass
    t.extend_from_slice(&[0; 10]); // panose
    t.extend_from_slice(&[0; 16]); // ulUnicodeRange1..4
    t.extend_from_slice(b"NONE"); // achVendID
    let mut w16 = |v: u16| t.extend_from_slice(&v.to_be_bytes());
    w16(0x0040); // fsSelection: REGULAR
    w16(first);
    w16(last);
    w16(ascender as u16); // sTypoAscender
    w16(descender as u16); // sTypoDescender
    w16(line_gap as u16); // sTypoLineGap
    w16(y_max.max(0) as u16); // usWinAscent
    w16(y_min.min(0).unsigned_abs()); // usWinDescent
    t.extend_from_slice(&1u32.to_be_bytes()); // ulCodePageRange1: Latin 1
    t.extend_from_slice(&0u32.to_be_bytes()); // ulCodePageRange2
    let mut w16 = |v: u16| t.extend_from_slice(&v.to_be_bytes());
    w16(0); // sxHeight
    w16(0); // sCapHeight
    w16(0); // usDefaultChar
    w16(0x20); // usBreakChar
    w16(1); // usMaxContext
    t
}

/// A format-0 `name` table: IDs 1, 2, 4 and 6, Windows Unicode BMP,
/// English (US).
fn name_table(family: &str) -> Vec<u8> {
    let ps: String = family
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-._~".contains(*c))
        .take(63)
        .collect();
    let ps = if ps.is_empty() {
        "pdfcer".to_owned()
    } else {
        ps
    };
    // GDI's `AddFontMemResourceEx` refuses a face without ID 3.
    let records: [(u16, String); 5] = [
        (1, family.to_owned()),
        (2, "Regular".to_owned()),
        (3, family.to_owned()),
        (4, family.to_owned()),
        (6, ps),
    ];
    let mut storage = Vec::new();
    let mut out = Vec::new();
    let count = records.len() as u16;
    for v in [0u16, count, 6 + 12 * count] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    for (id, text) in &records {
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [
            3u16,
            1,
            0x0409,
            *id,
            u16::try_from(bytes.len()).unwrap_or(0),
            u16::try_from(storage.len()).unwrap_or(0),
        ] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        storage.extend_from_slice(&bytes);
    }
    out.extend_from_slice(&storage);
    out
}

/// A version-3 `post`: no glyph names, upright, proportional.
/// A version-3 `post` (no glyph names), keeping the source's italic angle
/// and underline metrics when it has them. Always rewritten: OTS rejects
/// version 2.5 and any version-2 table in a CFF font, and the web font has
/// no use for glyph names.
fn post_v3(source: Option<&[u8]>) -> Vec<u8> {
    let mut t = match source.and_then(|s| s.get(..32)) {
        Some(header) => header.to_vec(),
        None => vec![0; 32],
    };
    if let Some(version) = t.get_mut(..4) {
        version.copy_from_slice(&0x0003_0000u32.to_be_bytes());
    }
    t
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::font::sfnt::{checksum, read_u32};

    const SANS: &[u8] = include_bytes!("../../assets/fonts/FoxitSans.cff");

    #[test]
    fn a_framed_cff_carries_the_standard_14_advances_of_the_glyphs_used() {
        use skrifa::MetadataProvider as _;
        use skrifa::raw::TableProvider as _;
        let program = crate::font::program::FontProgram::parse(SANS).unwrap();
        let gid = |name| u16::try_from(program.glyph_for_name(name).unwrap()).unwrap();
        let (h, i, t) = (gid("H"), gid("i"), gid("T"));
        let framed = wrap_cff(SANS, [h, i]).unwrap();
        assert_eq!(&framed[..4], b"OTTO");
        let font = skrifa::FontRef::new(&framed).unwrap();
        let m = font.glyph_metrics(
            skrifa::prelude::Size::unscaled(),
            skrifa::prelude::LocationRef::default(),
        );
        // Helvetica widths (the Standard-14 AFM): H 722, i 222.
        assert_eq!(m.advance_width(h.into()), Some(722.0));
        assert_eq!(m.advance_width(i.into()), Some(222.0));
        assert_eq!(m.advance_width(t.into()), Some(0.0), "unused");
        let bounds = program.cff_metrics(u32::from(h)).unwrap().1.unwrap();
        assert_eq!(m.left_side_bearing(h.into()), Some(bounds.left().round()));
        assert_eq!(
            usize::from(font.maxp().unwrap().num_glyphs()),
            program.num_glyphs() as usize
        );

        let chars = BTreeMap::from([('H', h), ('i', i)]);
        let web = build(SANS, &chars, "Sans").unwrap();
        assert!(web.cff);
        let web = skrifa::FontRef::new(&web.data).unwrap();
        let wm = web.glyph_metrics(
            skrifa::prelude::Size::unscaled(),
            skrifa::prelude::LocationRef::default(),
        );
        let wh = web.charmap().map('H').unwrap();
        assert_eq!(wm.advance_width(wh), Some(722.0));
    }

    #[test]
    fn a_cff_that_does_not_parse_or_names_a_missing_glyph_is_not_framed() {
        assert!(wrap_cff(&[1, 0, 4, 2, 0, 0], [3]).is_none());
        assert!(wrap_cff(SANS, [u16::MAX]).is_none());
    }

    #[test]
    fn cmap_groups_consecutive_runs_and_maps_every_character() {
        let map: BTreeMap<u16, u16> = [(0x41, 3), (0x42, 4), (0x43, 5), (0x61, 9), (0x20, 1)]
            .into_iter()
            .collect();
        let t = cmap(&map).unwrap();
        // Header + 2 records, then the subtable.
        let sub = &t[20..];
        assert_eq!(read_u16(sub, 0), Some(4));
        let seg_x2 = usize::from(read_u16(sub, 6).unwrap());
        // 0x20, 0x41-0x43, 0x61, 0xFFFF.
        assert_eq!(seg_x2, 8);
        assert_eq!(usize::from(read_u16(sub, 2).unwrap()), sub.len());
        let lookup = |c: u16| -> u16 {
            let segs = seg_x2 / 2;
            for i in 0..segs {
                let end = read_u16(sub, 14 + 2 * i).unwrap();
                let start = read_u16(sub, 16 + seg_x2 + 2 * i).unwrap();
                let delta = read_u16(sub, 16 + 2 * seg_x2 + 2 * i).unwrap();
                if c >= start && c <= end {
                    return c.wrapping_add(delta);
                }
            }
            0
        };
        for (&c, &g) in &map {
            assert_eq!(lookup(c), g, "char {c:#x}");
        }
        assert_eq!(lookup(0xFFFF), 0);
        assert_eq!(lookup(0x44), 0);
    }

    #[test]
    fn assembled_font_has_valid_checksums() {
        let mut head = vec![0u8; 54];
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        let tables = vec![(*b"head", head), (*b"abcd", vec![1, 2, 3])];
        let font = assemble(0x0001_0000, tables);
        // The whole file sums to the magic constant.
        assert_eq!(checksum(&font), 0xB1B0_AFBA);
        let dir = Directory::parse(&font).unwrap();
        assert_eq!(dir.tables[0].0, *b"abcd", "sorted by tag");
        for i in 0..2 {
            let rec = 12 + i * 16;
            let mut data = dir.tables[i].1.to_vec();
            if dir.tables[i].0 == *b"head" {
                data[8..12].fill(0);
            }
            assert_eq!(read_u32(&font, rec + 4), Some(checksum(&data)));
        }
    }

    /// A collection holding `faces`, each a plain sfnt: the `ttcf` header,
    /// then each face with its table offsets moved to count from the start
    /// of the collection.
    fn collection(faces: &[&[u8]]) -> Vec<u8> {
        let mut out = b"ttcf".to_vec();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&u32::try_from(faces.len()).unwrap().to_be_bytes());
        let mut at = 12 + 4 * faces.len();
        for face in faces {
            out.extend_from_slice(&u32::try_from(at).unwrap().to_be_bytes());
            at += face.len().next_multiple_of(4);
        }
        for face in faces {
            let base = u32::try_from(out.len()).unwrap();
            let mut face = face.to_vec();
            let count = usize::from(read_u16(&face, 4).unwrap());
            for i in 0..count {
                let rec = 12 + i * 16 + 8;
                let moved = read_u32(&face, rec).unwrap() + base;
                face[rec..rec + 4].copy_from_slice(&moved.to_be_bytes());
            }
            out.extend_from_slice(&face);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        out
    }

    #[test]
    fn a_collection_contributes_face_zero_as_a_plain_sfnt() {
        const DONOR: &[u8] = include_bytes!("../../../../fixtures/synthetic/text/subset-donor.ttf");
        let mut os2 = vec![0u8; 78];
        os2[8..10].copy_from_slice(&2u16.to_be_bytes());
        let restricted = assemble(0x0001_0000, vec![(*b"OS/2", os2)]);
        let map: BTreeMap<char, u16> = [('A', 1u16), ('C', 3)].into_iter().collect();

        let font = build(&collection(&[DONOR, &restricted]), &map, "X").unwrap();
        assert_eq!(read_u32(&font.data, 0), Some(0x0001_0000));
        assert!(!font.cff);
        let dir = Directory::parse(&font.data).unwrap();
        let maxp = dir.table(*b"maxp").unwrap();
        assert_eq!(read_u16(maxp, 4), Some(3), ".notdef, A and C");

        // Face 0 is the one taken: with the restricted face first, the
        // collection is refused.
        assert_eq!(
            build(&collection(&[&restricted, DONOR]), &map, "X").unwrap_err(),
            WebFontError::Restricted
        );
    }

    #[test]
    fn restricted_fonts_are_refused() {
        let mut os2 = vec![0u8; 78];
        os2[8..10].copy_from_slice(&2u16.to_be_bytes());
        let font = assemble(0x0001_0000, vec![(*b"OS/2", os2)]);
        let map = [('A', 1u16)].into_iter().collect();
        assert_eq!(
            build(&font, &map, "X").unwrap_err(),
            WebFontError::Restricted
        );
    }
}
