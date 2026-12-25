//! Whether a run can be edited at all.

use super::TextEdits;
use crate::verbs::host::TextHost;
use crate::{EditError, EditRequest, EditTarget};
use pdfcer_model::span::ByteSpan;

impl<H: TextHost> TextEdits<'_, H> {
    /// [`Self::edit_capability`] for the buffer `target` names: the page's
    /// own content, or the form XObject a run's provenance places it in.
    ///
    /// `span` is a byte range in that buffer (the form's decoded content for
    /// [`EditTarget::Form`]). The answer is the run-level refusal
    /// [`TextEditsMut::edit_text`](super::TextEditsMut::edit_text) would give for the same [`EditRequest`] with the
    /// same `target`, including the form-only refusals. [`EditTarget::Auto`]
    /// asks about the page's content, as [`Self::edit_capability`] does.
    ///
    /// # Errors
    ///
    /// The [`EditError`] an edit of this run would raise;
    /// [`EditError::PinnedSpanNotFound`] when `span` names no show operator
    /// in the buffer; [`EditError::NoMatch`] when the page paints no form
    /// with that object number.
    pub fn edit_capability_for(
        self,
        page_index: usize,
        span: ByteSpan,
        target: EditTarget,
    ) -> Result<(), EditError> {
        let EditTarget::Form { object } = target else {
            return self.edit_capability(page_index, span);
        };
        let mut req = EditRequest::whole_operator(page_index, span, "");
        req.target = target;
        self.session.form_edit_check(&req, object)
    }
}
