//! The AcroForm and XFA form feature handle: every form-field verb, reached
//! as `session.forms()` (queries) or `session.forms_mut()` (edits).

pub(in crate::edit) mod kernel;

use crate::edit::*;
use pdfcer_forms::verbs::form_handle::{self, FormsHost};

/// Read-only form-field queries; a `Copy` borrow from [`EditSession::forms`].
/// The verbs live on the generic handle in `pdfcer_forms::verbs::form_handle`.
pub type Forms<'a> = form_handle::Forms<'a, EditSession>;

/// Form-field edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// A newtype over the generic handle only because the XFA fill and
/// materialise verbs need a forms-to-xfa edge `pdfcer-forms` cannot have.
///
/// Obtain it with [`EditSession::forms_mut`].
#[derive(Debug)]
pub struct FormsMut<'a> {
    pub(in crate::edit) inner: form_handle::FormsMut<'a, EditSession>,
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
        let dr_fonts = crate::edit::form_handle::kernel::dr_font_objects(self, &[])?;
        crate::edit::authoring::adopt_plan(self, widget, name, &dr_fonts)
    }

    fn plan_adopt_preview(
        &self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, EditError> {
        let dr_fonts = crate::edit::form_handle::kernel::planned_dr_font_objects(self, &[])?;
        crate::edit::authoring::adopt_plan(self, widget, name, &dr_fonts)
            .map(|(outcome, _)| outcome)
    }
}

impl EditSession {
    /// The form-field queries of this session.
    pub fn forms(&self) -> Forms<'_> {
        Forms::new(self)
    }

    /// The form-field edits of this session.
    pub fn forms_mut(&mut self) -> FormsMut<'_> {
        FormsMut {
            inner: form_handle::FormsMut::new(self),
        }
    }
}
