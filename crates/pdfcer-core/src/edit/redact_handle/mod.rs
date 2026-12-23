//! The redaction feature handle: marking areas, marking from a search or a
//! pattern, applying marks, and listing or removing hidden metadata, reached
//! as `session.redaction()` (queries and the redacting save) or
//! `session.redaction_mut()` (edits). The names collide with no other
//! [`EditSession`] method.
//!
//! Marking and applying live on the generic handles in
//! `pdfcer_redact::verbs::redact_handle`; the search and metadata verbs need
//! session machinery and extend the wrappers here.
//!
//! Applying a redaction is the one exception to minimal-diff saving: the
//! covered content is removed, not hidden (`ARCHITECTURE.md` §5). Each verb
//! keeps a `#[deprecated]` forwarder of its old name on [`EditSession`],
//! deleted when `pdfcer-gui` reports the migration (decision 234 item 3a).

mod forwarders;
mod search;

use crate::edit::*;
use pdfcer_redact::verbs::redact_handle as handle;

/// Read-only redaction queries on an [`EditSession`], and the save that
/// applies pending marks to its output only.
///
/// A `Copy` borrow; obtain it with [`EditSession::redaction`]. The verbs live
/// on the generic handle in `pdfcer_redact::verbs::redact_handle`, which this wraps
/// so the session's own extension verbs can add methods to it.
#[derive(Debug, Clone, Copy)]
pub struct Redactions<'a> {
    pub(in crate::edit) inner: handle::Redactions<'a, EditSession>,
}

/// Redaction edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::redaction_mut`].
#[derive(Debug)]
pub struct RedactionsMut<'a> {
    pub(in crate::edit) inner: handle::RedactionsMut<'a, EditSession>,
}

impl<'a> std::ops::Deref for Redactions<'a> {
    type Target = handle::Redactions<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> std::ops::Deref for RedactionsMut<'a> {
    type Target = handle::RedactionsMut<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::DerefMut for RedactionsMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl handle::RedactHost for EditSession {
    type Error = EditError;

    fn redact_current_state(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::redact::RedactionReport), crate::redact::RedactError> {
        Self::redact_current_state(self, options)
    }

    fn adopt_redacted_base(&mut self, new_base: Document) {
        let order = self.quad_point_order;
        let redact_options = self.redact_options;
        *self = Self::new(new_base);
        self.quad_point_order = order;
        self.redact_options = redact_options;
        self.redacted = true;
    }

    fn defer_redaction(&mut self) {
        self.redaction_pending = true;
    }

    fn residual_scope(&self) -> crate::redact::ResidualScope {
        self.redact_options.residual_scope
    }

    fn set_residual_scope(&mut self, scope: crate::redact::ResidualScope) {
        self.redact_options.residual_scope = scope;
    }

    fn has_applied_redaction(&self) -> bool {
        self.redacted
    }

    fn has_pending_redaction(&self) -> bool {
        self.redaction_pending
    }

    fn cancel_pending_redaction(&mut self) {
        self.redaction_pending = false;
    }
}

impl EditSession {
    /// The redaction queries of this session.
    pub const fn redaction(&self) -> Redactions<'_> {
        Redactions {
            inner: handle::Redactions::new(self),
        }
    }

    /// The redaction edits of this session.
    pub const fn redaction_mut(&mut self) -> RedactionsMut<'_> {
        RedactionsMut {
            inner: handle::RedactionsMut::new(self),
        }
    }
}
