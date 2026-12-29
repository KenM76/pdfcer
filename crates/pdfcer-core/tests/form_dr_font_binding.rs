//! A regenerated field appearance draws with the document's own `/DR` font
//! when that font is not standard-14, rather than a Helvetica stand-in.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::EditSession;
use pdfcer_fonts::vartext::TextColor;
use pdfcer_forms::forms;
use pdfcer_forms::verbs::author_spec::{FieldAppearance, NewPushButton};
use pdfcer_forms::verbs::field_edit_types::FieldEdit;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::Rect;

fn assemble(bodies: &[String]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A one-field form whose `/DA` names `da_key`. `/DR` `/Font` carries
/// `/F1` (a WinAnsi Calibri, object 5), `/F2` (the same face with
/// `/Differences` and no `/Widths`, object 6), `/Helv` (standard-14,
/// object 7), `/F3` (codes 65 and 72 swapped by `/Differences`, with
/// `/Widths`, object 8), `/F4` (`/MacRomanEncoding`, object 9) and `/F5`
/// (`/F3` flagged Symbolic, object 10).
fn session(da_key: &str) -> EditSession {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] \
         /DR << /Font << /F1 5 0 R /F2 6 0 R /Helv 7 0 R /F3 8 0 R /F4 9 0 R /F5 10 0 R >> >> /DA (/Helv 0 Tf 0 g) >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>".to_owned(),
        format!(
            "<< /FT /Tx /T (t) /Type /Annot /Subtype /Widget /P 3 0 R \
             /Rect [20 50 200 72] /Q 1 /DA (/{da_key} 12 Tf 0 g) >>"
        ),
        "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
         /Encoding /WinAnsiEncoding /FirstChar 72 /LastChar 72 /Widths [1000] \
         /FontDescriptor << /MissingWidth 250 /Ascent 900 /Descent -200 >> >>"
            .to_owned(),
        "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
         /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /B] >> >>"
            .to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
         /Encoding /WinAnsiEncoding >>"
            .to_owned(),
        "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
         /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /H 72 /A] >> \
         /FirstChar 65 /LastChar 72 /Widths [500 0 0 0 0 0 0 1000] \
         /FontDescriptor << /MissingWidth 250 >> >>"
            .to_owned(),
        "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
         /Encoding /MacRomanEncoding /FirstChar 142 /LastChar 142 /Widths [600] \
         /FontDescriptor << /MissingWidth 250 >> >>"
            .to_owned(),
        "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
         /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /H 72 /A] >> \
         /FirstChar 65 /LastChar 72 /Widths [500 0 0 0 0 0 0 1000] \
         /FontDescriptor << /MissingWidth 250 /Flags 4 >> >>"
            .to_owned(),
    ];
    EditSession::new(Document::from_bytes(assemble(&bodies)).expect("fixture parses"))
}

/// The `/Resources` `/Font` entry `key` of the field's `/AP` `/N`.
fn ap_font(s: &EditSession, key: &[u8]) -> Object {
    let g = s.graph();
    let Object::Dict(field) = g.resolve(&Object::Reference(ObjId::new(4, 0))).clone() else {
        panic!("field is not a dictionary");
    };
    let ap: Dict = field
        .get(b"AP")
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .cloned()
        .expect("/AP");
    let Some(Object::Stream(n)) = ap.get(b"N").map(|o| g.resolve(o).clone()) else {
        panic!("no /AP /N stream");
    };
    n.dict
        .get(b"Resources")
        .and_then(Object::as_dict)
        .and_then(|r| r.get(b"Font"))
        .and_then(Object::as_dict)
        .and_then(|f| f.get(key))
        .cloned()
        .unwrap_or_else(|| panic!("no /Font entry {}", String::from_utf8_lossy(key)))
}

#[test]
fn a_winansi_dr_font_is_the_font_the_appearance_draws_with() {
    let mut s = session("F1");
    s.forms_mut().fill_text_field("t", "Hi").unwrap();
    assert_eq!(
        ap_font(&s, b"F1"),
        Object::Reference(ObjId::new(5, 0)),
        "the appearance drew /F1 with a stand-in, not the document's Calibri"
    );
}

#[test]
fn a_font_with_differences_keeps_the_standard_14_stand_in() {
    // The generator writes WinAnsi codes; under /Differences those would
    // select other glyphs, so the document's font is not used.
    let mut s = session("F2");
    s.forms_mut().fill_text_field("t", "Hi").unwrap();
    assert!(
        matches!(ap_font(&s, b"F2"), Object::Dict(_)),
        "a re-encoded font was bound to WinAnsi bytes"
    );
}

#[test]
fn a_standard_14_dr_font_is_unchanged() {
    let mut s = session("Helv");
    s.forms_mut().fill_text_field("t", "Hi").unwrap();
    assert!(matches!(ap_font(&s, b"Helv"), Object::Dict(_)));
}

/// The push-button route redraws through its own builder; it binds too.
#[test]
fn a_push_button_caption_draws_with_the_dr_font() {
    let mut s = session("F1");
    s.forms_mut()
        .add_push_button(
            &NewPushButton::new(
                0,
                "Go",
                Rect {
                    llx: 20.0,
                    lly: 100.0,
                    urx: 120.0,
                    ury: 124.0,
                },
                "Send",
            )
            .declining_tooltip(),
        )
        .unwrap();
    s.forms_mut()
        .edit_field(
            "Go",
            &FieldEdit::new().with_appearance(FieldAppearance::resource(
                "F1",
                12.0,
                TextColor::Gray(0.0),
            )),
        )
        .unwrap();
    let g = s.graph();
    let button = forms::parse_acroform(&g)
        .unwrap()
        .fields
        .into_iter()
        .find(|f| f.fully_qualified_name == "Go")
        .unwrap();
    let ap = g
        .resolved(button.widgets[0].id)
        .as_dict()
        .and_then(|d| d.get(b"AP"))
        .map(|o| g.resolve(o).clone())
        .expect("/AP");
    let Some(Object::Stream(n)) = ap
        .as_dict()
        .and_then(|d| d.get(b"N"))
        .map(|o| g.resolve(o).clone())
    else {
        panic!("no /AP /N stream");
    };
    let font = n
        .dict
        .get(b"Resources")
        .and_then(Object::as_dict)
        .and_then(|r| r.get(b"Font"))
        .and_then(Object::as_dict)
        .and_then(|f| f.get(b"F1"))
        .cloned();
    assert_eq!(font, Some(Object::Reference(ObjId::new(5, 0))));
}

/// The first `Tm` x origin in the field's `/AP` `/N`.
fn first_x(s: &EditSession) -> f64 {
    first_tm(s, 4)
}

/// Operand `i` of the first `Tm` in the field's `/AP` `/N`.
fn first_tm(s: &EditSession, i: usize) -> f64 {
    let g = s.graph();
    let Object::Dict(field) = g.resolve(&Object::Reference(ObjId::new(4, 0))).clone() else {
        panic!("field is not a dictionary");
    };
    let n = field
        .get(b"AP")
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get(b"N"))
        .map(|o| g.resolve(o).clone());
    let Some(Object::Stream(n)) = n else {
        panic!("no /AP /N stream");
    };
    let body =
        String::from_utf8_lossy(s.view().slice(n.data_span).unwrap_or_default()).into_owned();
    let tm = body
        .lines()
        .find(|l| l.ends_with(" Tm"))
        .unwrap_or_else(|| panic!("no Tm in {body}"));
    tm.split(' ').nth(i).unwrap().parse().unwrap()
}

/// A bound font is also measured with its own `/Widths`: centring "HA" in
/// the 180 pt box uses H = 1000 (`/Widths`) and A = 250 (`/MissingWidth`,
/// A lying outside `FirstChar..=LastChar`), not Helvetica's 722 + 667.
#[test]
fn a_bound_font_is_laid_out_with_its_own_widths() {
    let mut s = session("F1");
    s.forms_mut().fill_text_field("t", "HA").unwrap();
    let x = first_x(&s);
    let want = (180.0 - 12.0 * 1.25) / 2.0;
    assert!(
        (x - want).abs() < 1e-6,
        "centred at {x}, want {want}: measured with Helvetica, not /Widths"
    );
}

/// A bound font's single line is centred by its own `/Ascent` (900) and
/// `/Descent` (-200) — (22 - 10.8 + 2.4) / 2 — not Helvetica's 718 / 207.
#[test]
fn a_bound_font_places_its_baseline_with_its_own_ascent() {
    let mut s = session("F1");
    s.forms_mut().fill_text_field("t", "HA").unwrap();
    let y = first_tm(&s, 5);
    let want = (22.0 - 900.0 * 12.0 / 1000.0 + 200.0 * 12.0 / 1000.0) / 2.0;
    assert!(
        (y - want).abs() < 1e-6,
        "baseline at {y}, want {want}: Helvetica's ascent, not /Ascent"
    );
}

/// The shown string of the first `Tj` in the field's `/AP` `/N`.
fn first_tj(s: &EditSession) -> Vec<u8> {
    let g = s.graph();
    let Object::Dict(field) = g.resolve(&Object::Reference(ObjId::new(4, 0))).clone() else {
        panic!("field is not a dictionary");
    };
    let n = field
        .get(b"AP")
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get(b"N"))
        .map(|o| g.resolve(o).clone());
    let Some(Object::Stream(n)) = n else {
        panic!("no /AP /N stream");
    };
    let body = s.view().slice(n.data_span).unwrap_or_default().to_vec();
    let tj = body.windows(2).position(|w| w == b"Tj").expect("a Tj");
    let close = body[..tj]
        .iter()
        .rposition(|&b| b == b')')
        .expect("a string");
    let open = body[..close]
        .iter()
        .rposition(|&b| b == b'(')
        .expect("a string");
    body[open + 1..close].to_vec()
}

/// A font whose `/Differences` moves glyphs draws with its own codes: "HA"
/// is written as the codes that show H and A in THIS font (65, 72) and
/// measured by them (H = 500, A = 1000).
#[test]
fn a_font_with_differences_and_widths_draws_with_its_own_codes() {
    let mut s = session("F3");
    s.forms_mut().fill_text_field("t", "HA").unwrap();
    assert_eq!(ap_font(&s, b"F3"), Object::Reference(ObjId::new(8, 0)));
    assert_eq!(
        first_tj(&s),
        b"AH",
        "WinAnsi codes written into a re-encoded font"
    );
    let want = (180.0 - 12.0 * 1.5) / 2.0;
    assert!((first_x(&s) - want).abs() < 1e-6, "{}", first_x(&s));
}

/// A MacRoman font: an e-acute is written as MacRoman's 0x8E, not WinAnsi's
/// 0xE9.
#[test]
fn a_mac_roman_font_draws_with_mac_roman_codes() {
    let mut s = session("F4");
    s.forms_mut().fill_text_field("t", "\u{e9}").unwrap();
    assert_eq!(ap_font(&s, b"F4"), Object::Reference(ObjId::new(9, 0)));
    let shown = first_tj(&s);
    assert!(
        shown == [0x8E] || shown == b"\\216",
        "{shown:?}: not MacRoman's code for e-acute"
    );
}

/// A symbolic font ignores `/Encoding` (§9.6.6.4), so its codes cannot be
/// read from objects; it keeps the stand-in.
#[test]
fn a_symbolic_font_keeps_the_standard_14_stand_in() {
    let mut s = session("F5");
    s.forms_mut().fill_text_field("t", "HA").unwrap();
    assert!(matches!(ap_font(&s, b"F5"), Object::Dict(_)));
}

/// A one-field form whose `/DA` names `/F1`, a `/Type0` font (object 5)
/// built from `font` with its `/ToUnicode` stream at object 6. The CMap
/// maps codes 0x0003 → space, 0x0024 → A, 0x002B → H and 0x0022 → ?.
fn composite_session(font: &str) -> EditSession {
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
                4 beginbfchar <0003> <0020> <0024> <0041> <002B> <0048> <0022> <003F> endbfchar\n\
                endcmap end end";
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] \
         /DR << /Font << /F1 5 0 R >> >> /DA (/F1 0 Tf 0 g) >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R] >>".to_owned(),
        "<< /FT /Tx /T (t) /Type /Annot /Subtype /Widget /P 3 0 R \
         /Rect [20 50 200 72] /Q 1 /DA (/F1 12 Tf 0 g) >>"
            .to_owned(),
        font.to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{cmap}\nendstream",
            cmap.len() + 1
        ),
    ];
    EditSession::new(Document::from_bytes(assemble(&bodies)).expect("fixture parses"))
}

/// A horizontal Identity-H composite font: H (CID 43) is 1000 wide by
/// `/W`'s list form, A (CID 36) 250 by its range form, everything else
/// `/DW` 500.
fn identity_h(encoding: &str, descendant_extra: &str, to_unicode: bool) -> String {
    format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /Calibri /Encoding /{encoding} {} \
         /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Calibri \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
         /W [43 [1000] 36 36 250] /DW 500 {descendant_extra} \
         /FontDescriptor << /Ascent 900 /Descent -200 >> >>] >>",
        if to_unicode { "/ToUnicode 6 0 R" } else { "" }
    )
}

/// `first_tj`'s literal-string bytes with the writer's `\ddd` and `\c`
/// escapes undone.
fn unescape(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\\' {
            let oct: Vec<u8> = raw[i + 1..]
                .iter()
                .take(3)
                .take_while(|b| (b'0'..=b'7').contains(b))
                .copied()
                .collect();
            if oct.is_empty() {
                out.push(raw[i + 1]);
                i += 2;
            } else {
                out.push(oct.iter().fold(0u8, |a, d| a * 8 + (d - b'0')));
                i += 1 + oct.len();
            }
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    out
}

/// A `/Type0` `/Identity-H` font draws with its own two-byte codes, read
/// back through `/ToUnicode`, and is measured with its descendant's `/W`.
#[test]
fn an_identity_h_composite_font_draws_with_two_byte_codes() {
    let mut s = composite_session(&identity_h("Identity-H", "", true));
    let out = s.forms_mut().fill_text_field("t", "HA").unwrap();
    assert_eq!(ap_font(&s, b"F1"), Object::Reference(ObjId::new(5, 0)));
    assert_eq!(unescape(&first_tj(&s)), [0x00, 0x2B, 0x00, 0x24]);
    assert_eq!(out.unencodable_chars, 0);
    let want = (180.0 - 12.0 * 1.25) / 2.0;
    assert!(
        (first_x(&s) - want).abs() < 1e-6,
        "centred at {}, want {want}: not measured with /W",
        first_x(&s)
    );
    let y = first_tm(&s, 5);
    let want = (22.0 - 900.0 * 12.0 / 1000.0 + 200.0 * 12.0 / 1000.0) / 2.0;
    assert!((y - want).abs() < 1e-6, "baseline {y}, want {want}");
}

/// A character the `/ToUnicode` CMap cannot produce is written as the code
/// for `?` and counted, never dropped silently.
#[test]
fn a_composite_font_counts_an_unmapped_character() {
    let mut s = composite_session(&identity_h("Identity-H", "", true));
    let out = s.forms_mut().fill_text_field("t", "HZ").unwrap();
    assert_eq!(unescape(&first_tj(&s)), [0x00, 0x2B, 0x00, 0x22]);
    assert_eq!(out.unencodable_chars, 1);
}

/// Composite fonts whose codes or metrics cannot be read keep the stand-in:
/// a vertical CMap, no `/ToUnicode`, and vertical descendant metrics.
#[test]
fn an_unreadable_composite_font_keeps_the_standard_14_stand_in() {
    for font in [
        identity_h("Identity-V", "", true),
        identity_h("Identity-H", "", false),
        identity_h("Identity-H", "/DW2 [880 -1000]", true),
        identity_h("Identity-H", "/W2 [43 [-1000 500 880]]", true),
    ] {
        let mut s = composite_session(&font);
        s.forms_mut().fill_text_field("t", "HA").unwrap();
        assert!(matches!(ap_font(&s, b"F1"), Object::Dict(_)), "{font}");
    }
}
