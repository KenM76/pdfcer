//! Coverage warnings: Acrobat Output Preview's *Total area coverage* and
//! *Rich black* as per-pixel masks. The rules live in [`pdfcer_ink`]; this
//! module carries up to three of them through one collapse as the RGB
//! channels of a raster and reads the masks back.

pub use pdfcer_ink::coverage::{CoverageMask, CoverageWarning};

use crate::{SeparationsError, check_plane};

/// Up to three rules collapsed in one render, one per RGB channel.
pub type RuleSlots = [Option<CoverageWarning>; 3];

/// The first three of `rules` as slots; extra rules are ignored.
#[must_use]
pub fn rule_slots(rules: &[CoverageWarning]) -> RuleSlots {
    let mut slots: RuleSlots = [None; 3];
    for (slot, &w) in slots.iter_mut().zip(rules) {
        *slot = Some(w);
    }
    slots
}

/// One pixel's RGB mask bytes: channel `i` is 255 where `rules[i]` is broken
/// by the ink (`process` CMYK, `spots` the spot tints, each `0.0..=1.0`), 0
/// elsewhere or for an empty slot.
#[must_use]
pub fn rule_channels(rules: &RuleSlots, process: [f32; 4], spots: &[f32]) -> [u8; 3] {
    rules.map(|w| {
        if w.is_some_and(|w| w.flags(process, spots)) {
            255
        } else {
            0
        }
    })
}

/// The mask carried in channel `channel` (0 red, 1 green, anything else
/// blue) of the RGBA mask raster `rgba`: a pixel is flagged where the byte
/// is above 127.
///
/// # Errors
///
/// [`SeparationsError::PlaneSize`] when `rgba` is not exactly
/// `width * height * 4` bytes.
pub fn mask_from_channel(
    width: u32,
    height: u32,
    rgba: &[u8],
    channel: usize,
) -> Result<CoverageMask, SeparationsError> {
    check_plane(width, height, 4, rgba.len())?;
    let channel = channel.min(2);
    let mask: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| u8::from(px.get(channel).is_some_and(|&v| v > 127)))
        .collect();
    Ok(CoverageMask::from_mask(width, height, mask))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn rules_flag_their_own_channel() {
        let rules = rule_slots(&[
            CoverageWarning::TotalAreaCoverage { limit_percent: 300 },
            CoverageWarning::RichBlack {
                black_start_percent: 95,
            },
        ]);
        assert_eq!(rule_channels(&rules, [1.0; 4], &[]), [255, 255, 0]);
        assert_eq!(rule_channels(&rules, [0.0, 0.0, 0.0, 1.0], &[]), [0, 0, 0]);
    }

    #[test]
    fn a_channel_reads_back_as_a_mask() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
        let red = mask_from_channel(2, 1, &rgba, 0).expect("sized");
        assert_eq!(red.mask, vec![1, 0]);
        assert_eq!(red.flagged, 1);
        assert_eq!(
            mask_from_channel(2, 1, &rgba, 1).expect("sized").mask,
            vec![0, 1]
        );
    }
}
