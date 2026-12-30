//! ISO 32000-1 Table 170, `CA`: "The specified value shall not used if the
//! annotation has an appearance stream; in that case, the appearance stream
//! shall specify any transparency."
//!
//! A highlight whose `/AP` already paints at `/ca 0.5` and whose dictionary
//! also says `/CA 0.5` is painted at 0.5 once by default, and at 0.25 only
//! under [`AnnotationOpacity::OverAppearanceStream`]. An annotation with no
//! `/AP` is drawn at its `/CA` under both. The bake and flatten verbs must
//! leave the default render unchanged.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::EditSession;
use pdfcer_forms::annot_author::FreeTextC;
use pdfcer_model::document::Document;
use pdfcer_model::writer::SaveOptions;
use pdfcer_render::{AnnotationOpacity, RenderOptions, render_page_with};

/// Red at `/ca 0.5` over the whole page, as the highlight's `/AP /N`.
const AP: &str = "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] \
    /Resources << /ExtGState << /G << /ca 0.5 >> >> >> /Length 34 >>\n\
    stream\n/G gs 1 0 0 rg 0 0 100 100 re f   \nendstream";

fn pdf(bodies: &[&str]) -> Vec<u8> {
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

const CATALOG: &str = "<< /Type /Catalog /Pages 2 0 R >>";
const PAGES: &str =
    "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] /Resources << >> >>";
const PAGE: &str = "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>";

/// A highlight with `/CA 0.5` and an `/AP` that is itself half transparent.
fn highlight_with_ap() -> Vec<u8> {
    pdf(&[
        CATALOG,
        PAGES,
        PAGE,
        "<< /Type /Annot /Subtype /Highlight /Rect [0 0 100 100] /F 4 /C [1 0 0] /CA 0.5 \
         /QuadPoints [0 100 100 100 0 0 100 0] /AP << /N 5 0 R >> >>",
        AP,
    ])
}

/// A red-filled square with `/CA 0.5` and no `/AP`.
fn square_without_ap() -> Vec<u8> {
    pdf(&[
        CATALOG,
        PAGES,
        PAGE,
        "<< /Type /Annot /Subtype /Square /Rect [0 0 100 100] /F 4 /C [1 0 0] /IC [1 0 0] \
         /CA 0.5 >>",
    ])
}

/// The centre pixel's RGB.
fn centre(bytes: &[u8], opacity: AnnotationOpacity) -> [u8; 3] {
    let doc = Document::from_bytes(bytes.to_vec()).expect("synthetic doc parses");
    let pages = pdfcer_model::page_tree::pages(&doc).expect("page tree");
    let options = RenderOptions::default().with_annotation_opacity(opacity);
    let out = render_page_with(&doc, &pages[0], 1.0, &options).expect("rasterises");
    let (w, h) = (out.pixmap.width() as usize, out.pixmap.height() as usize);
    let at = ((h / 2) * w + w / 2) * 4;
    let px = &out.pixmap.data()[at..at + 3];
    [px[0], px[1], px[2]]
}

fn near(got: [u8; 3], want: [u8; 3]) -> bool {
    got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2)
}

/// Red at alpha 0.5 over white, and at alpha 0.25.
const ONCE: [u8; 3] = [255, 128, 128];
const TWICE: [u8; 3] = [255, 191, 191];

#[test]
fn the_default_paints_the_appearance_streams_own_alpha_once() {
    assert_eq!(
        RenderOptions::default().policy().annotation_opacity,
        AnnotationOpacity::AppearanceStreamOnly
    );
    let got = centre(&highlight_with_ap(), AnnotationOpacity::default());
    assert!(near(got, ONCE), "/CA must not fade the /AP again: {got:?}");
}

#[test]
fn the_option_also_applies_the_annotations_ca() {
    let got = centre(
        &highlight_with_ap(),
        AnnotationOpacity::OverAppearanceStream,
    );
    assert!(near(got, TWICE), "/CA 0.5 over /ca 0.5 is 0.25: {got:?}");
}

#[test]
fn an_annotation_without_an_appearance_stream_is_drawn_at_its_ca_under_both() {
    let standard = centre(
        &square_without_ap(),
        AnnotationOpacity::AppearanceStreamOnly,
    );
    let over = centre(
        &square_without_ap(),
        AnnotationOpacity::OverAppearanceStream,
    );
    assert!(
        near(standard, ONCE),
        "drawn from geometry at /CA: {standard:?}"
    );
    assert_eq!(standard, over);
}

/// Baking draws `/CA` into the stream (Table 170 permits a regenerated
/// appearance to incorporate it), so the default render is the same before
/// and after.
#[test]
fn a_baked_appearance_carries_the_ca_it_was_drawn_at() {
    let mut s = EditSession::new(Document::from_bytes(square_without_ap()).unwrap());
    let outcome = s
        .annotations_mut()
        .bake_missing_appearances(FreeTextC::Fill)
        .unwrap();
    assert_eq!(outcome.baked.len(), 1, "skipped: {:?}", outcome.skipped);
    let saved = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let got = centre(&saved, AnnotationOpacity::AppearanceStreamOnly);
    assert!(
        near(got, ONCE),
        "the baked /AP is half transparent: {got:?}"
    );
}

/// A flattened highlight looks like the rendered one: the burn adds no
/// `/CA` of its own.
#[test]
fn a_flattened_highlight_looks_as_the_default_render_drew_it() {
    let mut s = EditSession::new(Document::from_bytes(highlight_with_ap()).unwrap());
    let out = s.annotations_mut().flatten_annotations(0, None).unwrap();
    assert_eq!((out.flattened, out.grouped), (1, 0));
    let saved = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    for opacity in [
        AnnotationOpacity::AppearanceStreamOnly,
        AnnotationOpacity::OverAppearanceStream,
    ] {
        let got = centre(&saved, opacity);
        assert!(
            near(got, ONCE),
            "page content has no annotation /CA: {got:?}"
        );
    }
}
