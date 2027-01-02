//! Fallible allocation of a colorant plane.

use super::Chan;

/// A zero-filled plane of `n` elements, or `None` if the allocator
/// cannot supply one.
///
/// # Why this exists rather than `vec![0.0; n]`
///
/// `vec!` allocates **infallibly**: on failure it calls the allocation
/// error handler, which aborts the process. That was acceptable while
/// the only reachable size was bounded by a 256 MiB compile-time
/// constant. It stopped being acceptable the moment the ceiling became
/// the operator's to set, because a number they can raise is a number
/// they can raise past their RAM — and pdfcer's answer to "this buffer
/// will not fit" is a documented, counted fallback
/// (`cmyk_buffer_refused`), not a crash with no page rendered.
///
/// `try_reserve_exact` + `resize` is the fallible pair. `resize` on a
/// vector whose capacity is already reserved does not reallocate, so the
/// fill cannot introduce a second, infallible allocation behind it.
pub(super) fn try_planes(n: usize) -> Option<Vec<Chan>> {
    let mut v: Vec<Chan> = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0.0);
    Some(v)
}
