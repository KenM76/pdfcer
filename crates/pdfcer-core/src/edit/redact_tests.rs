//! The redaction session tests: marks made through `EditSession` and the
//! saved result; the session-free unit tests live in `pdfcer_redact`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_cmp
)] // tests

use crate::edit::EditSession;
use crate::test_pdf::{be, contains};
use pdfcer_fonts::vartext::Quadding;
use pdfcer_model::content::{ContentStream, ContentTokenKind};
use pdfcer_model::document::Document;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_model::writer::SaveOptions;
use pdfcer_redact::*;
use pdfcer_text::text_extract::{self, ExtractOptions};

mod carriers;
mod image;
mod overlay;
mod session;
mod shared;
mod vector;

/// Assemble a classic single-page PDF from body strings (objects
/// `1..=n`), computing a correct xref table. Object 1 must be the
/// catalog.
fn assemble(bodies: &[&str], extra_trailer: &str) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let n = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {n} /Root 1 0 R {extra_trailer} >>\nstartxref\n{xref_at}\n%%EOF\n"
        )
        .as_bytes(),
    );
    buf
}

/// A page whose content shows "SECRET PUBLIC" in one `Tj`, in
/// standard-14 Helvetica (accurate AFM widths, so advance preservation
/// is exact). `SECRET ` is what we redact; ` PUBLIC` must survive in
/// place.
fn redactable_pdf() -> Vec<u8> {
    let content = b"BT /F1 24 Tf 20 100 Td (SECRET PUBLIC) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        ],
        "",
    )
}

/// Decode every content stream of a document into one blob (for the
/// absence assertion over decoded bytes).
fn all_decoded_content(doc: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    let pages = page_tree::pages(doc).unwrap();
    for page in &pages {
        if let Ok(cs) = ContentStream::from_page(&doc.view(), page) {
            out.extend_from_slice(&cs.buf);
        }
    }
    out
}

/// Mark "SECRET" by search, save, reload — the state apply operates on.
fn mark_and_save(input: &[u8]) -> Vec<u8> {
    mark_and_save_text(input, "SECRET")
}

/// [`mark_and_save`] for a fixture whose page says something else
/// (`Pass 282.0`).
///
/// Split out rather than parameterising the original because "SECRET" is
/// load-bearing in a dozen existing assertions and threading a literal
/// through every call site would have been a bigger diff than the Pass.
fn mark_and_save_text(input: &[u8], needle: &str) -> Vec<u8> {
    let doc = Document::from_bytes(input.to_vec()).unwrap();
    let mut session = EditSession::new(doc);
    let ids = session
        .redaction_mut()
        .mark_redactions_by_search(needle, false)
        .unwrap();
    assert!(!ids.is_empty(), "search should have found {needle}");
    let (bytes, _) = session
        .to_incremental_bytes(&SaveOptions::identity())
        .unwrap();
    bytes
}

/// The device-space x of the first glyph whose character is `ch`.
fn first_glyph_x(doc: &Document, ch: char) -> Option<f32> {
    let text = text_extract::extract_document(doc, &ExtractOptions::default()).ok()?;
    for page in &text.pages {
        for run in &page.runs {
            for g in &run.glyphs {
                let start = g.text_start as usize;
                let seg = run.text.get(start..start + g.text_len as usize)?;
                if seg.starts_with(ch) {
                    return Some(g.x);
                }
            }
        }
    }
    None
}

/// Assemble a classic PDF from BINARY bodies (an image stream cannot be
/// a `&str`). Same shape as [`assemble`] otherwise.
fn assemble_bytes(bodies: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let n = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

fn stream_body(dict_entries: &str, data: &[u8]) -> Vec<u8> {
    let mut b = format!("<< {dict_entries} /Length {} >>\nstream\n", data.len()).into_bytes();
    b.extend_from_slice(data);
    b.extend_from_slice(b"\nendstream");
    b
}

/// A one-page document: `content` painted with `/Im1` bound to object 5
/// (`image`) plus, optionally, a Helvetica `/F1` (object 6) and object 7.
fn image_pdf(content: &[u8], image: Vec<u8>, extra: Vec<Vec<u8>>) -> Vec<u8> {
    let mut bodies = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] \
           /Resources << /XObject << /Im1 5 0 R >> /Font << /F1 6 0 R >> >> \
           /Contents 4 0 R >>"
            .to_vec(),
        stream_body("", content),
        image,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    bodies.extend(extra);
    assemble_bytes(&bodies)
}

/// A 4×4 8-bit DeviceGray image, every sample 0x20 (dark, so a clear to paper 0xFF shows), no filter.
fn gray_4x4() -> Vec<u8> {
    stream_body(
        "/Type /XObject /Subtype /Image /Width 4 /Height 4 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray",
        &[0x20; 16],
    )
}

/// Mark the given rectangles on page 0 and save incrementally.
fn mark_rects(pdf: Vec<u8>, rects: &[[f64; 4]]) -> Vec<u8> {
    let doc = Document::from_bytes(pdf).unwrap();
    let mut session = EditSession::new(doc);
    for r in rects {
        let spec = pdfcer_forms::annot_author::RedactSpec {
            quads: vec![pdfcer_forms::annot_author::Quad::from_rect(
                Rect::from_corners(r[0], r[1], r[2], r[3]),
            )],
            fill: None,
            overlay_text: None,
            quadding: pdfcer_fonts::vartext::Quadding::Left,
        };
        session.redaction_mut().add_redaction(0, &spec).unwrap();
    }
    let (marked, _) = session
        .to_incremental_bytes(&SaveOptions::identity())
        .unwrap();
    marked
}

/// The page's `/XObject` resources of the saved output, resolved, plus
/// the page content bytes.
fn output_page(bytes: &[u8]) -> (Document, Dict, Vec<u8>) {
    let doc = Document::from_bytes(bytes.to_vec()).unwrap();
    let pages = page_tree::pages(&doc).unwrap();
    let page = &pages[0];
    let xobjects = page
        .resources
        .get(b"XObject")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    let content = ContentStream::from_page(&doc.view(), page).unwrap().buf;
    (doc, xobjects, content)
}

/// Decode the image object `id` of `doc` to its raw samples and size.
fn decode_object(doc: &Document, id: ObjId) -> (Vec<u8>, u32, u32, Dict) {
    let Some(Object::Stream(s)) = doc.get(id).map(|io| &io.value) else {
        panic!("{id:?} is not a stream");
    };
    let view = doc.view();
    let raw = view.slice(s.data_span).unwrap();
    let coded = pdfcer_image_codec::decode_image_view(&view, &s.dict, raw, false).unwrap();
    let w = s.dict.get(b"Width").and_then(Object::as_int).unwrap() as u32;
    let h = s.dict.get(b"Height").and_then(Object::as_int).unwrap() as u32;
    (coded.samples, w, h, s.dict.clone())
}

fn carrier_action(report: &RedactionReport, name: &str) -> CarrierAction {
    report
        .carriers
        .iter()
        .find(|c| c.carrier == name)
        .map(|c| c.action)
        .unwrap()
}

/// An image whose samples pdfcer cannot decode: JBIG2 with garbage.
fn undecodable_image() -> Vec<u8> {
    stream_body(
        "/Type /XObject /Subtype /Image /Width 4 /Height 4 /BitsPerComponent 1 \
         /ColorSpace /DeviceGray /Filter /JBIG2Decode",
        b"not a jbig2 stream at all",
    )
}

/// A one-page 300x200 PDF whose resources name `/Sh1` = `shading`.
fn shading_page(content: &[u8], shading: Vec<u8>) -> Vec<u8> {
    let bodies = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] \
           /Resources << /Shading << /Sh1 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream_body("", content),
        shading,
        b"<< >>".to_vec(),
    ];
    assemble_bytes(&bodies)
}

/// The body of an object stream holding `objects` (§7.5.7 layout: the
/// `N` pairs, then the values at `/First`).
fn objstm_body_local(objects: &[(u32, &str)]) -> String {
    let mut header = String::new();
    let mut body = String::new();
    for (num, text) in objects {
        header.push_str(&format!("{num} {} ", body.len()));
        body.push_str(text);
        body.push(' ');
    }
    let first = header.len();
    let data = format!("{header}{body}");
    format!(
        "<< /Type /ObjStm /N {} /First {first} /Length {} >>\nstream\n{data}\nendstream",
        objects.len(),
        data.len(),
    )
}

/// A PDF whose page tree, page dict and `/Info` dict live **compressed
/// inside an object stream** (obj 6), reached via a cross-reference
/// stream (obj 7). The `/Info` carries "SECRET" — the vector that would
/// survive verbatim inside the untouched container if decomposition
/// were not performed.
fn build_objstm_pdf() -> Vec<u8> {
    let content = b"BT /F1 24 Tf 20 100 Td (SECRET PUBLIC) Tj ET";
    let cstream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    let objstm = objstm_body_local(&[
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
        ),
        (8, "<< /Title (SECRET dossier) /Author (Nobody) >>"),
    ]);
    let file_objs: Vec<(u32, String)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
        (4, cstream),
        (
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ),
        (6, objstm),
    ];
    let mut buf = b"%PDF-1.5\n".to_vec();
    let mut offsets: Vec<(u32, usize)> = Vec::new();
    for (num, body) in &file_objs {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_num = 7u32;
    let xref_at = buf.len();
    offsets.push((xref_num, xref_at));
    let size = 9u32;
    let mut data = Vec::new();
    for num in 0..size {
        let (t, f2, f3): (u64, u64, u64) = if num == 0 {
            (0, 0, 65535)
        } else if let Some((_, off)) = offsets.iter().find(|(n, _)| *n == num) {
            (1, *off as u64, 0)
        } else {
            match num {
                2 => (2, 6, 0),
                3 => (2, 6, 1),
                8 => (2, 6, 2),
                _ => (0, 0, 0),
            }
        };
        data.extend(be(t, 1));
        data.extend(be(f2, 4));
        data.extend(be(f3, 2));
    }
    let dict = format!(
        "<< /Type /XRef /Size {size} /W [1 4 2] /Root 1 0 R /Info 8 0 R /Length {} >>",
        data.len()
    );
    buf.extend_from_slice(format!("{xref_num} 0 obj\n{dict}\nstream\n").as_bytes());
    buf.extend_from_slice(&data);
    buf.extend_from_slice(b"\nendstream\nendobj\n");
    buf.extend_from_slice(format!("startxref\n{xref_at}\n%%EOF\n").as_bytes());
    buf
}

/// A one-page document carrying a hand-built `/Redact` mark over the
/// text, with `extra` spliced into the annotation dictionary.
///
/// Hand-built rather than authored through `build_redact_mark` on
/// purpose: these tests are about what APPLY does with the entries it
/// finds in a file, including combinations pdfcer's own authoring
/// cannot currently produce (`/RO`, `/Repeat`, `/OverlayText` with no
/// `/DA`). Driving the reader from the writer would make the pair
/// agree with each other while both disagreed with Table 192.
fn pdf_with_redact_mark(extra: &str) -> Vec<u8> {
    let content = b"BT /F1 24 Tf 20 100 Td (SECRET PUBLIC) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R \
             /Annots [6 0 R] >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            &format!(
                "<< /Type /Annot /Subtype /Redact /Rect [20 95 200 125] \
                 /QuadPoints [20 125 200 125 20 95 200 95] {extra} >>"
            ),
        ],
        "",
    )
}

fn apply_marked(extra: &str) -> (Vec<u8>, RedactionReport) {
    let doc = Document::from_bytes(pdf_with_redact_mark(extra)).unwrap();
    apply_redactions(&doc, &SaveOptions::identity()).unwrap()
}

fn text_stream(content: &str) -> String {
    format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

/// Two pages over shared content streams, a `/Redact` mark over
/// "SECRET" on the pages listed in `marked` (1-based).
fn shared_contents_pdf(page1: &str, page2: &str, marked: &[usize]) -> Vec<u8> {
    let annots = |n: usize| {
        if marked.contains(&n) {
            format!("/Annots [{} 0 R]", 7 + n)
        } else {
            String::new()
        }
    };
    let page = |n: usize, contents: &str| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents {contents} {} >>",
            annots(n)
        )
    };
    let mark = "<< /Type /Annot /Subtype /Redact /Rect [15 90 115 125] >>";
    assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 7 0 R] /Count 2 >>",
            &page(1, page1),
            &text_stream("BT /F1 24 Tf 20 100 Td (SECRET PUBLIC) Tj ET"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            &text_stream("BT /F1 12 Tf 20 20 Td (HEADER) Tj ET"),
            &page(2, page2),
            mark,
            mark,
        ],
        "",
    )
}

fn page_content(doc: &Document, index: usize) -> Vec<u8> {
    let pages = page_tree::pages(doc).unwrap();
    ContentStream::from_page(&doc.view(), &pages[index])
        .unwrap()
        .buf
}
