//! The ce dimension feature handle: every ce dimension verb, reached as
//! `session.dimensions()` (queries) or `session.dimensions_mut()` (edits).
//!
//! The verbs live on the generic handles in
//! `pdfcer_dimension::verbs::dimension_handle`, over [`EditSession`].
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`]. Its `note` ends `forwarder: gui` or `forwarder: engine`;
//! a `gui` forwarder is deleted only when `pdfcer-gui` reports the migration,
//! an `engine` one two releases after `since` (decision 234 item 3a).

mod forwarders;

use crate::dimension::Resolved;
use crate::edit::*;
use pdfcer_dimension::verbs::dimension_handle as handle;

/// Read-only ce dimension queries on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::dimensions`].
pub type Dimensions<'a> = handle::Dimensions<'a, EditSession>;

/// ce dimension edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::dimensions_mut`].
pub type DimensionsMut<'a> = handle::DimensionsMut<'a, EditSession>;

impl handle::DimensionHost for EditSession {
    type Error = EditError;

    fn set_anchor_report(&mut self, report: Vec<Resolved>) {
        self.anchor_report = report;
    }

    fn anchor_report(&self) -> &[Resolved] {
        &self.anchor_report
    }
}

impl EditSession {
    /// The ce dimension queries of this session.
    pub fn dimensions(&self) -> Dimensions<'_> {
        Dimensions::new(self)
    }

    /// The ce dimension edits of this session.
    pub fn dimensions_mut(&mut self) -> DimensionsMut<'_> {
        DimensionsMut::new(self)
    }
}
