//! The AcroForm and XFA form feature handle: every form-field verb, reached
//! as `session.forms()` (queries) or `session.forms_mut()` (edits).
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`], deleted when `pdfcer-gui` reports the migration
//! (decision 234 item 3a).

mod actions;
mod author_button;
mod author_text;
mod choice;
mod delete;
mod error;
mod field_edit;
mod fill;
mod kernel;
mod read;
mod reset;
mod structure;
mod widget_edit;
mod widgets;

use crate::edit::*;
use crate::formclip::{FieldClipSet, FieldSetPasteOutcome, FieldSetPastePolicy};
use crate::richtext::{FlatText, Run};
use crate::xfa::{
    LayoutPage, MergeOptions, MergedForm, PaintOptions, Template, XfaFieldRef, XfaFillOutcome,
    XfaFonts,
};

/// Read-only form-field queries on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::forms`].
#[derive(Debug, Clone, Copy)]
pub struct Forms<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Form-field edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::forms_mut`].
#[derive(Debug)]
pub struct FormsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The form-field queries of this session.
    pub fn forms(&self) -> Forms<'_> {
        Forms { session: self }
    }

    /// The form-field edits of this session.
    pub fn forms_mut(&mut self) -> FormsMut<'_> {
        FormsMut { session: self }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`FormsMut::add_text_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_text_field`; forwarder: gui"
    )]
    pub fn add_text_field(&mut self, spec: &NewTextField) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_text_field(spec)
    }

    /// Forwarder for [`FormsMut::add_check_box`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_check_box`; forwarder: gui"
    )]
    pub fn add_check_box(&mut self, spec: &NewCheckBox) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_check_box(spec)
    }

    /// Forwarder for [`FormsMut::add_radio_button`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_radio_button`; forwarder: gui"
    )]
    pub fn add_radio_button(
        &mut self,
        spec: &NewRadioButton,
    ) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_radio_button(spec)
    }

    /// Forwarder for [`FormsMut::delete_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().delete_field`; forwarder: gui"
    )]
    pub fn delete_field(&mut self, fqn: &str) -> Result<FieldDeletion, EditError> {
        self.forms_mut().delete_field(fqn)
    }

    /// Forwarder for [`FormsMut::field_group_deletion_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().field_group_deletion_preview`; forwarder: gui"
    )]
    pub fn field_group_deletion_preview(
        &mut self,
        fqn: &str,
    ) -> Result<FieldGroupDeletion, EditError> {
        self.forms_mut().field_group_deletion_preview(fqn)
    }

    /// Forwarder for [`FormsMut::delete_field_group`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().delete_field_group`; forwarder: gui"
    )]
    pub fn delete_field_group(&mut self, fqn: &str) -> Result<FieldGroupDeletion, EditError> {
        self.forms_mut().delete_field_group(fqn)
    }

    /// Forwarder for [`FormsMut::delete_widget`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().delete_widget`; forwarder: gui"
    )]
    pub fn delete_widget(&mut self, fqn: &str, index: usize) -> Result<FieldDeletion, EditError> {
        self.forms_mut().delete_widget(fqn, index)
    }

    /// Forwarder for [`FormsMut::rotate_widget`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().rotate_widget`; forwarder: gui"
    )]
    pub fn rotate_widget(
        &mut self,
        fqn: &str,
        index: usize,
        degrees: i64,
    ) -> Result<WidgetRotation, EditError> {
        self.forms_mut().rotate_widget(fqn, index, degrees)
    }

    /// Forwarder for [`FormsMut::edit_widget`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().edit_widget`; forwarder: gui"
    )]
    pub fn edit_widget(
        &mut self,
        fqn: &str,
        index: usize,
        edit: &WidgetEdit,
    ) -> Result<WidgetEditOutcome, EditError> {
        self.forms_mut().edit_widget(fqn, index, edit)
    }

    /// Forwarder for [`FormsMut::edit_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().edit_field`; forwarder: gui"
    )]
    pub fn edit_field(
        &mut self,
        fqn: &str,
        edit: &FieldEdit,
    ) -> Result<FieldEditOutcome, EditError> {
        self.forms_mut().edit_field(fqn, edit)
    }

    /// Forwarder for [`FormsMut::rename_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().rename_field`; forwarder: gui"
    )]
    pub fn rename_field(&mut self, fqn: &str, new_partial: &str) -> Result<FieldRename, EditError> {
        self.forms_mut().rename_field(fqn, new_partial)
    }

    /// Forwarder for [`FormsMut::move_widget`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().move_widget`; forwarder: gui"
    )]
    pub fn move_widget(
        &mut self,
        fqn: &str,
        index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<WidgetMove, EditError> {
        self.forms_mut().move_widget(fqn, index, dx, dy)
    }

    /// Forwarder for [`Forms::field_defaults`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms().field_defaults`; forwarder: gui"
    )]
    pub fn field_defaults(&self, source: &str) -> Result<FieldDefaults, EditError> {
        self.forms().field_defaults(source)
    }

    /// Forwarder for [`FormsMut::add_push_button`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_push_button`; forwarder: gui"
    )]
    pub fn add_push_button(
        &mut self,
        spec: &NewPushButton,
    ) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_push_button(spec)
    }

    /// Forwarder for [`FormsMut::add_choice_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_choice_field`; forwarder: gui"
    )]
    pub fn add_choice_field(
        &mut self,
        spec: &NewChoiceField,
    ) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_choice_field(spec)
    }

    /// Forwarder for [`FormsMut::fill_text_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_text_field`; forwarder: gui"
    )]
    pub fn fill_text_field(&mut self, fqn: &str, text: &str) -> Result<FillOutcome, EditError> {
        self.forms_mut().fill_text_field(fqn, text)
    }

    /// Forwarder for [`FormsMut::fill_text_field_storing_password`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_text_field_storing_password`; forwarder: gui"
    )]
    pub fn fill_text_field_storing_password(
        &mut self,
        fqn: &str,
        text: &str,
    ) -> Result<FillOutcome, EditError> {
        self.forms_mut().fill_text_field_storing_password(fqn, text)
    }

    /// Forwarder for [`FormsMut::fill_text_field_downgrading_rich_text`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_text_field_downgrading_rich_text`; forwarder: gui"
    )]
    pub fn fill_text_field_downgrading_rich_text(
        &mut self,
        fqn: &str,
        text: &str,
    ) -> Result<FillOutcome, EditError> {
        self.forms_mut()
            .fill_text_field_downgrading_rich_text(fqn, text)
    }

    /// Forwarder for [`FormsMut::fill_rich_text_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_rich_text_field`; forwarder: gui"
    )]
    pub fn fill_rich_text_field(
        &mut self,
        fqn: &str,
        rv: &str,
        flat: crate::richtext::FlatText,
    ) -> Result<RichFillOutcome, EditError> {
        self.forms_mut().fill_rich_text_field(fqn, rv, flat)
    }

    /// Forwarder for [`FormsMut::set_button_state`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().set_button_state`; forwarder: gui"
    )]
    pub fn set_button_state(
        &mut self,
        fqn: &str,
        on_state: &str,
    ) -> Result<ButtonOutcome, EditError> {
        self.forms_mut().set_button_state(fqn, on_state)
    }

    /// Forwarder for [`Forms::button_action`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms().button_action`; forwarder: gui"
    )]
    pub fn button_action(&self, fqn: &str) -> Result<ButtonActionState, EditError> {
        self.forms().button_action(fqn)
    }

    /// Forwarder for [`FormsMut::set_field_format`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().set_field_format`; forwarder: gui"
    )]
    pub fn set_field_format(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::FormatHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        self.forms_mut().set_field_format(fqn, helper)
    }

    /// Forwarder for [`FormsMut::set_field_validation`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().set_field_validation`; forwarder: gui"
    )]
    pub fn set_field_validation(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::AdvisoryHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        self.forms_mut().set_field_validation(fqn, helper)
    }

    /// Forwarder for [`FormsMut::set_field_calculation`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().set_field_calculation`; forwarder: gui"
    )]
    pub fn set_field_calculation(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::CalcHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        self.forms_mut().set_field_calculation(fqn, helper)
    }

    /// Forwarder for [`FormsMut::set_button_action`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().set_button_action`; forwarder: gui"
    )]
    pub fn set_button_action(
        &mut self,
        fqn: &str,
        action: Option<ButtonAction>,
    ) -> Result<ButtonActionChange, EditError> {
        self.forms_mut().set_button_action(fqn, action)
    }

    /// Forwarder for [`FormsMut::reset_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().reset_form`; forwarder: gui"
    )]
    pub fn reset_form(&mut self, only: Option<&[String]>) -> Result<ResetOutcome, EditError> {
        self.forms_mut().reset_form(only)
    }

    /// Forwarder for [`FormsMut::set_choice_value`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().set_choice_value`; forwarder: gui"
    )]
    pub fn set_choice_value(
        &mut self,
        fqn: &str,
        selections: &[&str],
    ) -> Result<FillOutcome, EditError> {
        self.forms_mut().set_choice_value(fqn, selections)
    }

    /// Forwarder for [`Forms::export_form_data`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms().export_form_data`; forwarder: gui"
    )]
    pub fn export_form_data(&self) -> Option<crate::fdf::FormData> {
        self.forms().export_form_data()
    }

    /// Forwarder for [`FormsMut::import_form_data`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().import_form_data`; forwarder: gui"
    )]
    pub fn import_form_data(
        &mut self,
        data: &crate::fdf::FormData,
    ) -> Result<ImportOutcome, EditError> {
        self.forms_mut().import_form_data(data)
    }

    /// Forwarder for [`FormsMut::flatten_fields`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().flatten_fields`; forwarder: gui"
    )]
    pub fn flatten_fields(&mut self, names: Option<&[&str]>) -> Result<FlattenOutcome, EditError> {
        self.forms_mut().flatten_fields(names)
    }

    /// Forwarder for [`FormsMut::adopt_widget`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().adopt_widget`; forwarder: gui"
    )]
    pub fn adopt_widget(
        &mut self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, EditError> {
        self.forms_mut().adopt_widget(widget, name)
    }

    /// Forwarder for [`Forms::widget_rects`].
    #[deprecated(since = "0.194.0", note = "use `forms().widget_rects`; forwarder: gui")]
    pub fn widget_rects(&self, page_index: usize) -> Vec<(ObjId, [f64; 4])> {
        self.forms().widget_rects(page_index)
    }

    /// Forwarder for [`Forms::copy_field`].
    #[deprecated(since = "0.194.0", note = "use `forms().copy_field`; forwarder: gui")]
    pub fn copy_field(&self, fqn: &str) -> Result<crate::formclip::FieldClip, EditError> {
        self.forms().copy_field(fqn)
    }

    /// Forwarder for [`FormsMut::paste_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().paste_field`; forwarder: gui"
    )]
    pub fn paste_field(
        &mut self,
        clip: &crate::formclip::FieldClip,
        page_index: usize,
        rect: page_tree::Rect,
        policy: &crate::formclip::FieldPastePolicy,
    ) -> Result<crate::formclip::FieldPasteOutcome, EditError> {
        self.forms_mut().paste_field(clip, page_index, rect, policy)
    }

    /// Forwarder for [`FormsMut::cut_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().cut_field`; forwarder: gui"
    )]
    pub fn cut_field(&mut self, fqn: &str) -> Result<crate::formclip::FieldCut, EditError> {
        self.forms_mut().cut_field(fqn)
    }

    /// Forwarder for [`FormsMut::move_widgets_each`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().move_widgets_each`; forwarder: gui"
    )]
    pub fn move_widgets_each(
        &mut self,
        moves: &[(&str, usize, f64, f64)],
    ) -> Result<Vec<WidgetMove>, EditError> {
        self.forms_mut().move_widgets_each(moves)
    }

    /// Forwarder for [`FormsMut::delete_widgets`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().delete_widgets`; forwarder: gui"
    )]
    pub fn delete_widgets(
        &mut self,
        boxes: &[(&str, usize)],
    ) -> Result<Vec<FieldDeletion>, EditError> {
        self.forms_mut().delete_widgets(boxes)
    }

    /// Forwarder for [`Forms::copy_fields`].
    #[deprecated(since = "0.194.0", note = "use `forms().copy_fields`; forwarder: gui")]
    pub fn copy_fields(&self, fqns: &[&str]) -> Result<FieldClipSet, EditError> {
        self.forms().copy_fields(fqns)
    }

    /// Forwarder for [`FormsMut::paste_fields`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().paste_fields`; forwarder: gui"
    )]
    pub fn paste_fields(
        &mut self,
        set: &FieldClipSet,
        page_index: usize,
        origin: (f64, f64),
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
        self.forms_mut()
            .paste_fields(set, page_index, origin, policy)
    }

    /// Forwarder for [`FormsMut::paste_fields_each`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().paste_fields_each`; forwarder: gui"
    )]
    pub fn paste_fields_each(
        &mut self,
        set: &FieldClipSet,
        placements: &[(usize, (f64, f64))],
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
        self.forms_mut().paste_fields_each(set, placements, policy)
    }

    /// Forwarder for [`FormsMut::move_widget_to_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().move_widget_to_field`; forwarder: gui"
    )]
    pub fn move_widget_to_field(
        &mut self,
        fqn: &str,
        index: usize,
        target_fqn: &str,
    ) -> Result<WidgetRegroup, EditError> {
        self.forms_mut()
            .move_widget_to_field(fqn, index, target_fqn)
    }

    /// Forwarder for [`FormsMut::fill_rich_text_field_runs`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_rich_text_field_runs`; forwarder: gui"
    )]
    pub fn fill_rich_text_field_runs(
        &mut self,
        fqn: &str,
        runs: &[Run],
        flat: FlatText,
    ) -> Result<RichFillOutcome, EditError> {
        self.forms_mut().fill_rich_text_field_runs(fqn, runs, flat)
    }

    /// Forwarder for [`FormsMut::turn_widget`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().turn_widget`; forwarder: gui"
    )]
    pub fn turn_widget(
        &mut self,
        fqn: &str,
        index: usize,
        degrees: f64,
    ) -> Result<WidgetTurn, EditError> {
        self.forms_mut().turn_widget(fqn, index, degrees)
    }

    /// Forwarder for [`FormsMut::fill_xfa_field`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_xfa_field`; forwarder: gui"
    )]
    pub fn fill_xfa_field(
        &mut self,
        path: &[usize],
        value: &str,
        opts: &MergeOptions,
    ) -> Result<XfaFillOutcome, EditError> {
        self.forms_mut().fill_xfa_field(path, value, opts)
    }

    /// Forwarder for [`FormsMut::fill_xfa_field_at`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_xfa_field_at`; forwarder: gui"
    )]
    pub fn fill_xfa_field_at(
        &mut self,
        field: &XfaFieldRef,
        value: &str,
        opts: &MergeOptions,
    ) -> Result<XfaFillOutcome, EditError> {
        self.forms_mut().fill_xfa_field_at(field, value, opts)
    }

    /// Forwarder for [`FormsMut::materialize_xfa`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().materialize_xfa`; forwarder: gui"
    )]
    pub fn materialize_xfa(
        &mut self,
        template: &Template,
        pages: &[LayoutPage],
        paint: &PaintOptions,
        fonts: &XfaFonts,
        signatures: XfaSignatures,
    ) -> Result<XfaMaterializeOutcome, EditError> {
        self.forms_mut()
            .materialize_xfa(template, pages, paint, fonts, signatures)
    }

    /// Forwarder for [`FormsMut::materialize_merged_xfa`].
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().materialize_merged_xfa`; forwarder: gui"
    )]
    pub fn materialize_merged_xfa(
        &mut self,
        merged: &MergedForm,
        pages: &[LayoutPage],
        paint: &PaintOptions,
        fonts: &XfaFonts,
        signatures: XfaSignatures,
    ) -> Result<XfaMaterializeOutcome, EditError> {
        self.forms_mut()
            .materialize_merged_xfa(merged, pages, paint, fonts, signatures)
    }
}
