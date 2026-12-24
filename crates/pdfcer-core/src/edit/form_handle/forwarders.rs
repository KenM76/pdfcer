//! The deprecated `EditSession` forwarders of the form verbs.

use crate::edit::*;
use crate::formclip::{FieldClipSet, FieldSetPasteOutcome, FieldSetPastePolicy};
use crate::xfa::{
    LayoutPage, MergeOptions, MergedForm, PaintOptions, XfaFieldRef, XfaFillOutcome, XfaFonts,
};

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for `FormsMut::add_text_field`.
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_text_field`; forwarder: gui"
    )]
    pub fn add_text_field(&mut self, spec: &NewTextField) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_text_field(spec)
    }

    /// Forwarder for `FormsMut::add_check_box`.
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().add_check_box`; forwarder: gui"
    )]
    pub fn add_check_box(&mut self, spec: &NewCheckBox) -> Result<FieldAuthorOutcome, EditError> {
        self.forms_mut().add_check_box(spec)
    }

    /// Forwarder for `FormsMut::delete_field`.
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().delete_field`; forwarder: gui"
    )]
    pub fn delete_field(&mut self, fqn: &str) -> Result<FieldDeletion, EditError> {
        self.forms_mut().delete_field(fqn)
    }

    /// Forwarder for `FormsMut::delete_widget`.
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().delete_widget`; forwarder: gui"
    )]
    pub fn delete_widget(&mut self, fqn: &str, index: usize) -> Result<FieldDeletion, EditError> {
        self.forms_mut().delete_widget(fqn, index)
    }

    /// Forwarder for `FormsMut::edit_widget`.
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

    /// Forwarder for `FormsMut::edit_field`.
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

    /// Forwarder for `FormsMut::rename_field`.
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().rename_field`; forwarder: gui"
    )]
    pub fn rename_field(&mut self, fqn: &str, new_partial: &str) -> Result<FieldRename, EditError> {
        self.forms_mut().rename_field(fqn, new_partial)
    }

    /// Forwarder for `FormsMut::move_widget`.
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

    /// Forwarder for `FormsMut::fill_text_field`.
    #[deprecated(
        since = "0.194.0",
        note = "use `forms_mut().fill_text_field`; forwarder: gui"
    )]
    pub fn fill_text_field(&mut self, fqn: &str, text: &str) -> Result<FillOutcome, EditError> {
        self.forms_mut().fill_text_field(fqn, text)
    }

    /// Forwarder for `FormsMut::fill_text_field_storing_password`.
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

    /// Forwarder for `FormsMut::fill_text_field_downgrading_rich_text`.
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

    /// Forwarder for `FormsMut::set_button_action`.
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

    /// Forwarder for `Forms::copy_field`.
    #[deprecated(since = "0.194.0", note = "use `forms().copy_field`; forwarder: gui")]
    pub fn copy_field(&self, fqn: &str) -> Result<crate::formclip::FieldClip, EditError> {
        self.forms().copy_field(fqn)
    }

    /// Forwarder for `FormsMut::paste_field`.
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
