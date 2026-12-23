//! The AcroForm and XFA form feature handle: every form-field verb, reached
//! as `session.forms()` (queries) or `session.forms_mut()` (edits).
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`], deleted when `pdfcer-gui` reports the migration
//! (decision 234 item 3a).

mod forwarders;
mod kernel;

use crate::edit::*;
use pdfcer_forms::verbs::form_handle::{self, FormsHost};

/// Read-only form-field queries on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::forms`]. The verbs live on
/// the generic handle in `pdfcer_forms::verbs::form_handle`, which this wraps
/// so the session's own extension verbs can add methods to it.
#[derive(Debug, Clone, Copy)]
pub struct Forms<'a> {
    pub(in crate::edit) inner: form_handle::Forms<'a, EditSession>,
}

/// Form-field edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::forms_mut`].
#[derive(Debug)]
pub struct FormsMut<'a> {
    pub(in crate::edit) inner: form_handle::FormsMut<'a, EditSession>,
}

impl<'a> std::ops::Deref for Forms<'a> {
    type Target = form_handle::Forms<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> std::ops::Deref for FormsMut<'a> {
    type Target = form_handle::FormsMut<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::DerefMut for FormsMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl FormsHost for EditSession {
    type Error = EditError;

    fn plan_adopt_widget(
        &mut self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<(AdoptOutcome, Vec<ObjectWrite>), EditError> {
        let dr_fonts = self.dr_font_objects(&[])?;
        self.adopt_plan(widget, name, &dr_fonts)
    }
}

impl EditSession {
    /// The form-field queries of this session.
    pub fn forms(&self) -> Forms<'_> {
        Forms {
            inner: form_handle::Forms::new(self),
        }
    }

    /// The form-field edits of this session.
    pub fn forms_mut(&mut self) -> FormsMut<'_> {
        FormsMut {
            inner: form_handle::FormsMut::new(self),
        }
    }
}
