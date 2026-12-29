//! Request X125: fading an image or form again reuses the engine's own
//! `q /pdfcerGS<n> gs … Q` wrapper instead of nesting another one, an
//! opacity already in force is refused, and fading back to the opacity
//! outside the wrapper takes the wrapper out.

use pdfcer_core::edit::EditSession;
use pdfcer_model::document::Document;
use pdfcer_model::object::Object;
use pdfcer_model::writer::SaveOptions;
use pdfcer_vector::outcome::PaintRefusalReason;
use pdfcer_vector::{ImageObject, Matrix, StrokeStyle, VectorObject, decompose_page};

const IMAGE: &str = "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 \
                     /ColorSpace /DeviceGray /Length 1 >>\nstream\nA\nendstream";

/// One page drawing `content`, with `/Im1` an image, `/Fm1` a form drawing a
/// filled square, and `ext_gstate` (the inside of its dictionary) as the page's
/// `/ExtGState`.
fn fixture(content: &str, ext_gstate: &str) -> Vec<u8> {
    let form = "0 0 10 10 re f\n";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /XObject \
             << /Im1 5 0 R /Fm1 6 0 R >> /ExtGState << {ext_gstate} >> >> /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        IMAGE.to_owned(),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length {} >>\nstream\n\
             {form}endstream",
            form.len()
        ),
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = offsets.len() + 1;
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

/// Objects: 0 image XObject, 1 form, 2 inline image, 3 stroked path.
const PAGE: &str = "q 50 0 0 50 0 0 cm /Im1 Do Q\nq 1 0 0 1 60 0 cm /Fm1 Do Q\n\
                    q 10 0 0 10 0 60 cm BI /W 1 /H 1 /BPC 8 /CS /G ID A EI Q\n\
                    0 0 m 10 10 l S";

fn session(content: &str, ext_gstate: &str) -> EditSession {
    EditSession::new(Document::from_bytes(fixture(content, ext_gstate)).unwrap())
}

fn saved(s: &EditSession) -> Document {
    Document::from_bytes(s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0).unwrap()
}

fn page_content(s: &EditSession) -> String {
    let doc = saved(s);
    let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
    let content_ref = Object::Reference(pages[0].contents[0]);
    let Object::Stream(st) = doc.resolve(&content_ref) else {
        panic!("no content stream");
    };
    let raw = st.data_span.slice(doc.bytes()).unwrap();
    String::from_utf8_lossy(&pdfcer_model::filters::decode_stream(&st.dict, raw).unwrap())
        .into_owned()
}

/// The page's `/ExtGState` names after a save.
fn gs_names(s: &EditSession) -> Vec<String> {
    let doc = saved(s);
    let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
    let res = &pages[0].resources;
    let Some(Object::Dict(gs)) = res.get(b"ExtGState").map(|o| doc.resolve(o)) else {
        return Vec::new();
    };
    gs.iter()
        .map(|(k, _)| String::from_utf8_lossy(k.as_bytes()).into_owned())
        .collect()
}

fn image(s: &EditSession, i: usize) -> ImageObject {
    let doc = saved(s);
    let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
    let objs = decompose_page(&doc.view(), &pages[0], Matrix::IDENTITY)
        .unwrap()
        .objects;
    match &objs[i] {
        VectorObject::Image(img) => img.clone(),
        other => panic!("object {i} is not an image: {other:?}"),
    }
}

/// Operator counts in `content`: `q`, `Q`, `gs`.
fn counts(content: &str) -> (usize, usize, usize) {
    let words: Vec<&str> = content.split_ascii_whitespace().collect();
    let n = |w: &str| words.iter().filter(|&&x| x == w).count();
    (n("q"), n("Q"), n("gs"))
}

fn fade(a: f64) -> StrokeStyle {
    StrokeStyle {
        fill_alpha: Some(a),
        ..StrokeStyle::default()
    }
}

fn set(s: &mut EditSession, objs: &[usize], a: f64) -> pdfcer_vector::outcome::PaintOutcome {
    s.objects_mut()
        .set_object_stroke_style(0, objs, &fade(a))
        .unwrap()
}

/// Acceptance 1: two fades leave one wrapper, naming the second state.
#[test]
fn a_second_fade_renames_the_wrappers_gs() {
    let mut s = session(PAGE, "");
    let base = counts(PAGE);
    set(&mut s, &[0, 1, 2], 0.5);
    let out = set(&mut s, &[0, 1, 2], 0.75);
    assert_eq!(out.changed, vec![0, 1, 2]);
    let content = page_content(&s);
    assert_eq!(
        counts(&content),
        (base.0 + 3, base.1 + 3, base.2 + 3),
        "{content}"
    );
    assert!(
        content.contains("cm q /pdfcerGS2 gs /Im1 Do Q Q"),
        "{content}"
    );
    assert!(
        content.contains("cm q /pdfcerGS2 gs /Fm1 Do Q Q"),
        "{content}"
    );
    assert!(content.contains("cm q /pdfcerGS2 gs BI"), "{content}");
    assert!(!content.contains("pdfcerGS1"), "{content}");
    for i in 0..3 {
        assert!((image(&s, i).fill_alpha - 0.75).abs() < 1e-6, "{i}");
    }
}

/// Acceptance 2: the opacity in force is refused and nothing is committed.
#[test]
fn the_opacity_in_force_is_refused_as_unchanged() {
    let mut s = session(PAGE, "");
    let out = set(&mut s, &[0], 1.0);
    assert!(out.changed.is_empty());
    assert_eq!(out.refused[0].reason, PaintRefusalReason::Unchanged);
    assert!(!s.history().can_undo());

    set(&mut s, &[0, 2], 0.5);
    let before = page_content(&s);
    let out = set(&mut s, &[0, 2], 0.5);
    assert!(out.changed.is_empty());
    assert_eq!(out.refused.len(), 2);
    assert!(
        out.refused
            .iter()
            .all(|r| r.reason == PaintRefusalReason::Unchanged)
    );
    assert_eq!(page_content(&s), before);
    assert_eq!(counts(&before).2, 2, "{before}");
    s.history_mut().undo().unwrap();
    assert_eq!(page_content(&s), PAGE);
}

/// Acceptance 3: 0.5, 0.75, then 1.0 restores the page content byte for byte
/// and adds no state for the last step.
#[test]
fn fading_back_to_opaque_restores_the_original_content() {
    let mut s = session(PAGE, "");
    set(&mut s, &[0, 1, 2], 0.5);
    set(&mut s, &[0, 1, 2], 0.75);
    let out = set(&mut s, &[0, 1, 2], 1.0);
    assert_eq!(out.changed, vec![0, 1, 2]);
    assert_eq!(page_content(&s), PAGE);
    assert!(gs_names(&s).is_empty(), "{:?}", gs_names(&s));
    for i in 0..3 {
        assert_eq!(image(&s, i).fill_alpha, 1.0, "{i}");
    }
    s.history_mut().undo().unwrap();
    assert!(page_content(&s).contains("/pdfcerGS2 gs /Im1 Do Q"));
    assert_eq!(gs_names(&s), vec!["pdfcerGS2"]);
    s.history_mut().redo().unwrap();
    assert_eq!(page_content(&s), PAGE);
}

/// Acceptance 4: a translucent state outside the wrapper the engine did not
/// write makes 1.0 a `/ca 1` state, not an unwrap.
#[test]
fn a_translucent_outer_state_makes_opaque_a_new_state() {
    let page = "q /Half gs q 50 0 0 50 0 0 cm /Im1 Do Q Q";
    let mut s = session(page, "/Half << /ca 0.5 >>");
    assert!((image(&s, 0).fill_alpha - 0.5).abs() < 1e-6);
    set(&mut s, &[0], 0.25);
    let out = set(&mut s, &[0], 1.0);
    assert_eq!(out.changed, vec![0]);
    let content = page_content(&s);
    assert!(
        content.contains("cm q /pdfcerGS2 gs /Im1 Do Q Q Q"),
        "{content}"
    );
    assert_eq!(counts(&content), (3, 3, 2), "{content}");
    assert_eq!(image(&s, 0).fill_alpha, 1.0);
}

/// Acceptance 5: a wrapper holding the user's own operators keeps them; only
/// its `gs` operand changes or goes.
#[test]
fn user_operators_in_the_wrapper_are_kept() {
    let page = "q 50 0 0 50 0 0 cm /pdfcerGS1 gs /Im1 Do Q";
    let mut s = session(page, "/pdfcerGS1 << /Type /ExtGState /ca 0.5 >>");
    set(&mut s, &[0], 0.75);
    let content = page_content(&s);
    assert_eq!(content, "q 50 0 0 50 0 0 cm /pdfcerGS2 gs /Im1 Do Q");
    set(&mut s, &[0], 1.0);
    assert_eq!(page_content(&s), page.replace("/pdfcerGS1 gs ", ""));
    assert_eq!(image(&s, 0).fill_alpha, 1.0);
}

/// Acceptance 6: an object that is the stream's last operator is still closed.
#[test]
fn the_last_operator_is_still_closed() {
    let page = "50 0 0 50 0 0 cm /Im1 Do";
    let mut s = session(page, "");
    set(&mut s, &[0], 0.5);
    set(&mut s, &[0], 0.75);
    let content = page_content(&s);
    assert_eq!(content, "50 0 0 50 0 0 cm q /pdfcerGS2 gs /Im1 Do Q");
    set(&mut s, &[0], 1.0);
    assert_eq!(page_content(&s), page);
}

/// A `pdfcerGS` state that sets more than an alpha is not the engine's, so
/// its wrapper is not reused.
#[test]
fn a_foreign_state_under_the_engines_prefix_is_wrapped_again() {
    let page = "q 50 0 0 50 0 0 cm q /pdfcerGS1 gs /Im1 Do Q Q";
    let mut s = session(page, "/pdfcerGS1 << /ca 0.5 /LW 3 >>");
    set(&mut s, &[0], 0.75);
    let content = page_content(&s);
    assert!(
        content.contains("q /pdfcerGS1 gs q /pdfcerGS2 gs /Im1 Do Q Q"),
        "{content}"
    );
}

/// Only the objects asked about change; a path in the same call still wraps.
#[test]
fn untouched_objects_and_paths_are_as_before() {
    let mut s = session(PAGE, "");
    set(&mut s, &[0], 0.5);
    let out = set(&mut s, &[0, 3], 0.75);
    assert_eq!(out.changed, vec![0, 3]);
    let content = page_content(&s);
    let expected = PAGE
        .replace("/Im1 Do", "q /pdfcerGS2 gs /Im1 Do Q")
        .replace("0 0 m 10 10 l S", "q /pdfcerGS2 gs 0 0 m 10 10 l S Q");
    assert_eq!(content, expected);
}

fn restyle(s: &mut EditSession, objs: &[usize], style: StrokeStyle) {
    s.objects_mut()
        .set_object_stroke_style(0, objs, &style)
        .unwrap();
}

fn width(w: f64) -> StrokeStyle {
    StrokeStyle {
        width: Some(w),
        ..StrokeStyle::default()
    }
}

const PATH: &str = "0 0 m 10 10 l S";

/// A path restyled again merges into its wrapper: a new width replaces the
/// old one, and a new opacity replaces the engine state, which leaves the
/// page's `/ExtGState` once nothing names it.
#[test]
fn a_restyled_path_keeps_one_wrapper() {
    let mut s = session(PATH, "");
    restyle(&mut s, &[0], width(2.0));
    restyle(&mut s, &[0], width(3.0));
    assert_eq!(page_content(&s), "q 3 w 0 0 m 10 10 l S Q");
    restyle(&mut s, &[0], fade(0.5));
    restyle(&mut s, &[0], fade(0.25));
    assert_eq!(page_content(&s), "q 3 w /pdfcerGS2 gs 0 0 m 10 10 l S Q");
    assert_eq!(gs_names(&s), vec!["pdfcerGS2"]);
    s.history_mut().undo().unwrap();
    assert_eq!(page_content(&s), "q 3 w /pdfcerGS1 gs 0 0 m 10 10 l S Q");
    assert_eq!(gs_names(&s), vec!["pdfcerGS1"]);
}

/// A user's own state in the wrapper is kept; only what the style sets moves.
#[test]
fn a_foreign_state_in_a_paths_wrapper_is_kept() {
    let page = "q /Half gs 2 w 0 0 m 10 10 l S Q";
    let mut s = session(page, "/Half << /CA 0.5 >>");
    restyle(&mut s, &[0], width(4.0));
    assert_eq!(page_content(&s), "q /Half gs 4 w 0 0 m 10 10 l S Q");
    assert_eq!(gs_names(&s), vec!["Half"]);
}

/// A path whose `Q` closes a wrapper holding other paint is wrapped as before.
#[test]
fn a_wrapper_holding_other_paint_is_not_merged_into() {
    let page = "q 2 w 5 5 m 6 6 l S 0 0 m 10 10 l S Q";
    let mut s = session(page, "");
    restyle(&mut s, &[1], width(4.0));
    assert_eq!(
        page_content(&s),
        "q 2 w 5 5 m 6 6 l S q 4 w 0 0 m 10 10 l S Q Q"
    );
}

/// The rare re-wrap: the old state sets an alpha the new style leaves alone
/// and the state outside differs on it, so the new state goes in after the
/// old one, inside the same wrapper.
#[test]
fn a_state_the_new_one_cannot_replace_is_kept_beside_it() {
    let mut s = session(PAGE, "");
    set(&mut s, &[1], 0.5);
    let stroke = StrokeStyle {
        stroke_alpha: Some(0.25),
        ..StrokeStyle::default()
    };
    restyle(&mut s, &[1], stroke);
    let content = page_content(&s);
    assert!(
        content.contains("cm q /pdfcerGS1 gs /pdfcerGS2 gs /Fm1 Do Q Q"),
        "{content}"
    );
    let form = image(&s, 1);
    assert!((form.fill_alpha - 0.5).abs() < 1e-6, "{form:?}");
    assert!((form.stroke_alpha - 0.25).abs() < 1e-6, "{form:?}");
    assert_eq!(gs_names(&s), vec!["pdfcerGS1", "pdfcerGS2"]);
}

/// Fixing a hairline already in a width wrapper replaces its width.
#[test]
fn a_hairline_fix_replaces_the_wrappers_width() {
    let mut s = session(PATH, "");
    restyle(&mut s, &[0], width(0.1));
    s.preflight_mut().fix_hairlines(&[0], 0.5).unwrap();
    assert_eq!(page_content(&s), "q 0.5 w 0 0 m 10 10 l S Q");
}

/// A path inside a form restyled twice keeps one wrapper in the form.
#[test]
fn a_restyled_path_in_a_form_keeps_one_wrapper() {
    let mut s = session("q 1 0 0 1 60 0 cm /Fm1 Do Q", "");
    let leaf = |s: &mut EditSession| {
        s.objects_mut()
            .page_objects(0)
            .unwrap()
            .leaves
            .iter()
            .position(|l| matches!(l.object, VectorObject::Path(_)))
            .expect("the form's square is a leaf")
    };
    let l = leaf(&mut s);
    s.objects_mut()
        .set_object_stroke_style_in_form(0, &[l], &width(2.0))
        .unwrap();
    let l = leaf(&mut s);
    s.objects_mut()
        .set_object_stroke_style_in_form(0, &[l], &width(3.0))
        .unwrap();
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("q 3 w 0 0 10 10 re f Q"), "{text}");
    assert!(!text.contains("q 2 w"), "{text}");
}

/// A replaced state another object still names stays in `/Resources`.
#[test]
fn a_replaced_state_still_in_use_is_kept() {
    let page = "0 0 m 10 10 l S 5 5 m 6 6 l S";
    let mut s = session(page, "");
    restyle(&mut s, &[0, 1], fade(0.5));
    restyle(&mut s, &[0], fade(0.25));
    let content = page_content(&s);
    assert!(content.contains("/pdfcerGS1 gs 5 5 m"), "{content}");
    assert_eq!(gs_names(&s), vec!["pdfcerGS1", "pdfcerGS2"]);
}
