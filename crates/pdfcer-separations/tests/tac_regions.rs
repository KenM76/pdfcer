//! Region reporting over a plain coverage plane.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)] // Tests fail loudly.

use pdfcer_preflight::TacRequest;
use pdfcer_separations::{
    RenderApproximations, TacPlane, disclose, measure_regions, readout_bytes, readout_tenths,
    request_scale,
};

use crate::soft_proof::blank_doc;

/// A `w` x `h` plane at 1000 tenths with a `size`-square block at `(x, y)`
/// of 4000.
fn plane_with_block(w: u32, h: u32, (x, y): (u32, u32), size: u32) -> Vec<u16> {
    let mut v = vec![1000_u16; (w * h) as usize];
    for row in y..y + size {
        for col in x..x + size {
            v[(row * w + col) as usize] = 4000;
        }
    }
    v
}

#[test]
fn an_over_limit_block_is_one_region_in_page_space() {
    let doc = blank_doc();
    let page = pdfcer_model::page_tree::pages(&doc).unwrap().remove(0);
    // 40x20 page at 72 ppi: one pixel per point, the block at (10, 5) 10 wide.
    let tenths = plane_with_block(40, 20, (10, 5), 10);
    let plane = TacPlane::new(40, 20, &tenths).unwrap();
    let request = TacRequest::new(300.0, 72.0);
    let scale = request_scale(&request).unwrap();
    let m = measure_regions(&plane, &page, scale, &request);
    assert_eq!(m.max_percent, 400.0);
    assert_eq!(m.over_pixels, 100);
    assert_eq!(m.pixels, 800);
    assert_eq!(m.regions.len(), 1);
    assert_eq!(m.ppi, 72.0);
    let at_limit = measure_regions(&plane, &page, scale, &TacRequest::new(400.0, 72.0));
    assert_eq!(at_limit.over_pixels, 0, "exactly at the limit is not over");
}

#[test]
fn the_ppi_range_is_enforced() {
    assert!(request_scale(&TacRequest::new(300.0, 1.0)).is_err());
    assert!(request_scale(&TacRequest::new(300.0, 601.0)).is_err());
    assert!(request_scale(&TacRequest::new(300.0, f64::NAN)).is_err());
    assert_eq!(request_scale(&TacRequest::new(300.0, 72.0)).unwrap(), 1.0);
}

#[test]
fn the_readout_encoding_round_trips() {
    for total in [0_u32, 1, 255, 256, 4000, 65_535] {
        let [hi, lo] = readout_bytes(total);
        assert_eq!(u32::from(readout_tenths(hi, lo)), total);
    }
    let [hi, lo] = readout_bytes(u32::MAX);
    assert_eq!(readout_tenths(hi, lo), u16::MAX, "saturates");
}

#[test]
fn approximations_become_caveats_and_not_measured() {
    let mut a = RenderApproximations::default();
    a.bridged_pixels = 3;
    a.images_unsupported = 2;
    a.unknown_ops = 1;
    let mut m = pdfcer_preflight::TacMeasurement::default();
    disclose(&a, &mut m);
    assert_eq!(m.caveats.len(), 1);
    assert_eq!(m.not_measured.len(), 1);
    assert!(m.not_measured[0].contains("2 images, 1 unknown operators"));
    let mut clean = pdfcer_preflight::TacMeasurement::default();
    disclose(&RenderApproximations::default(), &mut clean);
    assert!(clean.caveats.is_empty() && clean.not_measured.is_empty());
}
