//! Centre marks, and the drawn circle of a circular ce dimension.

use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::DimensionEditError as E;
use super::anchors::follow_anchors;
use super::model::{commit_model, open_model, read_model};
use crate::{CentreMarkSpec, DimensionId, DimensionKind, Resolved};

/// Which ce dimensions carry a centre mark, and the one each carries now:
/// the answer to [`centre_mark_host`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum CentreMarkHost {
    /// A radius/diameter ce dimension ([`DimensionKind::Circular`]); its mark
    /// is optional, so [`set_centre_mark`] accepts `None`.
    Circular {
        /// The mark it carries now, if any.
        mark: Option<CentreMarkSpec>,
    },
    /// A standalone centre mark ([`DimensionKind::CentreMark`]); the mark is
    /// the whole object, so it can be replaced but not cleared (delete the
    /// ce dimension instead).
    Standalone {
        /// The mark it carries.
        mark: CentreMarkSpec,
    },
}

impl CentreMarkHost {
    /// The mark carried now, if any.
    #[must_use]
    pub fn mark(self) -> Option<CentreMarkSpec> {
        match self {
            Self::Circular { mark } => mark,
            Self::Standalone { mark } => Some(mark),
        }
    }

    /// Whether `set_centre_mark(id, None)` is accepted: true only for a
    /// radius/diameter ce dimension.
    #[must_use]
    pub fn can_clear(self) -> bool {
        matches!(self, Self::Circular { .. })
    }
}

/// What [`set_centre_mark`] changed beyond the mark itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct CentreMarkOutcome {
    /// The value label moved. A radius/diameter ce dimension with no stored
    /// text distance puts its label outside the rim while it carries a mark,
    /// so adding or removing one moves the label; a shell discloses that off
    /// the page ("label moved outside the rim to clear the centre mark").
    /// Always `false` for a standalone mark, which has no label.
    pub label_moved: bool,
}

/// Refuse a degenerate centre line or centre mark before anything is written.
pub(super) fn check_centre_kind(kind: &DimensionKind) -> Result<(), E> {
    let reason = match *kind {
        DimensionKind::CentreLine { a, b } if !(a.is_finite() && b.is_finite()) => {
            "an end is not a finite point"
        }
        DimensionKind::CentreLine { a, b } if (b.x - a.x).hypot(b.y - a.y) <= f64::EPSILON => {
            "its two ends coincide"
        }
        DimensionKind::CentreMark { fit, .. }
        | DimensionKind::Circular {
            fit,
            centre_mark: Some(_),
            ..
        } if !(fit.center.is_finite() && fit.radius.is_finite() && fit.radius > 0.0) => {
            "the circle needs a finite centre and a positive radius"
        }
        DimensionKind::CentreMark { mark, .. }
        | DimensionKind::Circular {
            centre_mark: Some(mark),
            ..
        } if !mark.angle.is_finite() => "the centre mark's angle is not finite",
        _ => return Ok(()),
    };
    Err(E::CentreGeometryDegenerate { reason })
}

/// The centre mark a ce dimension carries, or could carry.
#[must_use]
pub fn centre_mark_host(core: &SessionCore, dimension: DimensionId) -> Option<CentreMarkHost> {
    match read_model(core).dimension(dimension)?.kind {
        DimensionKind::Circular { centre_mark, .. } => {
            Some(CentreMarkHost::Circular { mark: centre_mark })
        }
        DimensionKind::CentreMark { mark, .. } => Some(CentreMarkHost::Standalone { mark }),
        _ => None,
    }
}

/// Set, replace or clear a ce dimension's centre mark.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_centre_mark`.
pub fn set_centre_mark<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    mark: Option<CentreMarkSpec>,
) -> Result<(CentreMarkOutcome, Vec<Resolved>), E> {
    let id = dimension.0;
    let core = host.core();
    let mut model = open_model(core)?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let before = record.kind.circular_text_distance();
    match (&mut record.kind, mark) {
        (DimensionKind::Circular { centre_mark, .. }, m) => *centre_mark = m,
        (DimensionKind::CentreMark { mark: slot, .. }, Some(m)) => *slot = m,
        (DimensionKind::CentreMark { .. }, None) => return Err(E::CentreMarkRequired { id }),
        _ => return Err(E::NotACentreMarkHost { id }),
    }
    check_centre_kind(&record.kind)?;
    let label_moved = record.kind.circular_text_distance() != before;

    let (ids, followed) = follow_anchors(core, &mut model, dimension);
    let present = mark.is_some();
    commit_model(host, &model, &ids, CommandKind::SetCentreMark { present })?;
    Ok((CentreMarkOutcome { label_moved }, followed))
}

/// Show or hide the circle a circular ce dimension measures.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_circular_circle_shown`.
pub fn set_circular_circle_shown<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    shown: bool,
) -> Result<(), E> {
    let mut model = open_model(host.core())?;
    let record = model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?;
    let DimensionKind::Circular { show_circle, .. } = &mut record.kind else {
        return Err(E::NotACircularDimension { id: dimension.0 });
    };
    *show_circle = shown;
    let kind = CommandKind::SetCircularCircleShown { shown };
    commit_model(host, &model, &[dimension], kind)
}
