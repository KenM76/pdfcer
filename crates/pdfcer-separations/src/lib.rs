//! # pdfcer-separations: separation analysis over plain buffers
//!
//! The headless ink-coverage logic that works on separated sample planes and
//! ink lists, with no page renderer in its dependency tree: total area
//! coverage regions ([`measure_regions`]), the CMYK soft-proof transform
//! ([`SoftProof`]), plate grey arithmetic ([`to_plate_grey`]) and the
//! coverage-warning masks ([`mask_from_channel`]). `pdfcer-render` renders a
//! page in ink, calls these, and re-exports them at its original paths.
//!
//! Every input is a slice or a value; a buffer whose length disagrees with its
//! stated dimensions is a [`SeparationsError`], never a panic. No GUI or
//! network dependency.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod coverage_warning;
mod plates;
mod soft_proof;
mod tac;

pub use coverage_warning::{
    CoverageMask, CoverageWarning, RuleSlots, mask_from_channel, rule_channels, rule_slots,
};
pub use plates::{plate_channel_grey, to_plate_grey, write_plate_channel};
pub use soft_proof::{MAX_SOFT_PROOF_PROFILE_BYTES, ProofTransform, SoftProof, SoftProofError};
pub use tac::{
    RenderApproximations, TacPlane, disclose, measure_regions, readout_bytes, readout_tenths,
    request_scale,
};

/// A buffer disagreed with the dimensions it was supplied with.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SeparationsError {
    /// `len` samples cannot fill a `width` by `height` plane.
    #[error("a {width} x {height} plane needs {expected} samples, but {len} were given")]
    PlaneSize {
        /// Pixels across.
        width: u32,
        /// Pixels down.
        height: u32,
        /// The samples the dimensions call for (saturated on overflow).
        expected: usize,
        /// The samples given.
        len: usize,
    },
}

/// `width * height * per_pixel` samples, saturating on overflow so an
/// oversized count compares unequal to any real buffer.
pub(crate) fn plane_samples(width: u32, height: u32, per_pixel: usize) -> usize {
    (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(per_pixel)
}

/// Checks that `len` samples fill the plane exactly.
pub(crate) fn check_plane(
    width: u32,
    height: u32,
    per_pixel: usize,
    len: usize,
) -> Result<(), SeparationsError> {
    let expected = plane_samples(width, height, per_pixel);
    if expected == len {
        Ok(())
    } else {
        Err(SeparationsError::PlaneSize {
            width,
            height,
            expected,
            len,
        })
    }
}
