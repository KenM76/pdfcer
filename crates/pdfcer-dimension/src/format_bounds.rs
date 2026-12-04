//! The precision a ce dimension record may store and read back.

use crate::units::FractionMode;

/// Most decimal places a stored format may ask for. More is not a format but
/// a corrupted integer; the formatter would emit a label nobody can read.
/// The CLI's `--places` refuses past the same bound.
pub const MAX_PLACES: u32 = 12;

/// Largest fraction denominator a stored format may ask for (the CLI's
/// `--denominator` range is `1..=MAX_DENOMINATOR`).
pub const MAX_DENOMINATOR: u32 = 4096;

/// A stored decimal-places value, or `None` when it is negative or above
/// [`MAX_PLACES`] (the sidecar is untrusted input).
pub(crate) fn bounded_places(v: i64) -> Option<u32> {
    u32::try_from(v).ok().filter(|p| *p <= MAX_PLACES)
}

/// A stored fraction denominator, or `None` outside `1..=MAX_DENOMINATOR`.
pub(crate) fn bounded_denominator(v: i64) -> Option<u32> {
    u32::try_from(v)
        .ok()
        .filter(|d| (1..=MAX_DENOMINATOR).contains(d))
}

impl FractionMode {
    /// Whether this mode is within what a ce dimension record may store and
    /// read back: at most [`MAX_PLACES`] decimal places, a
    /// denominator in `1..=`[`MAX_DENOMINATOR`].
    /// Writers refuse outside it, because the reader would refuse the record.
    ///
    /// ```
    /// use pdfcer_dimension::units::FractionMode;
    /// assert!(FractionMode::Decimal { places: 3 }.is_storable());
    /// assert!(!FractionMode::Fraction { denominator: 0, reduce: true }.is_storable());
    /// ```
    #[must_use]
    pub const fn is_storable(self) -> bool {
        match self {
            Self::Decimal { places } => places <= MAX_PLACES,
            Self::Fraction { denominator, .. } => {
                denominator >= 1 && denominator <= MAX_DENOMINATOR
            }
        }
    }
}
