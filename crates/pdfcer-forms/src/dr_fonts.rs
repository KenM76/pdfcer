//! The AcroForm `/DR` font resources a field appearance is laid out and
//! drawn with (ISO 32000-1 §12.7.2 Table 224, §12.7.3.3), and the quarter-turn
//! matrix for a widget's `/MK /R` (§12.5.6.19). Shared by the edit session's
//! redraw and the session-free widget drawing in [`crate::widget_draw`].

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use pdfcer_fonts::fontdata::Std14;
use pdfcer_fonts::vartext::CidCodes;
use pdfcer_fonts::vartext::FontResource;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::view::DocumentView;

/// The form-XObject `/Matrix` for a quarter-turn widget rotation, or `None`
/// for an unrotated (or non-quarter-turn) one (`Pass 177.0`).
///
/// `quarter` is the rotation already reduced into `[0, 360)`.
///
/// # The sense is COUNTERCLOCKWISE, and that is not the obvious choice
///
/// ISO 32000-1 §12.5.6.19 Table 189 (= ISO 32000-2 Table 192), the `/R` entry,
/// verbatim: *"The number of degrees by which the widget annotation shall be
/// rotated **counterclockwise** relative to the page. The value shall be a
/// multiple of 90. Default value: 0."*
///
/// The page object's `/Rotate` (§7.7.3.3 Table 30) is word-for-word parallel
/// — *"the number of degrees by which the page shall be rotated **clockwise**
/// when displayed or printed. The value shall be a multiple of 90. Default
/// value: 0."* — and **the direction word is the only difference between the
/// two sentences.** The standard flags the clash exactly once, on the
/// transition dictionary's `/Di` row, nowhere near either of them.
///
/// So the matrices below are §8.3.4's rotation matrix `[cos q, sin q, -sin q,
/// cos q, 0, 0]` used **unnegated**. §8.3.4 is itself counterclockwise
/// (*"rotating the coordinate system axes by an angle q counter clockwise"*)
/// and is literally [`pdfcer_geom::geometry::Matrix::rotate`], so `/MK /R` and pdfcer's
/// internal angle already agree. **Anyone who "fixes" a sign here is
/// remembering page rotation.**
///
/// # No translation component, and why none is needed
///
/// §12.5.5 step (b) computes the matrix that maps the *transformed appearance
/// box* — the upright box bounding the `/BBox` corners after `/Matrix` — onto
/// `/Rect`. That step supplies the translation, and the scale too. A rotated
/// `/BBox` lands with negative coordinates (a quarter turn of `[0 0 h w]`
/// spans `x` from `-w` to `0`); step (b) slides it into place. Adding a
/// translation here would be applied twice.
pub const fn quarter_turn_matrix(quarter: i64) -> Option<[f64; 6]> {
    match quarter {
        90 => Some([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]),
        180 => Some([-1.0, 0.0, 0.0, -1.0, 0.0, 0.0]),
        270 => Some([0.0, -1.0, 1.0, 0.0, 0.0, 0.0]),
        // 0 -- and any non-quarter-turn value a non-conforming file might
        // carry. Emitting nothing for `0` is what keeps an unrotated
        // appearance dict byte-identical to every earlier build's (R34); a
        // non-multiple of 90 is refused at the verb, so reaching here means a
        // file stated one, and honouring it with a free-angle matrix would
        // distort the field rather than report the file's non-conformance.
        _ => None,
    }
}

/// The [`FontResource`] set the variable-text generator resolves a
/// field `/DA` font name against, from the AcroForm `/DR` `/Font`
/// (§12.7.2 / §12.7.3.3).
///
/// Each `/DR` `/Font` entry maps a resource name to a font dictionary;
/// pdfcer resolves its `/BaseFont` to a standard-14 face (the Base-14
/// generator's remit — an embedded/CID form font is not laid out by this
/// path, and its name simply falls through to the Helvetica default). A
/// synthetic `Helv → Helvetica` entry is always included so the common
/// `/DA /Helv …` resolves even when a producer omitted `/DR`.
///
/// Reads any view, so a field lays out exactly as a redraw would without
/// a session.
pub fn dr_fonts_of(graph: &impl ObjectGraph, view: &DocumentView<'_>) -> Vec<FontResource> {
    let mut out = vec![FontResource {
        name: b"Helv".to_vec(),
        font: Std14::Helvetica,
        widths: None,
        ascent: None,
        descent: None,
        codes: None,
        cid: None,
    }];
    let dr_font = dr_font_dict(graph);
    if let Some(fonts) = dr_font {
        for (name, val) in fonts.iter() {
            let fd = graph.resolve(val).as_dict();
            let base = fd
                .and_then(|fd| fd.get(b"BaseFont"))
                .and_then(Object::as_name)
                .and_then(|n| pdfcer_fonts::fontdata::basefont_to_std14(n.as_bytes()))
                .unwrap_or(Std14::Helvetica);
            // Measured with the font's own `/Widths` exactly when
            // `bind_dr_fonts` will draw with it, so layout and glyphs
            // come from one font.
            let bound = fd.filter(|fd| dr_font_is_bindable(graph, fd));
            let widths = bound.and_then(|fd| simple_font_widths(graph, fd));
            let codes = bound.and_then(|fd| simple_font_codes(graph, fd));
            let cid = fd
                .and_then(|fd| composite_font_codes(view, fd))
                .map(Box::new);
            let metric = |key: &[u8]| {
                if cid.is_some() {
                    fd.and_then(|fd| composite_descendant(graph, fd))
                        .and_then(|d| font_metric(graph, &d, key))
                } else {
                    bound.and_then(|fd| font_metric(graph, fd, key))
                }
            };
            let ascent = metric(b"Ascent");
            let descent = metric(b"Descent");
            let nm = name.as_bytes().to_vec();
            if !out.iter().any(|r| r.name == nm) {
                out.push(FontResource {
                    name: nm,
                    font: base,
                    widths,
                    ascent,
                    descent,
                    codes,
                    cid,
                });
            }
        }
    }
    out
}

/// The AcroForm `/DR /Font` dictionary (§12.7.2 Table 224), if any.
pub fn dr_font_dict(graph: &impl ObjectGraph) -> Option<Dict> {
    graph
        .catalog_dict()
        .and_then(|c| c.get(b"AcroForm").map(|o| graph.resolve(o)))
        .and_then(Object::as_dict)
        .and_then(|af| af.get(b"DR").map(|o| graph.resolve(o)))
        .and_then(Object::as_dict)
        .and_then(|dr| dr.get(b"Font").map(|o| graph.resolve(o)))
        .and_then(Object::as_dict)
        .cloned()
}

/// Point a regenerated appearance's `/Resources` `/Font` entries at the
/// document's own `/DR` fonts where those are not standard-14.
///
/// The generator writes a standard-14 font dictionary for every face it
/// lays out with; for a `/DR` font such as an embedded TrueType that made
/// the field draw in Helvetica. The `/DR` object is used instead when it
/// is a simple font (§9.6) whose encoding is `/WinAnsiEncoding` with no
/// `/Differences` — the code set the generator writes — so the glyphs
/// are the document's. Any other encoding keeps the standard-14 stand-in,
/// because the generator's bytes would select the wrong glyphs.
pub fn bind_dr_fonts_of(graph: &impl ObjectGraph, view: &DocumentView<'_>, ap_dict: &mut Dict) {
    let Some(dr_fonts) = dr_font_dict(graph) else {
        return;
    };
    let Some(Object::Dict(mut res)) = ap_dict.get(b"Resources").cloned() else {
        return;
    };
    let Some(Object::Dict(mut fonts)) = res.get(b"Font").cloned() else {
        return;
    };
    for (key, slot) in &mut fonts.0 {
        let Some(raw) = dr_fonts.get(key.as_bytes()) else {
            continue;
        };
        if graph.resolve(raw).as_dict().is_some_and(|fd| {
            dr_font_is_bindable(graph, fd) || composite_font_codes(view, fd).is_some()
        }) {
            *slot = raw.clone();
        }
    }
    res.insert(Name::from(b"Font"), Object::Dict(fonts));
    ap_dict.insert(Name::from(b"Resources"), Object::Dict(res));
}

/// Whether a `/DR` font can be drawn in place of its standard-14
/// stand-in: a simple font (§9.6) that is not standard-14, and either
/// encoded `/WinAnsiEncoding` with no `/Differences` (the generator's own
/// bytes), or carrying a code table [`simple_font_codes`] can read
/// and its own `/Widths` to measure those codes with.
pub fn dr_font_is_bindable(graph: &impl ObjectGraph, fd: &Dict) -> bool {
    let simple = fd
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_some_and(|n| matches!(n.as_bytes(), b"Type1" | b"TrueType" | b"MMType1"));
    let standard = fd
        .get(b"BaseFont")
        .and_then(Object::as_name)
        .and_then(|n| pdfcer_fonts::fontdata::basefont_to_std14(n.as_bytes()))
        .is_some();
    let winansi = match fd.get(b"Encoding").map(|o| graph.resolve(o)) {
        Some(Object::Name(n)) => n.as_bytes() == b"WinAnsiEncoding",
        Some(Object::Dict(e)) => {
            e.get(b"Differences").is_none()
                && e.get(b"BaseEncoding")
                    .and_then(Object::as_name)
                    .is_some_and(|n| n.as_bytes() == b"WinAnsiEncoding")
        }
        _ => false,
    };
    simple
        && !standard
        && (winansi
            || (simple_font_codes(graph, fd).is_some() && simple_font_widths(graph, fd).is_some()))
}

/// A simple font's code→character table from its own `/Encoding`
/// (§9.6.6.1 Table 114): a named `/WinAnsiEncoding`, `/MacRomanEncoding`
/// or `/StandardEncoding` base, with any `/Differences` over it, each
/// glyph name mapped through the AGL.
///
/// `None` — so the field keeps its standard-14 stand-in — when:
/// - the encoding is plain `/WinAnsiEncoding` (the generator's own codes
///   already; no table needed);
/// - there is no named base: the implicit base of an embedded font is its
///   program's built-in encoding, which is not readable from objects;
/// - the descriptor's Symbolic flag is set (Table 123 bit 3): a symbolic
///   TrueType ignores `/Encoding` (§9.6.6.4);
/// - code 32 is not space or code 63 is not `?`: line wrapping breaks at
///   code 32 and an unencodable character is written as `?`.
pub fn simple_font_codes(graph: &impl ObjectGraph, fd: &Dict) -> Option<Box<[Option<char>; 256]>> {
    use pdfcer_fonts::fontdata::{BaseEncoding, encoding_glyph_name, glyph_name_to_unicode};
    let symbolic = fd
        .get(b"FontDescriptor")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Flags"))
        .map(|o| graph.resolve(o))
        .and_then(Object::as_int)
        .is_some_and(|f| f & 4 != 0);
    if symbolic {
        return None;
    }
    let encoding = fd.get(b"Encoding").map(|o| graph.resolve(o))?;
    let (base, differences) = match encoding {
        Object::Name(n) => (n.as_bytes().to_vec(), None),
        Object::Dict(d) => (
            d.get(b"BaseEncoding")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_name)?
                .as_bytes()
                .to_vec(),
            d.get(b"Differences")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_array),
        ),
        _ => return None,
    };
    let base = match base.as_slice() {
        b"WinAnsiEncoding" if differences.is_none() => return None,
        b"WinAnsiEncoding" => BaseEncoding::WinAnsi,
        b"MacRomanEncoding" => BaseEncoding::MacRoman,
        b"StandardEncoding" => BaseEncoding::Standard,
        _ => return None,
    };
    let mut names: [Option<Vec<u8>>; 256] = std::array::from_fn(|c| {
        u8::try_from(c)
            .ok()
            .and_then(|c| encoding_glyph_name(base, c))
            .map(|n| n.as_bytes().to_vec())
    });
    // "an integer sets the current code, each following name assigns and
    // increments"; a name before any integer is skipped.
    let mut cur: Option<usize> = None;
    for item in differences.into_iter().flatten() {
        match graph.resolve(item) {
            Object::Integer(v) => cur = usize::try_from(*v).ok(),
            Object::Name(n) => {
                if let Some(code) = cur {
                    if let Some(slot) = names.get_mut(code) {
                        *slot = Some(n.as_bytes().to_vec());
                    }
                    cur = code.checked_add(1);
                }
            }
            _ => {}
        }
    }
    let codes: Box<[Option<char>; 256]> = Box::new(std::array::from_fn(|c| {
        names
            .get(c)
            .and_then(Option::as_deref)
            .and_then(|n| std::str::from_utf8(n).ok())
            .and_then(glyph_name_to_unicode)
    }));
    (codes.get(32) == Some(&Some(' ')) && codes.get(63) == Some(&Some('?'))).then_some(codes)
}

/// A simple font's advance widths by code: `Widths[code - FirstChar]`,
/// else `/FontDescriptor` `/MissingWidth` (default 0) — §9.6.2.1
/// Table 111, §9.8.1 Table 122. `None` when `/Widths` or `/FirstChar`
/// is absent or malformed.
pub fn simple_font_widths(graph: &impl ObjectGraph, fd: &Dict) -> Option<Box<[u16; 256]>> {
    let first = fd
        .get(b"FirstChar")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_int)?;
    let widths = fd
        .get(b"Widths")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)?;
    let number = |o: &Object| match graph.resolve(o) {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    };
    let missing = fd
        .get(b"FontDescriptor")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"MissingWidth"))
        .and_then(number)
        .unwrap_or(0.0);
    let clamp = |w: f64| w.round().clamp(0.0, f64::from(u16::MAX)) as u16;
    let mut out = Box::new([clamp(missing); 256]);
    for (i, w) in widths.iter().enumerate() {
        let Some(code) = i64::try_from(i)
            .ok()
            .and_then(|i| usize::try_from(first + i).ok())
        else {
            continue;
        };
        if let (Some(slot), Some(w)) = (out.get_mut(code), number(w)) {
            *slot = clamp(w);
        }
    }
    Some(out)
}

/// A font's `/FontDescriptor` `/Ascent` (§9.8.1 Table 122), rounded;
/// `None` when absent, not a number, or not positive (a zero or negative
/// ascent would put the baseline at or above the box top).
/// The code table a `/Type0` `/DR` font is drawn with (§9.7), or
/// `None` so the field keeps its standard-14 stand-in.
///
/// Bound only when every piece the generator needs is readable:
/// `/Encoding /Identity-H` (two-byte codes, code = CID, §9.7.5.2; a
/// vertical or predefined CMap is not), a horizontal descendant CIDFont,
/// and a `/ToUnicode` CMap (§9.10.3) from which each character maps back
/// to exactly one code (R110 — a character two codes produce is left out
/// and so written as unencodable) that names U+0020 (line wrapping
/// breaks there). Widths come from the descendant's `/W`, else `/DW`,
/// default 1000 (§9.7.4.3 Table 117).
pub fn composite_font_codes(view: &DocumentView<'_>, fd: &Dict) -> Option<CidCodes> {
    use pdfcer_text::text_extract::cmap::ToUnicodeCMap;
    let name = |d: &Dict, k: &[u8]| {
        d.get(k)
            .map(|o| view.resolve(o))
            .and_then(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
    };
    if name(fd, b"Subtype").as_deref() != Some(b"Type0")
        || name(fd, b"Encoding").as_deref() != Some(b"Identity-H")
    {
        return None;
    }
    let descendant = composite_descendant(view, fd)?;
    let Object::Stream(stream) = view.resolve(fd.get(b"ToUnicode")?) else {
        return None;
    };
    let raw = view.slice(stream.data_span)?;
    let decoded = pdfcer_model::filters::decode_stream(&stream.dict, raw).ok()?;
    let inverse = ToUnicodeCMap::parse(&decoded).partial_inverse().ok()?;
    let codes: std::collections::BTreeMap<char, u16> = inverse
        .unambiguous
        .into_iter()
        .filter_map(|(ch, code)| u16::try_from(code).ok().map(|c| (ch, c)))
        .collect();
    if !codes.contains_key(&' ') {
        return None;
    }
    let number = |o: &Object| match view.resolve(o) {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    };
    let to_width = |w: f64| (w.max(0.0).round().min(f64::from(u16::MAX))) as u16;
    let default_width = descendant
        .get(b"DW")
        .and_then(number)
        .map_or(1000, to_width);
    let mut widths = std::collections::BTreeMap::new();
    if let Some(items) = descendant
        .get(b"W")
        .map(|o| view.resolve(o))
        .and_then(Object::as_array)
    {
        // `c [w1 … wn]` or `cfirst clast w` (§9.7.4.3). Only codes the
        // table can write are kept, so a malicious range cannot
        // allocate more than 65,536 entries.
        let mut i = 0usize;
        while let Some(first) = items
            .get(i)
            .and_then(number)
            .filter(|f| *f >= 0.0 && *f <= f64::from(u16::MAX))
        {
            let first = first as u32;
            match items.get(i + 1).map(|o| view.resolve(o)) {
                Some(Object::Array(list)) => {
                    for (k, w) in list.iter().enumerate() {
                        let Some(cid) = u32::try_from(k)
                            .ok()
                            .and_then(|k| first.checked_add(k))
                            .and_then(|c| u16::try_from(c).ok())
                        else {
                            break;
                        };
                        if let Some(w) = number(w) {
                            widths.insert(cid, to_width(w));
                        }
                    }
                    i += 2;
                }
                Some(last) => {
                    let (Some(last), Some(w)) = (number(last), items.get(i + 2).and_then(number))
                    else {
                        break;
                    };
                    let last = last.clamp(0.0, f64::from(u16::MAX)) as u32;
                    for cid in codes
                        .values()
                        .filter(|&&c| (first..=last).contains(&u32::from(c)))
                    {
                        widths.insert(*cid, to_width(w));
                    }
                    i += 3;
                }
                None => break,
            }
        }
    }
    Some(CidCodes::new(codes, widths, default_width))
}

/// A `/Type0` font's single descendant CIDFont dictionary (§9.7.6.1
/// Table 119), when it is horizontal: a `/W2` or `/DW2` means vertical
/// metrics, which the generator does not lay out.
pub fn composite_descendant(graph: &impl ObjectGraph, fd: &Dict) -> Option<Dict> {
    let arr = graph.resolve(fd.get(b"DescendantFonts")?).as_array()?;
    let d = graph.resolve(arr.first()?).as_dict()?;
    (d.get(b"W2").is_none() && d.get(b"DW2").is_none()).then(|| d.clone())
}

/// A `/FontDescriptor` `/Ascent` or `/Descent` (Table 122) as a positive
/// glyph-space magnitude. `/Descent` is negative by convention, so its sign
/// is dropped; an `/Ascent` below 1 is unusable.
pub fn font_metric(graph: &impl ObjectGraph, fd: &Dict, key: &[u8]) -> Option<u16> {
    let v = match fd
        .get(b"FontDescriptor")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|d| d.get(key))
        .map(|o| graph.resolve(o))?
    {
        Object::Integer(i) => *i as f64,
        Object::Real(r) => *r,
        _ => return None,
    };
    let v = if key == b"Descent" { v.abs() } else { v };
    (v >= 1.0).then(|| v.round().min(f64::from(u16::MAX)) as u16)
}
