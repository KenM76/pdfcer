//! The path node editing handle, reached as `session.nodes_mut()`: moving,
//! inserting, converting and deleting nodes, control handles, segments and
//! subpaths. Every verb edits, so there is no read handle.
//! The verbs live on the generic handle in `pdfcer_vector::verbs::node_handle`.

use crate::edit::*;
use pdfcer_vector::verbs::node_handle as handle;

/// Edits, from [`EditSession::nodes_mut`].
pub type NodesMut<'a> = handle::NodesMut<'a, EditSession>;

impl handle::NodeHost for EditSession {
    type Error = EditError;
}

impl EditSession {
    /// The nodes edits of this session.
    pub const fn nodes_mut(&mut self) -> NodesMut<'_> {
        handle::NodesMut::new(self)
    }
}
