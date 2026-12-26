//! The form feature handles, generic over the session that hosts them
//! (`pdfcer_core::edit::Forms` and `FormsMut` wrap these over `EditSession`):
//! every AcroForm field verb that needs no more of the session than
//! [`FormsHost`] names.

mod actions;
mod author_button;
mod author_text;
mod batch;
mod choice;
mod delete;
mod field_edit;
mod field_set;
mod fill;
mod guards;
mod maintain;
mod read;
mod regroup;
mod reset;
mod rich_runs;
mod structure;
mod widget_angle;
mod widget_edit;
mod widgets;

pub use delete::FieldCut;
pub use fill::RichFillOutcome;

use pdfcer_model::object::ObjId;
use pdfcer_session::history::ObjectWrite;

use super::{FormEditError, FormHost};
use crate::verbs::author_outcome::AdoptOutcome;

/// Names every item the handle bodies use, so each file imports one line.
mod prelude {
    pub(super) use crate::field_action::{
        ButtonAction, ButtonActionChange, ButtonActionState, FieldScriptChange,
    };
    pub(super) use crate::verbs::FormEditError;
    pub(super) use crate::verbs::author_outcome::{
        AdoptOutcome, FieldAuthorOutcome, FieldDefaults,
    };
    pub(super) use crate::verbs::author_spec::{
        NewCheckBox, NewChoiceField, NewPushButton, NewRadioButton, NewTextField,
    };
    pub(super) use crate::verbs::field_edit_types::{FieldEdit, FieldEditOutcome};
    pub(super) use crate::verbs::widget_edit_types::{WidgetEdit, WidgetEditOutcome};
    pub(super) use crate::verbs::*;
    pub(super) use pdfcer_model::crypto::PermissionBit;
    pub(super) use pdfcer_model::object::ObjId;
    pub(super) use pdfcer_model::page_tree;
    pub(super) use pdfcer_session::apply::commit;
    pub(super) use pdfcer_session::fold::coalesce;
    pub(super) use pdfcer_session::history::Command;
    pub(super) use pdfcer_session::kind::CommandKind;
    pub(super) use pdfcer_session::session::encryption_forbids;
    pub(super) use std::collections::BTreeMap;
}

/// What the form handles need of the session beyond [`FormHost`].
pub trait FormsHost: FormHost {
    /// The host's refusal type; every error the handles' bodies raise
    /// converts into it.
    type Error: From<FormEditError>;

    /// Plan adopting `widget` as a top-level field named `name`: the outcome
    /// and the writes the adoption consists of, staging nothing.
    ///
    /// # Errors
    ///
    /// The adoption planner's refusals, plus the encryption and
    /// certification guards.
    fn plan_adopt_widget(
        &mut self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<(AdoptOutcome, Vec<ObjectWrite>), <Self as FormsHost>::Error>;

    /// What adopting `widget` as a top-level field named `name` would do,
    /// by the same planner and guards as [`Self::plan_adopt_widget`], with
    /// nothing staged and the host unchanged.
    ///
    /// # Errors
    ///
    /// The adoption planner's refusals, plus the encryption and
    /// certification guards.
    fn plan_adopt_preview(
        &self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, <Self as FormsHost>::Error>;
}

/// Read-only form-field queries; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Forms<'a, H> {
    session: &'a H,
}

impl<H> Clone for Forms<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Forms<'_, H> {}

impl<'a, H> Forms<'a, H> {
    /// The form-field queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// Form-field edits over a mutable borrow of the host: each verb commits one
/// undo entry.
#[derive(Debug)]
pub struct FormsMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> FormsMut<'a, H> {
    /// The form-field edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
