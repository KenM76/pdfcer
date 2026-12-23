//! The path node editing handle, generic over the session that hosts it
//! (`pdfcer_core::edit::NodesMut` is this over `EditSession`): moving,
//! inserting, converting and deleting nodes, control handles, segments and
//! subpaths. Every verb edits, so there is no read handle.

use super::ObjectEditError;
use super::host::ObjectHost;
use crate::outcome::FormSurgeryOutcome;
use crate::{NodeKind, Segment, SegmentKind};

mod edit;
mod in_form;
mod shape;

/// A session that hosts the node edits: an [`ObjectHost`] whose refusal type
/// every object-edit refusal converts into.
pub trait NodeHost: ObjectHost {
    /// The host's refusal type.
    type Error: From<ObjectEditError>;
}

/// Path node edits over a mutable borrow of the host: each verb commits one
/// undoable command.
#[derive(Debug)]
pub struct NodesMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> NodesMut<'a, H> {
    /// The node edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
