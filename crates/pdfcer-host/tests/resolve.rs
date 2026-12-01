//! The budget's precedence, pinned without querying the machine.

use pdfcer_host::{BudgetSource, DecodeLimits, parse_cgroup_limit, resolve_decode_limits};

#[test]
fn the_operator_figure_beats_physical_memory() {
    let d = resolve_decode_limits(Some(123_456), None, Some(64 << 30));
    assert_eq!(d.limits.memory_budget, 123_456);
    assert_eq!(d.source, BudgetSource::Operator);
}

#[test]
fn physical_memory_gives_half() {
    let d = resolve_decode_limits(None, None, Some(10_000));
    assert_eq!(d.limits.memory_budget, 5_000);
    assert_eq!(d.source, BudgetSource::PhysicalMemory);
    assert_eq!(d.physical_bytes, Some(10_000));
}

#[test]
fn unreadable_memory_falls_back() {
    let d = resolve_decode_limits(None, None, None);
    assert_eq!(d.limits.memory_budget, DecodeLimits::FALLBACK_MEMORY_BUDGET);
    assert_eq!(d.source, BudgetSource::Fallback);
}

#[test]
fn the_pixel_cap_passes_through_every_source() {
    for (mem, phys) in [(Some(1), None), (None, Some(2)), (None, None)] {
        let d = resolve_decode_limits(mem, Some(77), phys);
        assert_eq!(d.limits.max_pixels, Some(77));
    }
    assert_eq!(
        resolve_decode_limits(None, None, None).limits.max_pixels,
        None
    );
}

#[test]
fn a_zero_cgroup_limit_is_no_limit() {
    assert_eq!(parse_cgroup_limit("0"), None);
    assert_eq!(parse_cgroup_limit("garbage"), None);
}
