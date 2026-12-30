//! An EMF export's diagnostics count the images its recording drew from a
//! reduced decode (`Diagnostics::images_reduced`, Pass 991.0).

// Tests fail by panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_emf::{EmfOptions, export_emf};
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::RenderOptions;

use crate::export_emf::build;

#[test]
fn an_emf_export_counts_its_reduced_images() {
    let content = "q 20 0 0 20 0 0 cm /Im0 Do Q";
    let samples = "A".repeat(400 * 400);
    let bytes = build(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 80] /Contents 4 0 R \
             /Resources << /XObject << /Im0 5 0 R >> >> >>"
                .to_owned(),
        ),
        (
            4,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ),
        (
            5,
            format!(
                "<< /Type /XObject /Subtype /Image /Width 400 /Height 400 \
                 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>\n\
                 stream\n{samples}\nendstream",
                samples.len()
            ),
        ),
    ]);
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let export = |budget: Option<u64>| {
        let mut render = RenderOptions::default();
        if let Some(budget) = budget {
            render.decode_limits.memory_budget = budget;
        }
        export_emf(&doc, &page, &render, &EmfOptions::default())
            .expect("exports")
            .outcome
            .diagnostics
    };
    let full = export(None);
    assert_eq!((full.images_reduced, full.largest_reduction), (0, None));
    // Over for the 400 x 400 decode, inside for the size the device needs.
    let reduced = export(Some(400_000));
    assert_eq!(reduced.images_reduced, 1, "{:?}", reduced.image_notes);
    let largest = reduced.largest_reduction.expect("one reduction");
    assert_eq!(largest.declared, (400, 400));
}
