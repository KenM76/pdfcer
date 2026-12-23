//! The ce dimension feature handles, generic over the session that hosts
//! them (`pdfcer_core::edit::Dimensions` and `DimensionsMut` wrap these over
//! `EditSession`): every ce dimension verb that needs no more of the session
//! than [`DimensionHost`] names.

mod anchor;
mod author;
mod centre_mark;
mod circle;
mod geometry;
mod groups;
mod props;
mod read;
mod unit_group;
mod unit_read;

use pdfcer_geom::geometry::Point;
use pdfcer_model::object::ObjId;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;

use super::{
    CentreMarkHost, CentreMarkOutcome, DimensionEditError, DimensionLabelChange, DimensionRotate,
    GroupDeletion, VertexEdit, VertexOutcome,
};
use crate::{
    Anchor, AnchorOutcome, AnchorState, CentreMarkSpec, DimStandard, DimensionId, DimensionKind,
    DimensionModel, DimensionPreview, GroupId, MeasurementDisplay, NumberFormat, Resolved,
    ScaleState, Unit,
};

/// What the ce dimension handles need of the session beyond
/// [`SessionHost`].
pub trait DimensionHost: SessionHost {
    /// The host's refusal type; every error the handles' bodies raise
    /// converts into it.
    type Error: From<DimensionEditError>;

    /// Keep the anchor report the last verb returned beside its own outcome,
    /// for the host's `last_anchor_resolutions` query.
    fn set_anchor_report(&mut self, report: Vec<Resolved>);

    /// The anchor report of the newest command; empty after any other
    /// commit, undo or redo.
    fn anchor_report(&self) -> &[Resolved];
}

/// Read-only ce dimension queries; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Dimensions<'a, H> {
    /// The borrowed host.
    pub session: &'a H,
}

impl<H> Clone for Dimensions<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Dimensions<'_, H> {}

impl<'a, H> Dimensions<'a, H> {
    /// The ce dimension queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// ce dimension edits over a mutable borrow of the host: each verb commits
/// one undoable command.
#[derive(Debug)]
pub struct DimensionsMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> DimensionsMut<'a, H> {
    /// The ce dimension edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: DimensionHost> DimensionsMut<'_, H> {
    /// Keep the anchor report a verb returned beside its own outcome, for
    /// `Dimensions::last_anchor_resolutions`.
    pub fn reported<T>(&mut self, (outcome, report): (T, Vec<Resolved>)) -> T {
        self.session.set_anchor_report(report);
        outcome
    }
}
