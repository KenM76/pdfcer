//! Truncated, oversized and garbage input is an `Err` or an empty result,
//! never a panic. (These inputs are flat buffers and profile bytes, so there
//! is no reference graph to make cyclic.)

#![allow(clippy::unwrap_used, clippy::expect_used)] // Tests fail loudly.

use pdfcer_ink::coverage::CoverageWarning;
use pdfcer_preflight::TacRequest;
use pdfcer_separations::{
    SeparationsError, SoftProof, TacPlane, mask_from_channel, measure_regions, plate_channel_grey,
    rule_channels, rule_slots, to_plate_grey, write_plate_channel,
};

use crate::soft_proof::{blank_doc, icc};

#[test]
fn a_truncated_or_oversized_plane_is_refused() {
    assert!(matches!(
        TacPlane::new(10, 10, &[0; 99]),
        Err(SeparationsError::PlaneSize { .. })
    ));
    assert!(TacPlane::new(10, 10, &[0; 101]).is_err());
    assert!(
        TacPlane::new(u32::MAX, u32::MAX, &[]).is_err(),
        "oversized count"
    );
    assert!(TacPlane::new(u32::MAX, 2, &[0; 4]).is_err());
}

#[test]
fn an_empty_plane_measures_empty() {
    let doc = blank_doc();
    let page = pdfcer_model::page_tree::pages(&doc).unwrap().remove(0);
    for (w, h) in [(0, 0), (0, 5), (5, 0)] {
        let plane = TacPlane::new(w, h, &[]).unwrap();
        let m = measure_regions(&plane, &page, 1.0, &TacRequest::new(300.0, 72.0));
        assert!(m.regions.is_empty());
        assert_eq!(m.over_pixels, 0);
    }
}

#[test]
fn hostile_requests_do_not_panic() {
    let doc = blank_doc();
    let page = pdfcer_model::page_tree::pages(&doc).unwrap().remove(0);
    let tenths = vec![5000_u16; 64];
    let plane = TacPlane::new(8, 8, &tenths).unwrap();
    for ppi in [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e300] {
        for limit in [f64::NAN, -1.0, 1e300] {
            let mut request = TacRequest::new(limit, ppi);
            request.max_regions = 0;
            let _ = measure_regions(&plane, &page, 0.0, &request);
            let _ = measure_regions(&plane, &page, f32::NAN, &request);
        }
    }
}

#[test]
fn a_truncated_mask_raster_is_refused() {
    assert!(mask_from_channel(4, 4, &[0; 63], 0).is_err());
    assert!(mask_from_channel(u32::MAX, u32::MAX, &[0; 8], 0).is_err());
    assert!(mask_from_channel(0, 0, &[], 7).unwrap().mask.is_empty());
}

#[test]
fn ragged_buffers_are_left_alone() {
    let mut odd = [1_u8, 2, 3, 4, 5, 6];
    to_plate_grey(&mut odd);
    let mut out = [0_u8; 5];
    plate_channel_grey(&odd, usize::MAX, &mut out);
    write_plate_channel(&mut odd, &[], usize::MAX);
    let rules = rule_slots(&[CoverageWarning::TotalAreaCoverage { limit_percent: 1 }; 9]);
    assert_eq!(
        rule_channels(&rules, [f32::NAN; 4], &[f32::INFINITY; 40]).len(),
        3
    );
}

#[test]
fn truncated_and_garbage_profiles_are_refused() {
    let full = icc("dest-cmyk.icc");
    for len in (0..full.len()).step_by(37) {
        let cut = full.get(..len).unwrap().to_vec();
        assert!(SoftProof::from_bytes(cut).is_err(), "{len} bytes");
    }
    let mut noisy = full;
    for (i, b) in noisy.iter_mut().enumerate().skip(128) {
        *b = (i % 251) as u8;
    }
    let _ = SoftProof::from_bytes(noisy);
}
