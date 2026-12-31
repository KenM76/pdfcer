//! Form-field verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::FormsMut` is the public surface,
//! and each of its methods here is a one-line delegator mapping
//! `FormEditError` onto `pdfcer_core::edit::EditError` variant for variant.
//! A verb takes any [`SessionHost`](pdfcer_session::apply::SessionHost), so
//! the wrapper's commit hooks (decoration refresh, undo-group fold, page-model
//! cache) run exactly as when the body lived in core.

mod acroform;
pub mod annot_burn;
pub mod annot_delete_guard;
pub mod appearance;
pub mod author_appearance;
pub mod author_button;
pub mod author_choice;
pub mod author_choice_opts;
pub mod author_da;
pub mod author_dr;
mod author_finish;
pub mod author_kernel;
pub mod author_merge;
pub mod author_new_check;
pub mod author_new_choice;
pub mod author_new_push;
pub mod author_new_radio;
pub mod author_new_text;
pub mod author_outcome;
pub mod author_place;
pub mod author_spec;
pub mod author_text;
mod button;
pub mod button_look;
pub mod button_redraw;
mod choice;
mod delete;
pub mod dr_promote;
pub mod field_edit;
pub mod field_edit_types;
pub mod field_paste;
pub mod field_read;
mod fill;
pub mod flatten;
pub mod form_handle;
mod guard;
mod host;
pub mod insert_fields;
pub mod link;
pub mod link_handle;
pub mod markup_ap;
pub mod markup_author;
pub mod markup_rebake_keys;
mod outcome;
pub mod password_purge;
pub mod paste_dr;
pub mod paste_field;
pub mod paste_field_set;
pub mod pdfa_widgets;
mod pending;
pub mod property_redraw;
mod prune;
pub mod radio_state;
pub mod regen;
pub mod regroup;
mod rename;
mod reset;
pub mod resize_options;
mod script;
mod tree;
pub mod turn;
pub mod turn_plan;
pub mod turn_widget;
pub mod widget_edit;
pub mod widget_edit_types;
pub mod widget_icon;
pub mod widget_opacity;
pub mod widget_place;

pub use acroform::{acroform_write, acroform_write_parts};
pub use button::set_button_action;
pub use choice::set_choice_value;
pub use delete::{delete_field, delete_field_group, delete_widget, field_group_deletion_preview};
pub use fill::{RichFill, fill_text_field_inner, import_form_data, set_button_state};
pub use guard::fill_guards;
pub use host::{FormHost, XfaPlan, XfaValue};
pub use outcome::{
    ButtonOutcome, FieldDeletion, FieldGroupDeletion, FieldRename, FillOutcome, FlattenOutcome,
    ImportOutcome, LayoutDisclosure, ResetIneligible, ResetOutcome, ResetPreviewRow, WidgetMove,
    WidgetRotation,
};
pub use password_purge::PasswordPurgeOutcome;
pub use pending::PendingWidgetEdit;
pub use prune::{acroform_id, remove_fields_from_form};
pub use regen::RegenOutcome;
pub use rename::rename_field;
pub use reset::{reset_form, reset_preview};
pub use script::{set_field_calculation, set_field_format, set_field_validation};
pub use tree::{deletion_preflight, page_of_widget, set_widget_as, sweep_action_targets};

pub use crate::field_action::readback::button_action;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::{SignatureCensus, census};

use pdfcer_fonts::vartext::VarTextError;

use crate::forms_author::FormAuthorError;

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum FormEditError {
    PageOutOfRange {
        index: usize,
        count: usize,
    },
    PageTree(PageTreeError),
    NotADictionary {
        id: ObjId,
        key: &'static str,
    },
    ButtonActionWrongFieldType {
        name: String,
    },
    FieldScriptWrongFieldType {
        name: String,
        article: &'static str,
        kind: &'static str,
        trigger: &'static str,
    },
    FieldScriptOperandUnusable {
        name: String,
        operand: String,
        why: &'static str,
    },
    FieldScriptNotEmittable {
        name: String,
        why: &'static str,
    },
    ButtonActionDestination {
        url: String,
        why: &'static str,
    },
    ButtonActionSubmitFlags {
        why: &'static str,
    },
    ButtonActionHideTargetNotTerminal {
        name: String,
    },
    ButtonActionHideNoTargets,
    FieldAuthoring(FormAuthorError),
    ObjectNumbersExhausted,
    WidgetTurnNeedsAppearance {
        name: String,
        index: usize,
    },
    WidgetTurnSharedAppearance {
        name: String,
        index: usize,
    },
    FieldNotFillable {
        name: String,
    },
    FieldIsRichText {
        name: String,
    },
    FieldNotRichText {
        name: String,
    },
    FieldStateUnknown {
        name: String,
        state: String,
        available: Vec<String>,
    },
    NoInteractiveForm,
    FieldLockedBySignature,
    ObjectCreationWouldExposeHiddenObjects {
        count: usize,
    },
    ChoiceRequiresMultiSelect {
        name: String,
        count: usize,
    },
    ChoiceValueNotInOptions {
        name: String,
        value: String,
        available: Vec<String>,
    },
    VariableText(VarTextError),
    CertificationForbidsChange {
        permission: u8,
    },
    DocumentEncrypted,
    InvalidRichText {
        name: String,
        source: crate::richtext::RichTextError,
    },
    FieldNotFound {
        name: String,
    },
    ResizeFactorInvalid {
        axis: &'static str,
        value: f64,
    },
    WidgetTurnIsQuarterTurn {
        degrees: f64,
    },
    FieldHasNoWidget {
        name: String,
    },
    SignedFieldNotCopyable {
        name: String,
    },
    NotAGroupingNode {
        name: String,
    },
    WidgetIndexOutOfRange {
        name: String,
        index: usize,
        widgets: usize,
    },
    FieldObjectIsInPageTree {
        name: String,
        object: u32,
    },
    Widget(WidgetRefusal),
    Authoring(FieldRefusal),
    Paste(PasteRefusal),
}

/// A paste refusal, one variant per `EditError` variant of the same name.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum PasteRefusal {
    Clip(pdfcer_session::clip::ClipError),
    FieldClipUntyped { name: String },
    FieldNameTaken { name: String },
    PasteNamesCount { fields: usize, names: usize },
    PastePlacementsCount { fields: usize, placements: usize },
    SelectionTooLargeForOneUndo { targets: usize, limit: usize },
}

impl From<PasteRefusal> for FormEditError {
    fn from(e: PasteRefusal) -> Self {
        Self::Paste(e)
    }
}

/// A widget-placement refusal, one variant per `EditError` variant of the
/// same name (without the `Widget` prefix).
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum WidgetRefusal {
    RotationNotQuarterTurn {
        degrees: i64,
    },
    Turned {
        name: String,
        index: usize,
        degrees: f64,
        operation: &'static str,
    },
    RectMissing {
        name: String,
        index: usize,
    },
}

/// A field-authoring refusal, one variant per `EditError` variant of the
/// same name.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum FieldRefusal {
    AnnotsNotAnArray {
        page: ObjId,
    },
    Annot(pdfcer_annot::verbs::AnnotEditError),
    FieldNameEmpty,
    TooltipDecisionRequired {
        name: String,
    },
    FieldRectDegenerate {
        w: f64,
        h: f64,
    },
    FieldAuthoringRefusedXfa {
        name: String,
    },
    CombPreconditionUnmet {
        name: String,
        reason: &'static str,
    },
    FieldAppearanceOnMerge {
        name: String,
    },
    FieldFontNotInResources {
        name: String,
        available: String,
    },
    CheckBoxOnStateInvalid {
        name: String,
    },
    ChoiceEditRequiresCombo,
    ChoiceEditWithoutCombo {
        name: String,
    },
    QuaddingInvalid {
        given: i64,
    },
    FieldPropertyTypeMismatch {
        name: String,
        property: &'static str,
        field_type: String,
    },
    ChoiceOptionDuplicate {
        value: String,
    },
    RadioExportValueTaken {
        fqn: String,
        state: String,
    },
    NotARadioGroup {
        fqn: String,
    },
    WidgetAlreadyInField {
        fqn: String,
    },
    NotAWidget {
        id: u32,
    },
    WidgetAlreadyOwned {
        id: u32,
    },
    WidgetHasNoFieldIdentity {
        id: u32,
    },
    RadioGroupUsesPositionalOpt {
        fqn: String,
    },
    NotAPushButton {
        name: String,
    },
    WidgetOpacityOutOfRange {
        value: f64,
    },
    ResizeAppearanceNotRebuildable {
        subtype: String,
        uniform: bool,
        why: &'static str,
    },
}

impl From<FieldRefusal> for FormEditError {
    fn from(e: FieldRefusal) -> Self {
        Self::Authoring(e)
    }
}

impl From<WidgetRefusal> for FormEditError {
    fn from(e: WidgetRefusal) -> Self {
        Self::Widget(e)
    }
}

impl From<PageTreeError> for FormEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<VarTextError> for FormEditError {
    fn from(e: VarTextError) -> Self {
        Self::VariableText(e)
    }
}

impl From<pdfcer_session::materialize::MaterializeError> for FormEditError {
    fn from(e: pdfcer_session::materialize::MaterializeError) -> Self {
        use pdfcer_session::materialize::MaterializeError as M;
        match e {
            M::Clip(e) => PasteRefusal::Clip(e).into(),
            M::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
        }
    }
}

impl From<pdfcer_session::batch::BatchRefusal<FormEditError>> for FormEditError {
    fn from(e: pdfcer_session::batch::BatchRefusal<FormEditError>) -> Self {
        use pdfcer_session::batch::BatchRefusal as B;
        match e {
            B::TooLarge { targets, limit } => {
                PasteRefusal::SelectionTooLargeForOneUndo { targets, limit }.into()
            }
            B::Step(e) => e,
        }
    }
}

impl From<FormAuthorError> for FormEditError {
    fn from(e: FormAuthorError) -> Self {
        Self::FieldAuthoring(e)
    }
}

/// Refuse when the document's encryption withholds `ModifyContents`.
fn refuse_if_encrypted(core: &SessionCore) -> Result<(), FormEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(FormEditError::DocumentEncrypted);
    }
    Ok(())
}

/// Refuse when a certification signature's `/P` forbids a structural change
/// (ISO 32000-1 §12.8.2.2).
fn check_certification(core: &SessionCore) -> Result<SignatureCensus, FormEditError> {
    let found = census(core);
    if let Some(permission) = found.structural_refusal() {
        return Err(FormEditError::CertificationForbidsChange { permission });
    }
    Ok(found)
}
