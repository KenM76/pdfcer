//! Edits to one ce dimension's geometry, display and style.

use pdfcer_geom::geometry::Point;
use pdfcer_geom::lines::AxisConstraint;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;

use super::DimensionEditError as E;
use super::anchors::follow_anchors;
use super::model::{
    check_document, check_sidecar, commit_model, group_of, open_model, read_model, refuse_locked,
};
use super::vertex::check_area_kind;
use crate::{
    DimensionEnd, DimensionId, DimensionKind, FractionMode, Resolved, StyleOverrides, Tolerance,
    line_type_scale_in_range, opacity_in_range, resolve_style,
};

/// What [`rotate_dimension`] did. The measured value is not reported: a
/// rotation preserves it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DimensionRotate {
    /// The ce dimension that turned.
    pub dimension: DimensionId,
    /// Degrees anticlockwise, echoed back.
    pub degrees: f64,
    /// `true` if a linear ce dimension's horizontal or vertical constraint
    /// was relaxed to aligned because the rotation invalidated it.
    pub constraint_relaxed: bool,
}

/// Move a ce dimension by `(dx, dy)` points, and the ce dimensions anchored
/// to it with it.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::move_dimension`.
pub fn move_dimension<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    dx: f64,
    dy: f64,
) -> Result<Vec<Resolved>, E> {
    let core = host.core();
    let mut model = open_model(core)?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    refuse_locked(core, record.annot)?;
    record.kind = record.kind.clone().translated(dx, dy);
    let (ids, followed) = follow_anchors(core, &mut model, dimension);
    commit_model(host, &model, &ids, CommandKind::MoveDimension)?;
    Ok(followed)
}

/// Turn a ce dimension `degrees` anticlockwise about `pivot`.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::rotate_dimension`.
pub fn rotate_dimension<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    pivot: (f64, f64),
    degrees: f64,
) -> Result<(DimensionRotate, Vec<Resolved>), E> {
    let core = host.core();
    check_document(core)?;
    if !degrees.is_finite() {
        return Err(E::ResizeFactorInvalid {
            axis: "degrees",
            value: degrees,
        });
    }
    check_sidecar(core)?;
    let mut model = read_model(core);
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let mut rotated = record
        .kind
        .clone()
        .rotated(Point::new(pivot.0, pivot.1), degrees.to_radians());

    // A horizontal or vertical constraint measures a page-axis projection; on
    // turned points it would measure a different length, so it is relaxed to
    // the aligned length, which a rotation preserves. A full turn moves no
    // point, so it leaves the constraint alone.
    let is_full_turn = (degrees % 360.0).abs() < 1e-9;
    let mut constraint_relaxed = false;
    if !is_full_turn
        && let DimensionKind::Linear { constraint, .. } = &mut rotated
        && !matches!(constraint, AxisConstraint::Aligned)
    {
        *constraint = AxisConstraint::Aligned;
        constraint_relaxed = true;
    }
    record.kind = rotated;

    let (ids, followed) = follow_anchors(core, &mut model, dimension);
    commit_model(host, &model, &ids, CommandKind::RotateDimension)?;
    let outcome = DimensionRotate {
        dimension,
        degrees,
        constraint_relaxed,
    };
    Ok((outcome, followed))
}

/// Set or clear one end's own extension-line gap on a linear ce dimension.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_extension_gap`.
pub fn set_dimension_extension_gap<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    end: DimensionEnd,
    gap: Option<f64>,
) -> Result<(), E> {
    let mut model = open_model(host.core())?;
    let record = model
        .dimension(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let mut kind = record.kind.clone();
    let DimensionKind::Linear { extension_gap, .. } = &mut kind else {
        return Err(E::NoExtensionLines { id: dimension.0 });
    };
    if let Some(gap) = gap {
        let style = resolve_style(group_of(&model, record)?, &record.style);
        let reach = record.kind.extension_reach(end, style).unwrap_or(0.0);
        if !gap.is_finite() || gap < 0.0 || gap >= reach {
            return Err(E::ExtensionGapOutOfRange {
                id: dimension.0,
                gap,
                reach,
            });
        }
    }
    let [gap_a, gap_b] = *extension_gap;
    *extension_gap = match end {
        DimensionEnd::A => [gap, gap_b],
        DimensionEnd::B => [gap_a, gap],
    };
    if let Some(d) = model.dimension_mut(dimension) {
        d.kind = kind;
    }
    let cleared = gap.is_none();
    commit_model(
        host,
        &model,
        &[dimension],
        CommandKind::SetDimensionExtensionGap { end, cleared },
    )
}

/// Show a circular ce dimension as a diameter or a radius.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_display`.
pub fn set_dimension_display<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    diameter: bool,
) -> Result<(), E> {
    let mut model = open_model(host.core())?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let DimensionKind::Circular { show_diameter, .. } = &mut record.kind else {
        return Err(E::NotACircularDimension { id: dimension.0 });
    };
    *show_diameter = diameter;
    let kind = CommandKind::SetDimensionDisplay {
        show_diameter: diameter,
    };
    commit_model(host, &model, &[dimension], kind)
}

/// Show a perimeter ce dimension as an enclosed area or a path length.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_area`.
pub fn set_dimension_area<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    shown: bool,
) -> Result<(), E> {
    let mut model = open_model(host.core())?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let DimensionKind::Perimeter { area, .. } = &mut record.kind else {
        return Err(E::DimensionHasNoVertices { id: dimension.0 });
    };
    *area = shown;
    check_area_kind(&record.kind)?;
    let kind = CommandKind::SetDimensionArea { area: shown };
    commit_model(host, &model, &[dimension], kind)
}

/// Replace a ce dimension's own style overrides; how many it now has.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_style`.
pub fn set_dimension_style<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    style: StyleOverrides,
) -> Result<usize, E> {
    let mut model = open_model(host.core())?;
    check_style(style.tolerance, style.opacity, style.line_type_scale)?;
    check_storable(style.fraction)?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    record.style = style;
    let overrides = style.count();
    let kind = CommandKind::SetDimensionStyle { overrides };
    commit_model(host, &model, &[dimension], kind)?;
    Ok(overrides)
}

/// Refuse a style field out of its range; an unset one passes.
pub(super) fn check_style(
    tolerance: Option<Tolerance>,
    opacity: Option<f64>,
    line_type_scale: Option<f64>,
) -> Result<(), E> {
    if let Some(t) = tolerance {
        t.validate().map_err(|e| E::InvalidTolerance {
            reason: e.to_string(),
        })?;
    }
    if let Some(value) = opacity.filter(|a| !opacity_in_range(*a)) {
        return Err(E::MarkupOpacityOutOfRange { value });
    }
    match line_type_scale.filter(|v| !line_type_scale_in_range(*v)) {
        Some(value) => Err(E::LineTypeScaleOutOfRange { value }),
        None => Ok(()),
    }
}

/// Refuse a number format the sidecar could not read back.
pub(super) fn check_storable(fraction: Option<FractionMode>) -> Result<(), E> {
    match fraction {
        Some(fraction) if !fraction.is_storable() => Err(E::DimensionFormatOutOfRange { fraction }),
        _ => Ok(()),
    }
}
