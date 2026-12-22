//! Fitting decoded samples to the size the image dictionary declares.

use super::Blocker;

/// `samples` cut or zero-padded to exactly `expected` bytes. Zero padding is
/// what a viewer paints for a missing tail and is already "cleared", and
/// truncation drops data, so both only ever remove information. A size no
/// allocation can hold is refused rather than aborting the process.
pub(super) fn padded(mut samples: Vec<u8>, expected: usize) -> Result<Vec<u8>, Blocker> {
    samples
        .try_reserve_exact(expected.saturating_sub(samples.len()))
        .map_err(|_| format!("its declared size ({expected} bytes) is too large to decode"))?;
    samples.resize(expected, 0);
    Ok(samples)
}
