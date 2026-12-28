//! Which ink, overprint and spot planes a sampled image carries beside its
//! sRGB texels (§11.7.4.3, Table 149).

use pdfcer_color::color::CmykIntent;

use super::{Space, SpotColorant};
use crate::overprint::SourceKind;

/// Table 149's row for an image in `space`, when it is row 3: a direct
/// `Separation`/`DeviceN` image, or an `/Indexed` image over one.
pub(super) fn overprint_source(space: &Space) -> Option<SourceKind> {
    // Table 149's row for this image, and — for an `/Indexed` image — the
    // per-entry authored tints it selects over. Computed once
    // per image: the texel loop cannot re-match on `space` per pixel.
    //
    // Two shapes reach row 3: a DIRECT `Separation`/`DeviceN` image, whose
    // tints are the texel's own components, and an `/Indexed` image over such
    // a base, whose tints come from the palette. Both are common in print
    // files — the suite's own overprint patches use the second exclusively.
    //
    // Every other row is deliberately dropped to `None` here rather than
    // carried: a process source is `c_s` in all three of Table 149's columns,
    // so an ordinary paint of it already IS the overprint result and there is
    // nothing for the compositor to select between.
    match space {
        Space::Indexed {
            base_icc_managed: false,
            overprint: Some(o),
            ..
        } => Some(o.kind.clone()),
        Space::Special { cs, .. } => match crate::overprint::classify(
            cs,
            true,
            // NOT a policy read, deliberately, and this is the one place
            // in the codebase where passing a literal is MORE honest than
            // threading the operator's setting through.
            //
            // `in_image_sample` is `true` here, and `classify` refuses to
            // upgrade a sampled image under ANY scope — Table 149 gives
            // `DeviceCmykDirect` the qualifier "and not in a sampled image",
            // so a CMYK image already falls to `OtherProcess` where `OPM 0`
            // and `OPM 1` are identical. Reading `policy.overprint_zero_tint_scope`
            // here would imply the operator's choice reaches this call. It
            // cannot, and a reader would have to go and prove that.
            //
            // Pinned by `a_grey_image_is_never_upgraded_whatever_the_scope`,
            // so if the `!in_image_sample` guard is ever removed this becomes
            // a failing test rather than a stale comment.
            pdfcer_color::policy::OverprintZeroTintScope::DeviceCmykOnly,
        ) {
            Some(k @ crate::overprint::SourceKind::SeparationOrDeviceN { .. }) => Some(k),
            _ => None,
        },
        _ => None,
    }
}

/// The spot colorants an image can deposit (`Pass 238.0`), and for a
/// direct `Separation`/`DeviceN` image the component index each reads.
///
/// For an `/Indexed` image the palette build already resolved names, curves
/// and per-entry tints; for a direct image the tints are the texel's own
/// components and the curves are built here, once per image.
pub(super) fn spot_colorants(
    space: &Space,
    op_kind: Option<&SourceKind>,
    readable: usize,
    intent: CmykIntent,
) -> (Vec<SpotColorant>, Vec<usize>) {
    match (space, op_kind) {
        (
            Space::Indexed {
                overprint: Some(o), ..
            },
            Some(_),
        ) => (o.spot_colorants.clone(), Vec::new()),
        (Space::Special { cs, .. }, Some(kind)) => {
            let slots = crate::overprint::authored_spots(kind, &vec![0.0_f32; readable]);
            let colorants = slots
                .iter()
                .map(|(component, name, _)| {
                    (
                        std::sync::Arc::from(*name),
                        std::sync::Arc::new(crate::overprint::spot_lut(
                            cs, *component, readable, intent,
                        )),
                    )
                })
                .collect();
            (colorants, slots.iter().map(|(c, _, _)| *c).collect())
        }
        _ => (Vec::new(), Vec::new()),
    }
}
