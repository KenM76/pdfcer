//! The transparency compositor's pixel algebra, re-exported from
//! `pdfcer-raster` (ISO 32000-1 §11.3.6, §11.4.4, §11.4.8), plus
//! [`BlendSpace`], which classifies this crate's resolved colour spaces.

pub use pdfcer_raster::compositor::*;

/// Which side of §11.3.4 a set of colour components is on.
///
/// # Why this is a parameter and not a property of the values
///
/// Because the same four numbers mean opposite things depending on the
/// **group's blending colour space**, and the values carry no tag saying
/// which. §11.3.4 is unambiguous about the consequence:
///
/// > "The blend functions for the various blend modes are defined such
/// > that the range for each colour component **shall be 0.0 to 1.0** and
/// > that the colour space **shall be additive**. When performing blending
/// > operations in **subtractive colour spaces (`DeviceCMYK`,
/// > `Separation`, and `DeviceN`)**, the colour component values **shall
/// > be complemented (subtracted from 1.0) before the blend function is
/// > applied** and the results of the function **shall then be
/// > complemented back before being used**."
///
/// # The measurement that makes this the leading item of `Pass 97.1`
///
/// Getting it wrong is not a shade of difference. Worked by hand on suite
/// `PCS1_162`'s `Difference` cell, whose two operands are printed in the
/// file — magenta `0 1 0 0 k` under black `0 0 0 1 k`, and the surround a
/// correct engine must produce is RGB `(0, 165, 79)`:
///
/// ```text
/// complement:      cb′ = (1,0,1,1)   cs′ = (1,1,1,0)
/// |cb′ − cs′|          = (0,1,0,1)
/// complement back      = (1,0,1,0)  =  DeviceCMYK 1 0 1 0  =  GREEN
/// ```
///
/// That is the surround, exactly. Blending the same two colours in device
/// sRGB gives `(237,1,140)` in pdfcer and `(202,29,108)` in pdfium — **both
/// wrong, differently**, because both blend on the wrong side of this
/// switch. **Every suite transparency patch declares
/// `/Group /CS /DeviceCMYK` on the PAGE**, including the one whose own
/// objects are `ICCBased` RGB, so the switch is `Subtractive` for all of
/// them regardless of what the artwork is coloured in.
///
/// # A consequence worth stating, because it inverts intuition
///
/// `Multiply` and `Screen` **swap** under the complement:
/// `1 − Screen(1−cb, 1−cs) = cb × cs`. So does `Darken`/`Lighten`. A CMYK
/// `Multiply` is **not** a component-wise multiply of CMYK values, and an
/// implementation that "just multiplies the inks" has implemented `Screen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendSpace {
    /// `DeviceRGB`, `DeviceGray`, `CalRGB`, `CalGray` and `ICCBased`
    /// equivalents — the case Table 136's formulas are written for.
    Additive,
    /// `DeviceCMYK`, `Separation`, `DeviceN` and calibrated CMYK —
    /// complement before the blend function and back after it.
    Subtractive,
}

impl BlendSpace {
    /// Which side of §11.3.4 a resolved colour space falls on.
    ///
    /// # The list is the clause's, not an inference
    ///
    /// §11.3.4 names the subtractive spaces outright — *"subtractive
    /// colour spaces (`DeviceCMYK`, `Separation`, and `DeviceN`)"* — and
    /// separately requires an `ICCBased` blending space to be equivalent
    /// to one of the device families, which `crate::color` has already
    /// resolved through its `/Alternate` by the time this sees it
    /// (§8.6.5.5 / Table 66: the fallback is a *reinterpretation*, not a
    /// conversion). So a four-component `ICCBased` arrives here as
    /// `DeviceCmyk` and needs no arm of its own.
    ///
    /// # What is deliberately NOT subtractive
    ///
    /// `Indexed` — because §8.6.6.3 puts its colour values in the **base**
    /// space, so the question belongs to the base and asking it of the
    /// index is the same category error `ColorSpace::indexed_entry` exists
    /// for. It recurses.
    ///
    /// `Lab` and `Pattern` are `Additive` here only because §11.3.4
    /// **forbids** them as blending spaces outright (*"shall not be
    /// used"*), so any answer is a fallback for a malformed file. Additive
    /// is the safer fallback: it is what pdfcer does today, so a bad file
    /// changes nothing rather than inverting.
    #[must_use]
    pub fn of(space: &crate::color::ColorSpace) -> Self {
        use crate::color::ColorSpace as C;
        match space {
            C::DeviceCmyk | C::Separation { .. } | C::DeviceN { .. } => Self::Subtractive,
            C::Indexed { base, .. } => Self::of(base),
            _ => Self::Additive,
        }
    }

    /// `true` when blending here needs §11.3.4's complement.
    #[must_use]
    pub fn is_subtractive(self) -> bool {
        matches!(self, Self::Subtractive)
    }
}
