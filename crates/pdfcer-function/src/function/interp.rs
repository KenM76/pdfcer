//! The interpolation and clipping primitives of ISO 32000-1 7.10.

/// §7.10.1's `Interpolate(x, xmin, xmax, ymin, ymax)`:
/// `ymin + ((x − xmin) × (ymax − ymin) / (xmax − xmin))`.
///
/// The whole of §7.10 is built from this one primitive — type 0 uses it twice
/// (encode and decode), type 3 uses it to map a subdomain onto a sub-function's
/// domain.
///
/// ## The degenerate case, and a place where the spec meets us halfway
///
/// `xmax == xmin` makes the formula a division by zero, and §7.10.1 does not
/// address it even though Table 38 permits it (`Domain_2i <= Domain_2i+1`,
/// with equality allowed — a `/Domain [0.5 0.5]` is legal). pdfcer returns
/// `ymin`, which is the limit of the expression as the interval collapses from
/// the left and the only value the interval can produce.
///
/// That choice is not free-floating: §7.10.4 states the same answer for the one
/// instance of this it *does* consider — *"If the last bound, `Bounds_k−2`, is
/// equal to `Domain_1`, then x′ shall be defined to be `Encode_2i`"* — which is
/// exactly `ymin` for that collapsed interval. Generalising it is pdfcer policy,
/// but policy converging on the standard's own answer rather than away from it.
pub(super) fn interpolate(x: f64, xmin: f64, xmax: f64, ymin: f64, ymax: f64) -> f64 {
    let span = xmax - xmin;
    if span == 0.0 {
        return ymin;
    }
    ymin + (x - xmin) * (ymax - ymin) / span
}

/// Clip `v` into `[lo, hi]` — Table 38's *"clipped to the nearest boundary
/// value"*, for both the `/Domain` and `/Range` cases.
///
/// Written as explicit comparisons rather than `f64::clamp` because `clamp`
/// panics when `lo > hi`, and `pdfcer-core`'s panic-free policy does not accept
/// "the loader validated it" as a reason to leave a reachable panic in place.
/// (The loader *does* validate it — `check_ordered` — so the comparisons
/// below never see an inverted pair; this is belt and braces on untrusted
/// input.) `NaN` propagates unchanged, and callers check for it explicitly.
pub(super) fn clip(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}
