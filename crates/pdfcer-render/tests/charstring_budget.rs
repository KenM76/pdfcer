//! A glyph whose subroutines fan out (each calling the next many times,
//! within the nesting limit of 10) is refused as `OverBudget` instead of
//! running `30^9` subroutines. Both fonts are built here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_render::font::program::{FontProgram, ProgramError};

/// A CFF INDEX with 4-byte offsets (TN5176 §5).
fn index(items: &[Vec<u8>]) -> Vec<u8> {
    if items.is_empty() {
        return vec![0, 0];
    }
    let mut out = u16::try_from(items.len()).unwrap().to_be_bytes().to_vec();
    out.push(4);
    let mut at = 1u32;
    out.extend_from_slice(&at.to_be_bytes());
    for item in items {
        at += u32::try_from(item.len()).unwrap();
        out.extend_from_slice(&at.to_be_bytes());
    }
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

fn int5(v: usize) -> Vec<u8> {
    let mut out = vec![29];
    out.extend_from_slice(&i32::try_from(v).unwrap().to_be_bytes());
    out
}

/// `levels` local subroutines, each calling the next `fan` times, and
/// glyph 1 calling the first. Subroutine numbers are biased by 107
/// (TN5177 §4.7), so subroutine `k` is pushed as `k - 107`, byte `k + 32`.
fn fanning_cff(levels: u8, fan: usize) -> Vec<u8> {
    let mut subrs: Vec<Vec<u8>> = (1..levels)
        .map(|next| {
            let mut body: Vec<u8> = (0..fan).flat_map(|_| [next + 32, 10]).collect();
            body.push(11);
            body
        })
        .collect();
    subrs.push(vec![11]);
    let charstrings = index(&[vec![14], vec![32, 10, 14]]);
    let header = [1, 0, 4, 1];
    let name = index(&[b"A".to_vec()]);
    let top_len = 2 + 1 + 8 + 17;
    let cs_at = header.len() + name.len() + top_len + 2 + 2;
    let private_at = cs_at + charstrings.len();
    let mut private = int5(6);
    private.push(19);
    let mut top = int5(cs_at);
    top.push(17);
    top.extend(int5(private.len()));
    top.extend(int5(private_at));
    top.push(18);
    let mut out = header.to_vec();
    out.extend(name);
    out.extend(index(&[top]));
    out.extend([0, 0, 0, 0]);
    out.extend(charstrings);
    out.extend(private);
    out.extend(index(&subrs));
    out
}

#[test]
fn a_fanning_cff_glyph_is_over_budget() {
    let data = fanning_cff(10, 30);
    let font = FontProgram::parse(&data).unwrap();
    assert_eq!(font.outline(1), Err(ProgramError::OverBudget(1)));
}

#[test]
fn a_shallow_cff_glyph_still_draws() {
    let data = fanning_cff(3, 30);
    let font = FontProgram::parse(&data).unwrap();
    assert_eq!(font.outline(1), Ok(None));
}

/// eexec / charstring encryption (Type 1 Font Format §7.1).
fn encrypt(plain: &[u8], mut r: u16) -> Vec<u8> {
    plain
        .iter()
        .map(|&p| {
            let c = p ^ u8::try_from(r >> 8).unwrap();
            r = (u16::from(c).wrapping_add(r))
                .wrapping_mul(52845)
                .wrapping_add(22719);
            c
        })
        .collect()
}

fn charstring(plain: &[u8]) -> Vec<u8> {
    encrypt(&[[0u8; 4].as_slice(), plain].concat(), 4330)
}

/// A Type 1 font (PFA, hex eexec) whose `A` glyph calls subroutine 0, and
/// whose `levels` subroutines each call the next `fan` times.
fn fanning_type1(levels: u8, fan: usize) -> Vec<u8> {
    let mut private = b"dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n/ND {noaccess def} executeonly def\n/NP {noaccess put} executeonly def\n/lenIV 4 def\n".to_vec();
    private.extend(format!("/Subrs {levels} array\n").bytes());
    for k in 0..levels {
        let mut body: Vec<u8> = if k + 1 < levels {
            (0..fan).flat_map(|_| [k + 1 + 139, 10]).collect()
        } else {
            Vec::new()
        };
        body.push(11);
        let enc = charstring(&body);
        private.extend(format!("dup {k} {} RD ", enc.len()).bytes());
        private.extend(enc);
        private.extend(b" NP\n");
    }
    private.extend(b"ND\n2 index /CharStrings 2 dict dup begin\n");
    for (name, body) in [
        (".notdef", vec![139, 139, 13, 14]),
        ("A", vec![139, 139, 13, 139, 10, 14]),
    ] {
        let enc = charstring(&body);
        private.extend(format!("/{name} {} RD ", enc.len()).bytes());
        private.extend(enc);
        private.extend(b" ND\n");
    }
    private.extend(b"end\nend\nreadonly put\nnoaccess put\ndup /FontName get exch definefont pop\nmark currentfile closefile\n");
    let mut out = b"%!PS-AdobeFont-1.0: Fan 001\n11 dict begin\n/FontName /Fan def\n/FontType 1 def\n/PaintType 0 def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/FontBBox {0 0 1000 1000} readonly def\n/Encoding StandardEncoding def\ncurrentdict end\ncurrentfile eexec\n".to_vec();
    let enc = encrypt(&[[0u8; 4].as_slice(), &private].concat(), 55665);
    for line in enc.chunks(32) {
        for b in line {
            out.extend(format!("{b:02x}").bytes());
        }
        out.push(b'\n');
    }
    for _ in 0..8 {
        out.extend([b'0'; 64]);
        out.push(b'\n');
    }
    out.extend(b"cleartomark\n");
    out
}

#[test]
fn a_fanning_type1_font_is_over_budget() {
    let data = fanning_type1(10, 10);
    let font = FontProgram::parse(&data).unwrap();
    let gid = font.glyph_for_name("A").unwrap();
    assert_eq!(font.outline(gid), Err(ProgramError::OverBudget(gid)));
}

#[test]
fn a_shallow_type1_font_still_draws() {
    let data = fanning_type1(3, 10);
    let font = FontProgram::parse(&data).unwrap();
    let gid = font.glyph_for_name("A").unwrap();
    assert_eq!(font.outline(gid), Ok(None));
}

/// A one-page PDF showing the over-budget glyph at 200 pt in `font`
/// embedded as `/FontFile` (Type 1, `A`) or `/FontFile3 /Type1C` (CFF,
/// whose glyph 1 is `space` in the default ISOAdobe charset).
fn page_showing_a(font: &[u8], cff: bool) -> pdfcer_render::RenderedPage {
    let (key, extra) = if cff {
        ("FontFile3", " /Subtype /Type1C")
    } else {
        ("FontFile", "")
    };
    let code = if cff { 32 } else { 65 };
    let content = format!("BT /F1 200 Tf 50 50 Td <{code:02x}> Tj ET").into_bytes();
    let objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Fan /FirstChar {code} /LastChar {code} /Widths [600] /FontDescriptor 6 0 R >>").into_bytes(),
        [format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(), &content, b"\nendstream"].concat(),
        format!("<< /Type /FontDescriptor /FontName /Fan /Flags 32 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 1000 /Descent 0 /CapHeight 700 /StemV 80 /{key} 7 0 R >>").into_bytes(),
        [format!("<< /Length {}{extra} >>\nstream\n", font.len()).as_bytes(), font, b"\nendstream"].concat(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    let doc = pdfcer_model::document::Document::from_bytes(out).unwrap();
    let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
    pdfcer_render::render_page(&doc, &pages[0], 1.0).unwrap()
}

/// Whether any pixel is not white.
fn inked(p: &pdfcer_render::RenderedPage) -> bool {
    p.pixmap
        .data()
        .chunks(4)
        .any(|px| px[..3] != [255, 255, 255])
}

#[test]
fn an_over_budget_glyph_is_drawn_as_a_notdef_box() {
    for (font, cff) in [(fanning_type1(10, 10), false), (fanning_cff(10, 30), true)] {
        let p = page_showing_a(&font, cff);
        assert_eq!(p.diagnostics.content_approximated, 1, "cff={cff}");
        assert_eq!(p.diagnostics.content_truncated, 0, "cff={cff}");
        assert!(inked(&p), "cff={cff}: the glyph must not be a gap");
        // The box is hollow: its centre (50 + 0.3 em, 50 + 0.35 em) is white.
        let px = p.pixmap.pixel(110, 300 - 120).unwrap();
        assert_eq!(
            (px.red(), px.green(), px.blue()),
            (255, 255, 255),
            "cff={cff}"
        );
    }
}
