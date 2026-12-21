//! Untrusted input: truncated, cyclic and oversized-count files give an error
//! or an empty result from every verb, never a panic.

use std::collections::BTreeSet;

use pdfcer_annot::options::FreeTextC;
use pdfcer_preflight::transparency::{
    FlattenFailure, FlattenOptions, FlattenedPage, TransparencyFlattener,
};
use pdfcer_prepress::InkSelection;
use pdfcer_print_ready::{flatten_transparency, ink_manager, print_ready};

use crate::support::{Host, cyclic, one_page, oversized_count};

/// A flattener that is never reached on a page without transparency.
struct Refuses;

impl TransparencyFlattener for Refuses {
    fn flatten_page(
        &self,
        _: &pdfcer_model::view::DocumentView<'_>,
        _: usize,
        _: &FlattenOptions,
    ) -> Result<FlattenedPage, FlattenFailure> {
        Err(FlattenFailure::new("not used"))
    }
}

fn run_every_verb(bytes: Vec<u8>) {
    let Some(mut host) = Host::open(bytes) else {
        return;
    };
    let _ = flatten_transparency::flatten_transparency(
        &mut host,
        &[0, 7],
        &FlattenOptions::default(),
        &Refuses,
    );
    let _ = print_ready::to_print_ready(&host, FreeTextC::default(), None);
    let _ = print_ready::to_print_ready(&host, FreeTextC::default(), Some(&BTreeSet::new()));
    let _ = ink_manager::alias_ink(&mut host, "Spot", "Black");
    let _ = ink_manager::spot_to_process(&mut host, &InkSelection::All);
}

#[test]
fn a_cyclic_page_tree_is_refused_not_walked_forever() {
    let Some(mut host) = Host::open(cyclic()) else {
        return;
    };
    let r = flatten_transparency::flatten_transparency(
        &mut host,
        &[0],
        &FlattenOptions::default(),
        &Refuses,
    );
    assert!(r.is_err());
    assert!(print_ready::to_print_ready(&host, FreeTextC::default(), None).is_err());
    run_every_verb(cyclic());
}

#[test]
fn an_oversized_page_count_is_not_believed() {
    run_every_verb(oversized_count());
}

#[test]
fn every_truncation_of_a_file_is_survived() {
    let whole = one_page();
    for len in (0..whole.len()).step_by(7) {
        run_every_verb(whole.get(..len).unwrap_or_default().to_vec());
    }
}

#[test]
fn a_page_past_the_end_and_a_wild_resolution_are_refused() {
    let Some(mut host) = Host::open(one_page()) else {
        return;
    };
    let past = flatten_transparency::flatten_transparency(
        &mut host,
        &[usize::MAX],
        &FlattenOptions::default(),
        &Refuses,
    );
    assert!(past.is_err());
    let mut wild = FlattenOptions::default();
    wild.raster_ppi = f64::NAN;
    let r = flatten_transparency::flatten_transparency(&mut host, &[0], &wild, &Refuses);
    assert!(r.is_err());
}

#[test]
fn ink_names_that_cannot_be_aliased_are_refused() {
    let Some(mut host) = Host::open(one_page()) else {
        return;
    };
    let long = "x".repeat(4096);
    for (from, to) in [
        ("", "Spot"),
        ("Spot", ""),
        (long.as_str(), "Spot"),
        ("Spot", long.as_str()),
        ("Spot#", "Spot"),
        ("Spot#00", "Spot"),
        ("All", "Spot"),
        ("Cyan", "Spot"),
        ("Spot", "Spot"),
    ] {
        assert!(
            ink_manager::alias_ink(&mut host, from, to).is_err(),
            "{from:?} {to:?}"
        );
    }
}
