//! An operator layer override names a group through any end of a reference
//! chain, and `UnregisteredGroup` decides whether a `BDC /OC` section on a
//! group `/OCGs` does not list is optional content. Black squares on white;
//! "painted" is read off the raster.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::pages;
use pdfcer_render::{LayerVisibility, RenderOptions, UnregisteredGroup, render_page_with};

/// Group 5; object 7 is `5 0 R` (an alias); group 9 is OFF and unlisted.
/// Squares at x = 10 (`/Properties` to 5), 60 (to 7), 110 (group 9, in
/// `/D /OFF` but not `/OCGs`), 160 (a `/Square` annotation with `/OC 5 0 R`).
fn doc() -> Document {
    let page = "/OC /A BDC 0 g 10 10 20 20 re f EMC \
                /OC /B BDC 0 g 60 10 20 20 re f EMC \
                /OC /U BDC 0 g 110 10 20 20 re f EMC";
    let ap = "0 g 0 0 20 20 re f";
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] \
         /D << /OFF [9 0 R] >> >> >>"
            .to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 40] /Contents 4 0 R \
         /Resources << /Properties << /A 5 0 R /B 7 0 R /U 9 0 R >> >> /Annots [6 0 R] >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
        "<< /Type /OCG /Name (A) >>".to_string(),
        "<< /Type /Annot /Subtype /Square /Rect [160 10 180 30] /OC 5 0 R /AP << /N 8 0 R >> >>"
            .to_string(),
        "5 0 R".to_string(),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length {} >>\nstream\n{ap}\nendstream",
            ap.len()
        ),
        "<< /Type /OCG /Name (Unlisted) >>".to_string(),
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for o in offsets {
        buf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    Document::from_bytes(buf).expect("parses")
}

/// Which of the four squares paint under `options`.
fn painted(options: &RenderOptions) -> [bool; 4] {
    let doc = doc();
    let page = &pages(&doc).unwrap()[0];
    let pixmap = render_page_with(&doc, page, 1.0, options).unwrap().pixmap;
    [20, 70, 120, 170].map(|x| pixmap.pixel(x, 20).expect("in page").green() < 128)
}

#[test]
fn an_override_naming_either_end_of_a_chain_hides_every_route_to_the_group() {
    for named in [5, 7] {
        let options =
            RenderOptions::default().with_layers(LayerVisibility::hiding([ObjId::new(named, 0)]));
        assert_eq!(
            painted(&options),
            [false, false, true, false],
            "override hiding object {named}"
        );
    }
}

#[test]
fn an_unlisted_group_is_evaluated_by_default_and_shown_under_ignore() {
    assert_eq!(
        painted(&RenderOptions::default()),
        [true, true, false, true]
    );
    let ignore = RenderOptions::default().with_unregistered_group(UnregisteredGroup::Ignore);
    assert_eq!(painted(&ignore), [true, true, true, true]);
}

/// `Ignore` leaves a listed group alone, including one reached through an
/// alias object: hiding group 5 still hides all three routes to it.
#[test]
fn ignore_still_hides_a_listed_group_through_an_alias() {
    let options = RenderOptions::default()
        .with_unregistered_group(UnregisteredGroup::Ignore)
        .with_layers(LayerVisibility::hiding([
            ObjId::new(5, 0),
            ObjId::new(9, 0),
        ]));
    assert_eq!(painted(&options), [false, false, true, false]);
}
