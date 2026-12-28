//! A soft mask whose group sets that same mask is refused as a cycle
//! (ARCHITECTURE.md §10.1), and a chain of mask groups each setting the
//! next mask twice builds each mask once, not `2^n` times.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{PageBackdrop, RenderOptions, RenderedPage, render_page_with};

use crate::rgb_into_a_cmyk_group::build;

fn form(resources: &str, content: &str) -> String {
    format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 100 80] /Group << /S /Transparency /CS /DeviceGray >> {resources} /Length {} >>\nstream\n{content}endstream",
        content.len()
    )
}

fn page(objects: &[(u32, &str)]) -> RenderedPage {
    let content = "/A gs 1 0 0 rg 0 0 100 80 re f\n";
    let contents = format!(
        "<< /Length {} >>\nstream\n{content}endstream",
        content.len()
    );
    let mut all: Vec<(u32, &str)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 80] /Resources << /ExtGState << /A 5 0 R >> >> >>",
        ),
        (3, "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>"),
        (4, &contents),
    ];
    all.extend_from_slice(objects);
    let doc = Document::from_bytes(build(&all)).unwrap();
    let p = page_tree::pages(&doc).unwrap().remove(0);
    let options = RenderOptions::default().with_backdrop(PageBackdrop::Transparent);
    render_page_with(&doc, &p, 1.0, &options).unwrap()
}

#[test]
fn a_mask_group_that_sets_its_own_mask_is_a_cycle() {
    let group = form(
        "/Resources << /ExtGState << /A 5 0 R >> >>",
        "/A gs 1 g 0 0 100 80 re f\n",
    );
    let r = page(&[
        (5, "<< /SMask << /S /Luminosity /G 6 0 R >> >>"),
        (6, &group),
    ]);
    assert_eq!(r.diagnostics.xobject_depth_overflows, 1);
    let cycle = |n: &String| n.contains("sets its own mask - cycle");
    assert!(
        r.diagnostics.sample_ops.iter().any(cycle),
        "{:?}",
        r.diagnostics.sample_ops
    );
    // The inner `gs` is refused, so the group paints white and the outer
    // mask shows the red fill.
    assert_eq!(r.pixmap.pixel(50, 40).unwrap().alpha(), 255);
}

#[test]
fn a_mask_chain_used_twice_per_link_builds_each_mask_once() {
    const LINKS: u32 = 24;
    let mut objects = Vec::new();
    for i in 0..LINKS {
        let (gs, grp) = (5 + 2 * i, 6 + 2 * i);
        objects.push((
            gs,
            format!("<< /SMask << /S /Luminosity /G {grp} 0 R >> >>"),
        ));
        let group = if i + 1 < LINKS {
            form(
                &format!("/Resources << /ExtGState << /A {} 0 R >> >>", gs + 2),
                "1 g /A gs 0 0 100 80 re f /A gs 0 0 100 80 re f\n",
            )
        } else {
            form("", "1 g 0 0 100 80 re f\n")
        };
        objects.push((grp, group));
    }
    let refs: Vec<(u32, &str)> = objects.iter().map(|(n, s)| (*n, s.as_str())).collect();
    let r = page(&refs);
    assert_eq!(r.diagnostics.content_truncated, 0);
    assert_eq!(r.diagnostics.xobject_depth_overflows, 0);
    assert_eq!(r.pixmap.pixel(50, 40).unwrap().alpha(), 255);
}
