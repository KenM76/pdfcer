// Test code: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use pdfcer_core::text_edit::blank_document;
use pdfcer_model::document::Document;
use pdfcer_model::object::Object;

use super::*;

/// Letter with a 18 pt margin on every side.
fn letter() -> Paper {
    Paper::portrait((612.0, 792.0), (576.0, 756.0), (18.0, 18.0))
}

#[test]
fn landscape_caps_turn_portrait() {
    // Landscape Letter, printable inset 10 left, 20 top, 30 right, 40 bottom.
    let p = Paper::portrait((792.0, 612.0), (752.0, 552.0), (10.0, 20.0));
    assert_eq!(p.physical_pt, (612.0, 792.0));
    assert_eq!(p.printable_pt, (552.0, 752.0));
    assert_eq!(p.offset_pt, (20.0, 30.0));
}

#[test]
fn each_turn_frames_the_printable_area_on_the_paper() {
    // Insets: left 10, top 20, right 30, bottom 40.
    let p = Paper::portrait((612.0, 792.0), (572.0, 732.0), (10.0, 20.0));
    assert_eq!(
        p.frame(0),
        ((612.0, 792.0), Rect::new(10.0, 20.0, 572.0, 732.0))
    );
    // Turned clockwise onto the paper: the media's top edge is the paper's
    // right edge, so its top inset is the paper's right inset.
    assert_eq!(
        p.frame(90),
        ((792.0, 612.0), Rect::new(20.0, 30.0, 732.0, 572.0))
    );
    assert_eq!(
        p.frame(180),
        ((612.0, 792.0), Rect::new(30.0, 40.0, 572.0, 732.0))
    );
    assert_eq!(
        p.frame(270),
        ((792.0, 612.0), Rect::new(40.0, 10.0, 732.0, 572.0))
    );
}

#[test]
fn strokes_become_one_path_and_none_without_any() {
    let mut sheet = Sheet::default();
    assert_eq!(strokes_svg(&sheet, (612.0, 792.0)), None);
    sheet.lines.push(((1.0, 2.0), (3.0, 4.0)));
    sheet.boxes.push(Rect::new(10.0, 20.0, 30.0, 40.0));
    let svg = strokes_svg(&sheet, (612.0, 792.0)).unwrap();
    assert!(svg.contains("viewBox=\"0 0 612 792\""), "{svg}");
    assert!(
        svg.contains("M1.000 2.000L3.000 4.000M10.000 20.000H40.000V60.000H10.000Z"),
        "{svg}"
    );
}

/// The `a d e f` of every `a 0 0 d e f cm` in `page`'s content streams.
fn placements(session: &EditSession, page: usize) -> Vec<[f64; 4]> {
    let pages = session.pages().unwrap();
    let view = session.view();
    let mut out = Vec::new();
    for id in &pages[page].contents {
        let Some(Object::Stream(s)) = view.graph().value(*id) else {
            continue;
        };
        let text =
            String::from_utf8_lossy(view.slice(s.data_span).unwrap_or_default()).into_owned();
        let words: Vec<&str> = text.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            if *w == "cm" && i >= 6 {
                let n = |k: usize| words[i - k].parse::<f64>().unwrap();
                out.push([n(6), n(3), n(2), n(1)]);
            }
        }
    }
    out
}

fn source(pages: usize) -> EditSession {
    let letter = PdfRect::from_corners(0.0, 0.0, 612.0, 792.0);
    EditSession::new(blank_document(letter, pages).unwrap())
}

#[test]
fn two_up_turns_the_sheet_and_keeps_pages_upright_in_it() {
    let mut src = source(3);
    let spec = NUpSpec {
        grid: imposition::NUpGrid::Count(2),
        auto_rotate: true,
        ..NUpSpec::default()
    };
    let req = Request {
        paper: letter(),
        shape: Shape::NUp(spec),
        mode: ScaleMode::Fit,
        orientation: Orientation::Auto,
        label: "a.pdf",
    };
    let composed = compose(&mut src, &[0, 1, 2], &req).unwrap();
    assert_eq!(composed.pages, 2);
    let out = EditSession::new(Document::from_bytes(composed.pdf).unwrap());
    let pages = out.pages().unwrap();
    assert_eq!(pages.len(), 2);
    for p in &pages {
        // Two portrait pages side by side on a landscape media box, turned
        // a quarter onto the portrait paper.
        assert_eq!(p.rotate, 90);
        assert_eq!((p.media_box.width(), p.media_box.height()), (792.0, 612.0));
    }
    let first = placements(&out, 0);
    assert_eq!(first.len(), 2, "{first:?}");
    assert_eq!(placements(&out, 1).len(), 1);
    let [a, d, e0, f0] = first[0];
    assert!((a - d).abs() < 1e-9 && a < 1.0, "{a} {d}");
    let [_, _, e1, f1] = first[1];
    // Side by side, the second to the right, both inside the margins.
    assert!(e1 >= e0 + 612.0 * a - 1e-6, "{e0} {e1}");
    assert!((f0 - f1).abs() < 1e-6);
    for [s, _, e, f] in first {
        assert!(
            e >= 18.0 - 1e-6 && e + 612.0 * s <= 792.0 - 18.0 + 1e-6,
            "{e}"
        );
        assert!(
            f >= 18.0 - 1e-6 && f + 792.0 * s <= 612.0 - 18.0 + 1e-6,
            "{f}"
        );
    }
}

#[test]
fn a_page_landscape_by_request_is_turned_counter_clockwise() {
    let mut src = source(1);
    let req = Request {
        paper: letter(),
        shape: Shape::Pages,
        mode: ScaleMode::ActualSize,
        orientation: Orientation::Landscape,
        label: "a.pdf",
    };
    let composed = compose(&mut src, &[0], &req).unwrap();
    let out = EditSession::new(Document::from_bytes(composed.pdf).unwrap());
    assert_eq!(out.pages().unwrap()[0].rotate, 270);
    let [s, _, e, f] = placements(&out, 0)[0];
    assert!((s - 1.0).abs() < 1e-9);
    // Actual size on the turned 756x576 printable area: centred across, and
    // too tall, so its top meets the area's top as on the driver route.
    assert!((e - (18.0 + (756.0 - 612.0) / 2.0)).abs() < 1e-6, "{e}");
    assert!((f - (612.0 - 18.0 - 792.0)).abs() < 1e-6, "{f}");
}

#[test]
fn mixed_rotations_cannot_be_composed_into_n_up() {
    let mut src = source(2);
    src.page_ops_mut().set_page_rotation(1, 90).unwrap();
    let req = Request {
        paper: letter(),
        shape: Shape::NUp(NUpSpec {
            grid: imposition::NUpGrid::Count(2),
            ..NUpSpec::default()
        }),
        mode: ScaleMode::Fit,
        orientation: Orientation::Auto,
        label: "a.pdf",
    };
    let err = compose(&mut src, &[0, 1], &req).err().unwrap();
    assert!(matches!(err, ComposeError::MixedRotations("n-up")), "{err}");
    assert!(err.to_string().contains("different rotations"), "{err}");
}

#[test]
fn a_poster_tile_shows_its_part_of_the_page() {
    let mut src = source(1);
    let spec = PosterSpec {
        tile_scale: 2.0,
        overlap_pt: 0.0,
        cut_marks: false,
        labels: false,
        tile_only_large_pages: false,
        max_tiles: 100,
    };
    let req = Request {
        paper: letter(),
        shape: Shape::Poster(spec),
        mode: ScaleMode::Fit,
        orientation: Orientation::Auto,
        label: "a.pdf",
    };
    let composed = compose(&mut src, &[0], &req).unwrap();
    assert!(composed.pages >= 4, "{}", composed.pages);
    let out = EditSession::new(Document::from_bytes(composed.pdf).unwrap());
    for i in 0..composed.pages {
        let [s, _, ..] = placements(&out, i)[0];
        assert!((s - 2.0).abs() < 1e-9, "tile {i}: {s}");
    }
}

/// Every content stream of `page`, as text.
fn content(session: &EditSession, page: usize) -> String {
    let pages = session.pages().unwrap();
    let view = session.view();
    pages[page]
        .contents
        .iter()
        .filter_map(|id| match view.graph().value(*id) {
            Some(Object::Stream(s)) => Some(
                String::from_utf8_lossy(view.slice(s.data_span).unwrap_or_default()).into_owned(),
            ),
            _ => None,
        })
        .collect()
}

fn booklet(instructions: imposition::BookletInstructions) -> (Composed, EditSession) {
    let mut src = source(8);
    let bands = BookletBands {
        per_sheet: 2,
        instructions,
        ..BookletBands::default()
    };
    let req = Request {
        paper: letter(),
        shape: Shape::for_job(None, Some((Binding::Left, BookletSubset::BothSides)), None)
            .with_booklet_bands(bands),
        mode: ScaleMode::Fit,
        orientation: Orientation::Auto,
        label: "a.pdf",
    };
    let composed = compose(&mut src, &(0..8).collect::<Vec<_>>(), &req).unwrap();
    let out = EditSession::new(Document::from_bytes(composed.pdf.clone()).unwrap());
    (composed, out)
}

#[test]
fn printed_instructions_are_off_by_default() {
    let (composed, out) = booklet(imposition::BookletInstructions::None);
    assert_eq!(composed.pages, 2);
    for page in 0..2 {
        assert!(!content(&out, page).contains("Tj"), "page {page}");
    }
}

#[test]
fn an_instruction_page_is_appended() {
    let (composed, out) = booklet(imposition::BookletInstructions::Page);
    assert_eq!(composed.pages, 3);
    let last = content(&out, 2);
    assert!(last.contains("How to assemble"), "{last}");
    assert!(last.contains("Staple along the fold"), "{last}");
    assert!(!content(&out, 0).contains("assemble"));
}

#[test]
fn margin_instructions_print_on_fronts_only() {
    let (composed, out) = booklet(imposition::BookletInstructions::Margin);
    assert_eq!(composed.pages, 2);
    assert!(
        content(&out, 0).contains("Assembly: cut apart"),
        "{}",
        content(&out, 0)
    );
    assert!(!content(&out, 1).contains("Assembly"));
}

/// A print service's sheet (`crate::service`) plans like a spooler's: a
/// booklet with two booklets per sheet and a 4-up both compose on A4.
#[test]
fn a_print_service_sheet_composes_booklets_and_n_up() {
    let a4 = crate::service::caps(crate::PaperSelection::Form(9)).unwrap();
    let paper = Paper::portrait(a4.physical_pt, a4.printable_pt, a4.offset_pt);
    let bands = BookletBands {
        per_sheet: 2,
        ..BookletBands::default()
    };
    let shapes = [
        Shape::for_job(None, Some((Binding::Left, BookletSubset::BothSides)), None)
            .with_booklet_bands(bands),
        Shape::for_job(Some((4, false)), None, None),
    ];
    for shape in shapes {
        let mut src = source(8);
        let req = Request {
            paper,
            shape,
            mode: ScaleMode::Fit,
            orientation: Orientation::Auto,
            label: "a.pdf",
        };
        let composed = compose(&mut src, &(0..8).collect::<Vec<_>>(), &req).unwrap();
        assert_eq!(composed.pages, 2, "{shape:?}");
        let out = EditSession::new(Document::from_bytes(composed.pdf).unwrap());
        for p in out.pages().unwrap() {
            let size = (p.media_box.width(), p.media_box.height());
            let turned = (a4.physical_pt.1, a4.physical_pt.0);
            assert!(size == a4.physical_pt || size == turned, "{size:?}");
        }
    }
}
