//! Whether a markup spec draws anything.

use super::MarkupAuthorFault;
use crate::annot_author::MarkupSpec;
use crate::annot_author::spec_kind::vertex_shortfall;

/// Refuse a [`MarkupSpec`] whose geometry cannot draw.
///
/// The border-effect intensity is judged first because it is a property of
/// the request rather than of the geometry; then "no points at all" and "too
/// few points for this shape" are reported as different facts, since a caller
/// acts on them differently.
///
/// # Errors
///
/// [`MarkupAuthorFault::BorderEffectIntensityOutOfRange`] for a `/Cloud` or
/// `/Square` intensity outside `0.0..=2.0` or not finite;
/// [`MarkupAuthorFault::EmptyGeometry`] when the spec lists no points;
/// [`MarkupAuthorFault::TooFewVertices`] when it lists fewer than the shape
/// needs.
pub fn validate_geometry(spec: &MarkupSpec) -> Result<(), MarkupAuthorFault> {
    let intensity = match spec {
        MarkupSpec::Cloud { intensity, .. } => Some(*intensity),
        MarkupSpec::Square { border_effect, .. } => *border_effect,
        _ => None,
    };
    if let Some(i) = intensity
        && (!i.is_finite() || !(0.0..=2.0).contains(&i))
    {
        return Err(MarkupAuthorFault::BorderEffectIntensityOutOfRange { given: i });
    }
    match vertex_shortfall(spec) {
        None => Ok(()),
        Some((_, _, 0)) => Err(MarkupAuthorFault::EmptyGeometry),
        Some((subtype, needed, given)) => Err(MarkupAuthorFault::TooFewVertices {
            subtype,
            needed,
            given,
        }),
    }
}
