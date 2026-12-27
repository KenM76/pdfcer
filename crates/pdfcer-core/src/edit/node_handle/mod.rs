//! The path node editing handle, reached as `session.objects_mut().nodes()`: moving,
//! inserting, converting and deleting nodes, control handles, segments and
//! subpaths. Every verb edits, so there is no read handle.
//! The verbs live on the generic handle in `pdfcer_vector::verbs::node_handle`.

use crate::edit::*;
use pdfcer_vector::verbs::node_handle as handle;

/// Edits, from [`ObjectsMut::nodes`].
pub type NodesMut<'a> = handle::NodesMut<'a, EditSession>;

impl handle::NodeHost for EditSession {
    type Error = EditError;
}

impl EditSession {
    /// Deprecated: use `session.objects_mut().nodes()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.objects_mut().nodes(); forwarder: gui"
    )]
    pub const fn nodes_mut(&mut self) -> NodesMut<'_> {
        self.objects_mut().nodes()
    }
}
