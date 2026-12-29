//! Type 0 font encoding CMaps (ISO 32000-1 §9.7.5, §9.7.6) and CIDFont
//! vertical metrics (§9.7.4.3).
//!
//! A [`CidCmap`] turns a shown string into `(code, CID)` pairs: codespace
//! ranges decide how many bytes each code takes (§9.7.6.2, per-byte range
//! containment), `cidchar`/`cidrange` map the code to a CID, then the
//! `notdef` mappings, then CID 0 (§9.7.6.3). Embedded CMap streams,
//! `Identity-H`/`Identity-V`, and the predefined CJK CMaps bundled in
//! `pdfcer-cmap-data` (§9.7.5.2) are supported; another name stays refused
//! by the caller.
//!
//! Parsing is bounded: [`MAX_CMAP_ENTRIES`] mappings, [`MAX_CMAP_TOKENS`]
//! tokens and [`MAX_USECMAP_DEPTH`] `UseCMap` links (`ARCHITECTURE.md` §10).

use std::collections::HashMap;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::lexer::{Lexer, TokenKind};
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::source::ObjectSource;
use pdfcer_model::view::DocumentView;

use crate::text::{Code, FontKind, LoadedFont, TextState};

/// Most codespace + CID + notdef mappings kept from one CMap chain.
pub const MAX_CMAP_ENTRIES: usize = 200_000;
/// Most tokens read from one CMap stream.
pub const MAX_CMAP_TOKENS: usize = 4_000_000;
/// Most `UseCMap` links followed (a cycle ends here too).
pub const MAX_USECMAP_DEPTH: usize = 4;
/// Most `/W2` entries kept.
const MAX_W2_ENTRIES: usize = 200_000;

/// A code range: `len` bytes, each between the matching bytes of `lo`
/// and `hi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CodeRange {
    len: usize,
    lo: [u8; 4],
    hi: [u8; 4],
}

impl CodeRange {
    fn new(lo: &[u8], hi: &[u8]) -> Option<Self> {
        if lo.len() != hi.len() || !(1..=4).contains(&lo.len()) {
            return None;
        }
        let (mut l, mut h) = ([0u8; 4], [0u8; 4]);
        l.iter_mut().zip(lo).for_each(|(d, b)| *d = *b);
        h.iter_mut().zip(hi).for_each(|(d, b)| *d = *b);
        Some(Self {
            len: lo.len(),
            lo: l,
            hi: h,
        })
    }

    /// How many leading bytes of `bytes` lie in this range, byte by byte.
    fn prefix_match(&self, bytes: &[u8]) -> usize {
        bytes
            .iter()
            .take(self.len)
            .zip(self.lo.iter().zip(&self.hi))
            .take_while(|(b, (lo, hi))| (**lo..=**hi).contains(*b))
            .count()
    }

    fn value(bytes: &[u8]) -> u32 {
        bytes.iter().fold(0, |v, &b| (v << 8) | u32::from(b))
    }
}

/// A Type 0 font's encoding CMap (§9.7.5).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CidCmap {
    codespace: Vec<CodeRange>,
    /// `(len, code) -> CID` from `cidchar`.
    chars: HashMap<(usize, u32), u32>,
    /// `cidrange` entries, later ones winning (a `UseCMap` base comes first).
    ranges: Vec<(usize, u32, u32, u32)>,
    notdef: Vec<(usize, u32, u32, u32)>,
    vertical: bool,
}

impl CidCmap {
    /// `Identity-H` (`vertical == false`) or `Identity-V`: 2-byte codes,
    /// each equal to its CID (§9.7.5.2, Table 118).
    #[must_use]
    pub fn identity(vertical: bool) -> Self {
        Self {
            codespace: vec![CodeRange {
                len: 2,
                lo: [0; 4],
                hi: [0xFF, 0xFF, 0, 0],
            }],
            ranges: vec![(2, 0, 0xFFFF, 0)],
            vertical,
            ..Self::default()
        }
    }

    /// Whether this CMap selects vertical writing (`WMode` 1, Table 120).
    #[must_use]
    pub const fn is_vertical(&self) -> bool {
        self.vertical
    }

    /// Parse an embedded CMap file (§9.7.5.4). `usecmap` names are
    /// returned for the caller to resolve; `None` when it defines no
    /// codespace, so no string could be decoded through it.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<(Self, Option<Vec<u8>>)> {
        let mut p = Parser::default();
        p.run(bytes);
        (!p.cmap.codespace.is_empty() || p.usecmap.is_some()).then_some((p.cmap, p.usecmap))
    }

    /// Append `derived`'s mappings over `self` (the `UseCMap` base).
    fn extend(&mut self, derived: Self) {
        self.codespace.extend(derived.codespace);
        self.chars.extend(derived.chars);
        self.ranges.extend(derived.ranges);
        self.notdef.extend(derived.notdef);
        self.vertical = derived.vertical;
    }

    /// Split a shown string into codes (§9.7.6.2). An invalid code
    /// consumes the length of the best partially matching codespace range
    /// and maps to CID 0 (§9.7.6.3), so the walk always advances.
    #[must_use]
    pub fn codes(&self, string: &[u8]) -> Vec<Code> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < string.len() {
            let Some(rest) = string.get(i..) else { break };
            let (len, valid) = self.code_len(rest);
            let bytes = rest.get(..len).unwrap_or(rest);
            let value = CodeRange::value(bytes) << (8 * (len - bytes.len()));
            out.push(Code {
                value,
                selector: if valid { self.cid(len, value) } else { 0 },
                // §9.3.3: only the single-byte code 32 is word-spaced.
                word_spacing_applies: len == 1 && value == 32,
            });
            i += len.max(1);
        }
        out
    }

    /// The code length at the start of `rest`, and whether it matched.
    fn code_len(&self, rest: &[u8]) -> (usize, bool) {
        for len in 1..=4 {
            if self
                .codespace
                .iter()
                .any(|r| r.len == len && rest.len() >= len && r.prefix_match(rest) == len)
            {
                return (len, true);
            }
        }
        // §9.7.6.3: the longest partial match, ties and no-match both to
        // the shortest codes.
        let best = self
            .codespace
            .iter()
            .map(|r| (r.prefix_match(rest), r.len))
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        // A string cut short inside a valid code still maps its bytes.
        let len = best.map_or(1, |(_, len)| len);
        (len, self.truncated_valid(rest, len))
    }

    /// Whether `rest` is a valid code cut short by the end of the string.
    /// Its missing bytes read as zero, so an odd trailing byte under
    /// `Identity-H` is a high byte (a documented choice, not spec text).
    fn truncated_valid(&self, rest: &[u8], len: usize) -> bool {
        rest.len() < len
            && self
                .codespace
                .iter()
                .any(|r| r.len == len && r.prefix_match(rest) == rest.len())
    }

    fn cid(&self, len: usize, value: u32) -> u32 {
        if let Some(&cid) = self.chars.get(&(len, value)) {
            return cid;
        }
        let in_range =
            |&&(l, lo, hi, _): &&(usize, u32, u32, u32)| l == len && (lo..=hi).contains(&value);
        if let Some(&(_, lo, _, base)) = self.ranges.iter().rev().find(in_range) {
            return base.saturating_add(value - lo);
        }
        self.notdef
            .iter()
            .rev()
            .find(in_range)
            .map_or(0, |&(_, _, _, cid)| cid)
    }

    /// The font dictionary's `/Encoding` as a CMap (Table 121), or `None`
    /// for a predefined CMap other than the two Identity ones.
    #[must_use]
    pub fn for_font(doc: &DocumentView<'_>, font_dict: &Dict) -> Option<Self> {
        load(doc, font_dict.get(b"Encoding")?, MAX_USECMAP_DEPTH)
    }
}

/// A predefined CMap (§9.7.5.2): the two Identity ones are built in, the
/// rest come from `pdfcer-cmap-data` and are read by the same parser as an
/// embedded stream, their `usecmap` base resolved by name.
pub(crate) fn named(name: &[u8], depth: usize) -> Option<CidCmap> {
    match name {
        b"Identity-H" => return Some(CidCmap::identity(false)),
        b"Identity-V" => return Some(CidCmap::identity(true)),
        _ => {}
    }
    let packed = pdfcer_cmap_data::lookup(name)?;
    let text = pdfcer_model::filters::flate::decode(packed, None).ok()?;
    let (own, base) = CidCmap::parse(&text)?;
    let Some(base) = base else {
        return Some(own);
    };
    let mut base = named(&base, depth.checked_sub(1)?)?;
    base.extend(own);
    Some(base)
}

/// Resolve a CMap name or stream, following `UseCMap` up to `depth` links.
/// A base that cannot be resolved fails the whole chain: the derived CMap
/// states only differences (Table 120), so alone it would mis-map.
fn load(doc: &DocumentView<'_>, obj: &Object, depth: usize) -> Option<CidCmap> {
    match doc.resolve(obj) {
        Object::Name(n) => named(n.as_bytes(), depth),
        Object::Stream(s) => {
            let bytes = doc.decoded_stream(s).ok()?;
            let (mut own, named_base) = CidCmap::parse(&bytes)?;
            // Table 120: the dictionary's WMode is trusted over the file's.
            if let Some(w) = s.dict.get(b"WMode").and_then(|o| doc.resolve(o).as_int()) {
                own.vertical = w == 1;
            }
            let mut base = match (s.dict.get(b"UseCMap"), named_base) {
                (Some(u), _) => load(doc, u, depth.checked_sub(1)?)?,
                (None, Some(n)) => named(&n, depth.checked_sub(1)?)?,
                (None, None) => return (!own.codespace.is_empty()).then_some(own),
            };
            base.extend(own);
            Some(base)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Block {
    #[default]
    None,
    Codespace,
    CidRange,
    CidChar,
    NotdefRange,
    NotdefChar,
}

#[derive(Default)]
struct Parser {
    cmap: CidCmap,
    usecmap: Option<Vec<u8>>,
    entries: usize,
}

impl Parser {
    /// One pass over the tokens: operands collect until a block body has
    /// a full entry or a keyword arrives.
    fn run(&mut self, bytes: &[u8]) {
        let mut lexer = Lexer::new(bytes);
        let (mut block, mut ops, mut last_name) = (Block::None, Vec::<TokenKind>::new(), None);
        for _ in 0..MAX_CMAP_TOKENS {
            let Ok(Some(token)) = lexer.next_token() else {
                break;
            };
            match token.kind {
                TokenKind::Keyword => {
                    let word = token.lexeme(bytes).unwrap_or(b"");
                    if word == b"usecmap" {
                        self.usecmap = last_name.take();
                    } else if word == b"def" && ops.len() >= 2 {
                        self.def(&ops);
                    }
                    block = block_for(word).unwrap_or(if word.starts_with(b"end") {
                        Block::None
                    } else {
                        block
                    });
                    ops.clear();
                }
                TokenKind::Name(n) => {
                    last_name = Some(n.clone());
                    push_bounded(&mut ops, TokenKind::Name(n));
                }
                kind => push_bounded(&mut ops, kind),
            }
            if block != Block::None && self.entry(block, &ops) {
                ops.clear();
            }
            if self.entries >= MAX_CMAP_ENTRIES {
                break;
            }
        }
    }

    /// `/WMode n def`.
    fn def(&mut self, ops: &[TokenKind]) {
        if let [.., TokenKind::Name(k), TokenKind::Integer(v)] = ops
            && k.as_slice() == b"WMode"
        {
            self.cmap.vertical = *v == 1;
        }
    }

    /// Record one block entry once its operands are all present; true
    /// when `ops` was consumed.
    fn entry(&mut self, block: Block, ops: &[TokenKind]) -> bool {
        let m = &mut self.cmap;
        let done = match (block, ops) {
            (Block::Codespace, [TokenKind::String(lo), TokenKind::String(hi)]) => {
                if let Some(r) = CodeRange::new(lo, hi) {
                    m.codespace.push(r);
                }
                true
            }
            (
                Block::CidRange | Block::NotdefRange,
                [
                    TokenKind::String(lo),
                    TokenKind::String(hi),
                    TokenKind::Integer(cid),
                ],
            ) => {
                if lo.len() == hi.len() && (1..=4).contains(&lo.len()) {
                    let e = (
                        lo.len(),
                        CodeRange::value(lo),
                        CodeRange::value(hi),
                        clamp_cid(*cid),
                    );
                    if block == Block::CidRange {
                        m.ranges.push(e)
                    } else {
                        m.notdef.push(e)
                    }
                }
                true
            }
            (
                Block::CidChar | Block::NotdefChar,
                [TokenKind::String(c), TokenKind::Integer(cid)],
            ) => {
                if (1..=4).contains(&c.len()) {
                    let (v, cid) = (CodeRange::value(c), clamp_cid(*cid));
                    if block == Block::CidChar {
                        m.chars.insert((c.len(), v), cid);
                    } else {
                        m.notdef.push((c.len(), v, v, cid));
                    }
                }
                true
            }
            // A malformed entry (wrong operand kinds) is dropped once it
            // could no longer complete.
            (_, ops) => ops.len() >= 3,
        };
        if done {
            self.entries += 1;
        }
        done
    }
}

fn push_bounded(ops: &mut Vec<TokenKind>, kind: TokenKind) {
    if ops.len() >= 4 {
        ops.remove(0);
    }
    ops.push(kind);
}

fn block_for(word: &[u8]) -> Option<Block> {
    Some(match word {
        b"begincodespacerange" => Block::Codespace,
        b"begincidrange" => Block::CidRange,
        b"begincidchar" => Block::CidChar,
        b"beginnotdefrange" => Block::NotdefRange,
        b"beginnotdefchar" => Block::NotdefChar,
        _ => return None,
    })
}

fn clamp_cid(cid: i64) -> u32 {
    u32::try_from(cid.clamp(0, 0xFFFF)).unwrap_or(0)
}

/// A CIDFont's vertical metrics: `/DW2` and `/W2` (Table 117, §9.7.4.3),
/// in glyph space (thousandths of text space).
#[derive(Debug, Clone, PartialEq)]
pub struct VerticalMetrics {
    /// `DW2 [vy w1y]`; default `[880 −1000]`.
    pub default: (f32, f32),
    /// `(first, last, w1y, vx, vy)` from `/W2`, in file order.
    pub entries: Vec<(u32, u32, f32, f32, f32)>,
}

impl VerticalMetrics {
    /// Read `/DW2` and `/W2` from a descendant CIDFont dictionary.
    #[must_use]
    pub fn load(doc: &DocumentView<'_>, descendant: &Dict) -> Self {
        let nums = |key: &[u8]| -> Vec<f32> {
            descendant
                .get(key)
                .and_then(|o| doc.resolve(o).as_array().map(<[Object]>::to_vec))
                .unwrap_or_default()
                .iter()
                .map(|o| doc.resolve(o).as_number().map(|v| v as f32))
                .collect::<Option<Vec<f32>>>()
                .unwrap_or_default()
        };
        let default = match nums(b"DW2").as_slice() {
            [vy, w1y] => (*vy, *w1y),
            _ => (880.0, -1000.0),
        };
        Self {
            default,
            entries: parse_w2(doc, descendant),
        }
    }

    /// `(w1y, vx, vy)` for a CID whose horizontal width is `w0`: the
    /// default position vector is `(w0/2, DW2[0])` (§9.7.4.3).
    #[must_use]
    pub fn metrics(&self, cid: u32, w0: f32) -> (f32, f32, f32) {
        self.entries
            .iter()
            .find(|(first, last, ..)| (*first..=*last).contains(&cid))
            .map_or(
                (self.default.1, w0 / 2.0, self.default.0),
                |&(_, _, w1, vx, vy)| (w1, vx, vy),
            )
    }
}

/// `/W2`: `c [w1y vx vy …]` or `cfirst clast w1y vx vy` (§9.7.4.3).
fn parse_w2(doc: &DocumentView<'_>, descendant: &Dict) -> Vec<(u32, u32, f32, f32, f32)> {
    let items = descendant
        .get(b"W2")
        .and_then(|o| doc.resolve(o).as_array().map(<[Object]>::to_vec))
        .unwrap_or_default();
    let num = |o: Option<&Object>| {
        o.map(|o| doc.resolve(o))
            .and_then(Object::as_number)
            .map(|v| v as f32)
    };
    let cid = |o: Option<&Object>| {
        o.map(|o| doc.resolve(o))
            .and_then(Object::as_int)
            .and_then(|v| u32::try_from(v).ok())
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < items.len() && out.len() < MAX_W2_ENTRIES {
        let Some(first) = cid(items.get(i)) else {
            break;
        };
        if let Some(list) = items
            .get(i + 1)
            .map(|o| doc.resolve(o))
            .and_then(Object::as_array)
        {
            for (k, t) in list.as_chunks::<3>().0.iter().enumerate() {
                if let (Some(w1), Some(vx), Some(vy), Some(c)) = (
                    num(t.first()),
                    num(t.get(1)),
                    num(t.get(2)),
                    u32::try_from(k).ok().and_then(|k| first.checked_add(k)),
                ) {
                    out.push((c, c, w1, vx, vy));
                }
            }
            i += 2;
        } else if let (Some(last), Some(w1), Some(vx), Some(vy)) = (
            cid(items.get(i + 1)),
            num(items.get(i + 2)),
            num(items.get(i + 3)),
            num(items.get(i + 4)),
        ) {
            out.push((first, last.max(first), w1, vx, vy));
            i += 5;
        } else {
            break;
        }
    }
    out
}

/// One glyph's vertical-writing step, in text space (§9.2.4, §9.4.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalStep {
    /// `−v`: moves origin 1 (the current point) to origin 0 for painting.
    pub shift: (f64, f64),
    /// `ty = w1y/1000 · Tfs + Tc + Tw` (no `Th` in vertical writing).
    pub advance: f64,
}

/// The vertical step for `code`, or `None` when `font` writes horizontally.
#[must_use]
pub fn vertical_step(font: &LoadedFont, ts: &TextState, code: Code) -> Option<VerticalStep> {
    let FontKind::Composite(f) = &font.kind else {
        return None;
    };
    let metrics = f.vertical.as_ref()?;
    let (w1, vx, vy) = metrics.metrics(code.selector, font.width(code.selector));
    let tfs = f64::from(ts.font_size);
    let tw = if code.word_spacing_applies {
        ts.word_spacing
    } else {
        0.0
    };
    Some(VerticalStep {
        shift: (
            -f64::from(vx) / 1000.0 * tfs * f64::from(ts.horizontal_scale),
            -f64::from(vy) / 1000.0 * tfs,
        ),
        advance: f64::from(w1) / 1000.0 * tfs + f64::from(ts.char_spacing + tw),
    })
}

/// A `TJ` number's displacement `(tx, ty)`: subtracted from the vertical
/// coordinate in vertical writing, the horizontal one otherwise (§9.4.3).
#[must_use]
pub fn tj_adjustment(ts: &TextState, tj: f32) -> (f64, f64) {
    match ts.font.as_deref().map(|f| &f.kind) {
        Some(FontKind::Composite(f)) if f.vertical.is_some() => {
            (0.0, f64::from(-tj / 1000.0 * ts.font_size))
        }
        _ => (f64::from(ts.adjustment(tj)), 0.0),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)] // test assertions
mod tests {

    #[test]
    fn bundled_sjis_cmap_and_its_usecmap_child_resolve() {
        let h = named(b"90ms-RKSJ-H", MAX_USECMAP_DEPTH).expect("bundled");
        let cids: Vec<u32> = h.codes(b"A\x82\xa0").iter().map(|c| c.selector).collect();
        // 90ms-RKSJ-H sends single bytes to the proportional CIDs (231 + code - 0x20).
        assert_eq!(cids, vec![264, 843]);
        let v = named(b"90ms-RKSJ-V", MAX_USECMAP_DEPTH).expect("bundled, usecmap H");
        assert!(v.is_vertical());
        assert_eq!(v.codes(b"A").first().map(|c| c.selector), Some(264));
        assert!(
            named(b"90ms-RKSJ-V", 0).is_none(),
            "the usecmap link counts"
        );
        assert!(named(b"No-Such-CMap", MAX_USECMAP_DEPTH).is_none());
    }

    #[test]
    fn every_bundled_cmap_parses_within_the_bounds() {
        for name in pdfcer_cmap_data::names() {
            let cmap = named(name, MAX_USECMAP_DEPTH);
            assert!(cmap.is_some(), "{}", String::from_utf8_lossy(name));
        }
    }
    use super::*;

    fn cmap(body: &str) -> CidCmap {
        CidCmap::parse(body.as_bytes()).unwrap().0
    }

    fn selectors(m: &CidCmap, s: &[u8]) -> Vec<(u32, u32)> {
        m.codes(s).iter().map(|c| (c.value, c.selector)).collect()
    }

    #[test]
    fn codespace_matching_is_per_byte_not_numeric() {
        // §9.7.6.2: 0x85 0x20 is NOT in <8140> <9FFC> though 0x8520 lies
        // numerically between them.
        let m = cmap(
            "1 begincodespacerange <8140> <9FFC> endcodespacerange 1 begincidrange <8140> <9FFC> 100 endcidrange",
        );
        assert_eq!(selectors(&m, &[0x81, 0x41]), vec![(0x8141, 101)]);
        // Invalid: the partial match is the 2-byte range, so 2 bytes go to CID 0.
        assert_eq!(selectors(&m, &[0x85, 0x20]), vec![(0x8520, 0)]);
    }

    #[test]
    fn an_unmatched_first_byte_consumes_the_shortest_codes() {
        let m = cmap("2 begincodespacerange <A0> <A0> <8000> <8FFF> endcodespacerange");
        // 0x20 matches no range's first byte: the 1-byte range is shortest.
        assert_eq!(m.codes(&[0x20, 0x80, 0x01]).len(), 2);
        assert_eq!(selectors(&m, &[0x20, 0x80, 0x01])[1].0, 0x8001);
    }

    #[test]
    fn chars_then_ranges_then_notdef_then_cid_zero() {
        let m = cmap(
            "1 begincodespacerange <00> <FF> endcodespacerange \
             1 begincidchar <41> 7 endcidchar 1 begincidrange <50> <5F> 20 endcidrange \
             1 beginnotdefrange <60> <6F> 3 endnotdefrange",
        );
        assert_eq!(
            selectors(&m, b"AQe\x01"),
            vec![(0x41, 7), (0x51, 21), (0x65, 3), (1, 0)]
        );
        // §9.3.3: a single-byte code 32 is word-spaced under a CMap too.
        assert!(m.codes(b" ")[0].word_spacing_applies);
    }

    #[test]
    fn identity_keeps_its_odd_trailing_byte_reading() {
        let m = CidCmap::identity(false);
        assert_eq!(
            selectors(&m, &[0x00, 0x20, 0x01, 0xF4]),
            vec![(0x20, 0x20), (500, 500)]
        );
        assert!(!m.codes(&[0x00, 0x20])[0].word_spacing_applies);
        assert_eq!(selectors(&m, &[0xAB]), vec![(0xAB00, 0xAB00)]);
    }

    #[test]
    fn wmode_and_usecmap_are_read_from_the_file() {
        let (m, base) = CidCmap::parse(b"/WMode 1 def /Identity-H usecmap").unwrap();
        assert!(m.is_vertical());
        assert_eq!(base.as_deref(), Some(&b"Identity-H"[..]));
        assert!(CidCmap::parse(b"no mappings at all").is_none());
    }

    #[test]
    fn a_runaway_cmap_stops_at_the_entry_ceiling() {
        let mut body =
            String::from("1 begincodespacerange <00> <FF> endcodespacerange 300000 begincidchar ");
        for i in 0..MAX_CMAP_ENTRIES + 10 {
            body.push_str(&format!("<{:02X}> {} ", i % 256, i % 1000));
        }
        let m = cmap(&body);
        assert!(m.chars.len() <= 256 && m.codes(b"\x05").len() == 1);
    }
}
