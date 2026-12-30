//! ISO 32000-1 Table 170, `CA`: a reader does not apply it over an
//! appearance stream, and a regenerated appearance "may incorporate the CA
//! value into the stream's content". Every pdfcer verb that authors or
//! restyles a translucent annotation therefore draws the opacity into the
//! `/AP` itself, so the default render, the saved file and a flatten agree.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::{EditSession, MarkupOptions, OpacityAppearance};
use pdfcer_dimension::{DEFAULT_GROUP_ID, DimensionKind, StyleOverrides};
use pdfcer_forms::annot_author::restyle::{MarkupStyle, StyleEdit};
use pdfcer_forms::annot_author::{Color, MarkupSpec, StickyIcon, TextAnnotSpec, TextMarkupKind};
use pdfcer_forms::verbs::resize_options::ResizeOptions;
use pdfcer_model::document::Document;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::writer::SaveOptions;
use pdfcer_render::{RenderOptions, render_page_view, render_page_with};
use pdfcer_vector::{AxisConstraint, Point};

/// A white 100 x 100 page whose lower half is mid grey.
fn session() -> EditSession {
    EditSession::new(Document::from_bytes(pdf("", &[])).unwrap())
}

/// [`session`]'s file with `page` entries added to the page and `extra`
/// objects numbered from 5.
fn pdf(page: &str, extra: &[&str]) -> Vec<u8> {
    let content = "0.5 g 0 0 100 50 re f";
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << >> \
             /Contents 4 0 R {page} >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    bodies.extend(extra.iter().map(|b| (*b).to_owned()));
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

const BOX: Rect = Rect {
    llx: 20.0,
    lly: 20.0,
    urx: 80.0,
    ury: 80.0,
};

fn square() -> MarkupSpec {
    MarkupSpec::Square {
        rect: BOX,
        border: Some(Color::Rgb(0.0, 0.0, 1.0)),
        interior: Some(Color::Rgb(1.0, 0.0, 0.0)),
        border_width: 6.0,
        border_effect: None,
    }
}

fn highlight() -> MarkupSpec {
    MarkupSpec::TextMarkup {
        kind: TextMarkupKind::Highlight,
        quads: vec![pdfcer_annot::style::Quad {
            ul: (20.0, 80.0),
            ur: (80.0, 80.0),
            ll: (20.0, 20.0),
            lr: (80.0, 20.0),
        }],
        color: Color::Rgb(1.0, 0.0, 0.0),
    }
}

fn sticky() -> TextAnnotSpec {
    TextAnnotSpec::Sticky {
        rect: Rect {
            llx: 30.0,
            lly: 30.0,
            urx: 70.0,
            ury: 70.0,
        },
        icon: StickyIcon::Comment,
        contents: "note".to_owned(),
        color: Color::Rgb(1.0, 0.0, 0.0),
        open: false,
    }
}

fn free_text() -> TextAnnotSpec {
    TextAnnotSpec::FreeText {
        rect: BOX,
        text: "half".to_owned(),
        font: pdfcer_fonts::fontdata::Std14::Helvetica,
        font_size: 20.0,
        color: pdfcer_fonts::vartext::TextColor::Rgb(0.0, 0.0, 1.0),
        quadding: pdfcer_fonts::vartext::Quadding::Left,
        multiline: false,
        border: Some(Color::Rgb(1.0, 0.0, 0.0)),
        border_width: 6.0,
        frame: Default::default(),
    }
}

fn linear() -> DimensionKind {
    DimensionKind::Linear {
        a: Point::new(20.0, 30.0),
        b: Point::new(80.0, 30.0),
        constraint: AxisConstraint::Horizontal,
        offset: 30.0,
        text_along: 0.0,
        extension_gap: [None; 2],
    }
}

fn at(opacity: f64) -> MarkupOptions {
    MarkupOptions {
        opacity: Some(opacity),
        ..MarkupOptions::default()
    }
}

/// The page as the default render draws the open session.
fn shown(s: &EditSession) -> Vec<u8> {
    let page = s.pages().unwrap()[0].clone();
    render_page_view(&s.view(), &page, 2.0)
        .unwrap()
        .pixmap
        .data()
        .to_vec()
}

fn saved_bytes(s: &EditSession) -> Vec<u8> {
    s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0
}

/// The saved file reopened and rendered under the default.
fn reopened(s: &EditSession) -> Vec<u8> {
    let doc = Document::from_bytes(saved_bytes(s)).unwrap();
    let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
    render_page_with(&doc, &pages[0], 2.0, &RenderOptions::default())
        .unwrap()
        .pixmap
        .data()
        .to_vec()
}

fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
}

/// `over` composited at `alpha` onto `under`, per channel.
fn composite(under: &[u8], over: &[u8], alpha: f64) -> Vec<u8> {
    under
        .iter()
        .zip(over)
        .map(|(u, o)| (f64::from(*u) * (1.0 - alpha) + f64::from(*o) * alpha).round() as u8)
        .collect()
}

/// The three properties every translucent look must hold: it is the opaque
/// look composited once at `alpha` (not opaque, not `alpha` squared), the
/// saved file renders as the session did, and a flatten changes nothing.
fn holds(name: &str, bare: &[u8], opaque: &[u8], mut translucent: EditSession, alpha: f64) {
    assert!(
        max_diff(bare, opaque) > 60,
        "{name}: the opaque look paints"
    );
    let got = shown(&translucent);
    let once = max_diff(&got, &composite(bare, opaque, alpha));
    assert!(once <= 3, "{name}: painted once at {alpha}, off by {once}");
    assert!(
        max_diff(&got, opaque) > 20,
        "{name}: the look must not be opaque"
    );
    assert!(
        max_diff(&got, &composite(bare, opaque, alpha * alpha)) > 10,
        "{name}: the look must not be faded twice"
    );
    assert_eq!(got, reopened(&translucent), "{name}: save and reopen");
    let out = translucent
        .annotations_mut()
        .flatten_annotations(0, None)
        .unwrap();
    assert!(out.flattened >= 1, "{name}: flattened");
    let flat = max_diff(&got, &shown(&translucent));
    assert!(flat <= 1, "{name}: the flatten is off by {flat}");
}

/// The annotation `id` and its `/AP /N` stream as saved.
fn saved_look(s: &EditSession, id: ObjId) -> (Dict, Dict, Vec<u8>) {
    let doc = Document::from_bytes(saved_bytes(s)).unwrap();
    let Object::Dict(annot) = doc.get(id).unwrap().value.clone() else {
        panic!("not a dict");
    };
    let Object::Dict(ap) = doc.resolve(annot.get(b"AP").unwrap()).clone() else {
        panic!("no /AP");
    };
    let Object::Stream(st) = doc.resolve(ap.get(b"N").unwrap()) else {
        panic!("no /N");
    };
    let raw = st.data_span.slice(doc.bytes()).unwrap();
    let data = pdfcer_model::filters::decode_stream(&st.dict, raw).unwrap();
    (annot, st.dict.clone(), data)
}

fn ca(annot: &Dict) -> Option<f64> {
    annot.get(b"CA").and_then(Object::as_number)
}

fn bare() -> Vec<u8> {
    shown(&session())
}

#[test]
fn an_authored_markup_draws_its_opacity_into_the_appearance() {
    for (name, spec) in [("square", square()), ("highlight", highlight())] {
        let mut opaque = session();
        opaque.annotations_mut().add_markup(0, &spec).unwrap();
        let mut half = session();
        let id = half
            .annotations_mut()
            .add_markup_with(0, &spec, &at(0.5))
            .unwrap();
        assert_eq!(ca(&saved_look(&half, id).0), Some(0.5), "{name}: /CA kept");
        holds(name, &bare(), &shown(&opaque), half, 0.5);
    }
}

/// A highlight multiplies with the page under it; the opacity must not turn
/// that into a plain wash. Red multiplied onto mid grey is dark red.
#[test]
fn a_translucent_highlight_still_multiplies() {
    let mut s = session();
    s.annotations_mut()
        .add_markup_with(0, &highlight(), &at(0.5))
        .unwrap();
    let px = shown(&s);
    // Device row 140 of 200 is in the grey half, column 100 inside the quad.
    let i = (140 * 200 + 100) * 4;
    let got = [px[i], px[i + 1], px[i + 2]];
    // Half of grey (128) plus half of red x grey (128, 0, 0).
    for (g, want) in got.iter().zip([128u8, 64, 64]) {
        assert!(g.abs_diff(want) <= 3, "multiplied at half alpha: {got:?}");
    }
}

#[test]
fn an_opaque_markup_is_authored_as_before() {
    for spec in [square(), highlight()] {
        let mut plain = session();
        let a = plain.annotations_mut().add_markup(0, &spec).unwrap();
        let mut one = session();
        let b = one
            .annotations_mut()
            .add_markup_with(0, &spec, &at(1.0))
            .unwrap();
        let (_, plain_dict, plain_data) = saved_look(&plain, a);
        let (_, one_dict, one_data) = saved_look(&one, b);
        assert_eq!((&plain_dict, &plain_data), (&one_dict, &one_data));
        assert!(!plain_dict.contains_key(b"Group"), "no group at opacity 1");
        assert!(!plain_data.windows(6).any(|w| w == b"pdfceG"));
        // One appearance stream, not a wrapper and a group form.
        let objects = |s: &EditSession| {
            let bytes = saved_bytes(s);
            bytes.windows(7).filter(|w| w == b" 0 obj\n").count()
        };
        assert_eq!(objects(&plain), objects(&one));
        assert_eq!(a, b);
    }
}

#[test]
fn a_restyle_redraws_the_appearance_at_the_new_opacity() {
    let mut opaque = session();
    opaque.annotations_mut().add_markup(0, &square()).unwrap();
    let opaque_px = shown(&opaque);

    let mut s = session();
    let id = s.annotations_mut().add_markup(0, &square()).unwrap();
    let style = |a: f64| MarkupStyle {
        opacity: Some(StyleEdit::Set(a)),
        ..MarkupStyle::default()
    };
    s.annotations_mut()
        .set_markup_style(id, &style(0.5))
        .unwrap();
    let got = shown(&s);
    assert!(max_diff(&got, &composite(&bare(), &opaque_px, 0.5)) <= 3);
    s.annotations_mut()
        .set_markup_style(id, &style(0.25))
        .unwrap();
    let got = shown(&s);
    assert!(max_diff(&got, &composite(&bare(), &opaque_px, 0.25)) <= 3);
    assert_eq!(got, reopened(&s));
    s.annotations_mut()
        .set_markup_style(id, &style(1.0))
        .unwrap();
    assert_eq!(shown(&s), opaque_px, "opaque again");
    let (_, dict, data) = saved_look(&s, id);
    assert!(!dict.contains_key(b"Group") && !data.windows(6).any(|w| w == b"pdfceG"));

    s.annotations_mut()
        .set_markup_style(id, &style(0.5))
        .unwrap();
    holds("restyled", &bare(), &opaque_px, s, 0.5);
}

#[test]
fn set_annot_opacity_redraws_the_appearance_and_undo_restores_its_bytes() {
    let mut opaque = session();
    opaque.annotations_mut().add_markup(0, &square()).unwrap();
    let opaque_px = shown(&opaque);

    let mut s = session();
    let id = s.annotations_mut().add_markup(0, &square()).unwrap();
    let before = saved_look(&s, id);
    let depth = s.history().undo_depth();
    let change = s
        .annotations_mut()
        .set_annot_opacity(id, StyleEdit::Set(0.5))
        .unwrap();
    assert_eq!(change.appearance, OpacityAppearance::Drawn);
    assert_eq!(s.history().undo_depth(), depth + 1, "one undo entry");
    let half = saved_look(&s, id);
    assert_ne!(half.2, before.2, "the appearance was redrawn");
    assert!(max_diff(&shown(&s), &composite(&bare(), &opaque_px, 0.5)) <= 3);

    let change = s
        .annotations_mut()
        .set_annot_opacity(id, StyleEdit::Set(0.25))
        .unwrap();
    assert_eq!(change.appearance, OpacityAppearance::Drawn);
    assert!(max_diff(&shown(&s), &composite(&bare(), &opaque_px, 0.25)) <= 3);
    assert_eq!(shown(&s), reopened(&s));

    s.history_mut().undo();
    assert_eq!(saved_look(&s, id), half, "undo restores the 0.5 look");
    s.history_mut().undo();
    assert_eq!(saved_look(&s, id), before, "undo restores the opaque look");
    assert_eq!(shown(&s), opaque_px);

    s.annotations_mut()
        .set_annot_opacity(id, StyleEdit::Set(0.5))
        .unwrap();
    holds("set_annot_opacity", &bare(), &opaque_px, s, 0.5);
}

#[test]
fn a_resize_keeps_the_opacity_in_the_regenerated_appearance() {
    let resize = |s: &mut EditSession, id: ObjId| {
        s.annotations_mut()
            .resize_annotation(id, (20.0, 20.0), 0.5, 0.5, &ResizeOptions::default())
            .unwrap();
    };
    let mut opaque = session();
    let id = opaque.annotations_mut().add_markup(0, &square()).unwrap();
    resize(&mut opaque, id);
    let mut half = session();
    let id = half
        .annotations_mut()
        .add_markup_with(0, &square(), &at(0.5))
        .unwrap();
    resize(&mut half, id);
    holds("resized", &bare(), &shown(&opaque), half, 0.5);
}

#[test]
fn a_sticky_note_draws_its_opacity_into_the_icon() {
    let mut opaque = session();
    opaque
        .annotations_mut()
        .add_text_annotation(0, &sticky())
        .unwrap();
    let mut half = session();
    let id = half
        .annotations_mut()
        .add_text_annotation_with(0, &sticky(), &at(0.5))
        .unwrap();
    assert_eq!(ca(&saved_look(&half, id).0), Some(0.5));
    holds("sticky", &bare(), &shown(&opaque), half, 0.5);
}

#[test]
fn a_free_text_draws_its_opacity_into_the_appearance() {
    let mut opaque = session();
    opaque
        .annotations_mut()
        .add_text_annotation(0, &free_text())
        .unwrap();
    let mut half = session();
    let id = half
        .annotations_mut()
        .add_text_annotation_with(0, &free_text(), &at(0.5))
        .unwrap();
    assert_eq!(ca(&saved_look(&half, id).0), Some(0.5));
    holds("free text", &bare(), &shown(&opaque), half, 0.5);
}

#[test]
fn a_ce_dimension_draws_its_opacity_into_the_appearance() {
    let mut opaque = session();
    opaque
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, linear())
        .unwrap();
    let opaque_px = shown(&opaque);

    let mut half = session();
    let (annot, dim) = half
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, linear())
        .unwrap();
    let before = saved_look(&half, annot);
    let style = StyleOverrides {
        opacity: Some(0.5),
        ..StyleOverrides::default()
    };
    half.dimensions_mut()
        .set_dimension_style(dim, style)
        .unwrap();
    assert_eq!(ca(&saved_look(&half, annot).0), Some(0.5));

    half.history_mut().undo();
    assert_eq!(saved_look(&half, annot), before, "undo restores the look");
    half.dimensions_mut()
        .set_dimension_style(dim, style)
        .unwrap();
    holds("ce dimension", &bare(), &opaque_px, half, 0.5);
}

/// A foreign appearance with `/CA` on the dictionary is counted as not
/// applied; one pdfcer drew at that opacity is not.
#[test]
fn the_render_counts_ca_it_did_not_apply() {
    let mut s = session();
    s.annotations_mut()
        .add_markup_with(0, &square(), &at(0.5))
        .unwrap();
    let page = s.pages().unwrap()[0].clone();
    let own = render_page_view(&s.view(), &page, 1.0).unwrap();
    assert_eq!(own.diagnostics.annotations_opacity_not_applied, 0);

    // `/CA` beside an opaque appearance, as another producer leaves it.
    let look = "<< /Type /XObject /Subtype /Form /BBox [0 0 60 60] /Length 23 >>\n\
                stream\n1 0 0 rg 0 0 60 60 re f\nendstream";
    let annot = |ca: &str| {
        format!(
            "<< /Type /Annot /Subtype /Square /Rect [20 20 80 80] /F 4 {ca} /AP << /N 6 0 R >> >>"
        )
    };
    let render = |ca: &str| {
        let bytes = pdf("/Annots [5 0 R]", &[&annot(ca), look]);
        let doc = Document::from_bytes(bytes).unwrap();
        let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
        render_page_with(&doc, &pages[0], 2.0, &RenderOptions::default()).unwrap()
    };
    let (plain, faded) = (render(""), render("/CA 0.5"));
    assert_eq!(plain.diagnostics.annotations_opacity_not_applied, 0);
    assert_eq!(faded.diagnostics.annotations_opacity_not_applied, 1);
    assert_eq!(
        faded.pixmap.data(),
        plain.pixmap.data(),
        "the count paints nothing"
    );
}
