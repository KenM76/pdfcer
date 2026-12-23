//! `FormEditError` → [`EditError`], variant for variant: the form verb bodies
//! in `pdfcer_forms::verbs` refuse with the twin, and the public surface
//! reports the original.

use crate::EditError;
use pdfcer_forms::verbs::FormEditError as F;

impl From<pdfcer_session::materialize::MaterializeError> for EditError {
    fn from(e: pdfcer_session::materialize::MaterializeError) -> Self {
        use pdfcer_session::materialize::MaterializeError as M;
        match e {
            M::Clip(e) => Self::Clip(e),
            M::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
        }
    }
}

/// The two widget-turn refusals, which share a shape.
fn turn_refusal(name: String, index: usize, shared: bool) -> EditError {
    if shared {
        EditError::WidgetTurnSharedAppearance { name, index }
    } else {
        EditError::WidgetTurnNeedsAppearance { name, index }
    }
}

impl From<F> for EditError {
    fn from(e: F) -> Self {
        match e {
            F::PageOutOfRange { index, count } => Self::PageOutOfRange { index, count },
            F::PageTree(e) => Self::PageTree(e),
            F::NotADictionary { id, key } => Self::NotADictionary { id, key },
            F::ButtonActionWrongFieldType { name } => Self::ButtonActionWrongFieldType { name },
            F::FieldScriptWrongFieldType {
                name,
                article,
                kind,
                trigger,
            } => script_wrong_field_type(name, [article, kind, trigger]),
            F::FieldScriptOperandUnusable { name, operand, why } => {
                Self::FieldScriptOperandUnusable { name, operand, why }
            }
            F::FieldScriptNotEmittable { name, why } => Self::FieldScriptNotEmittable { name, why },
            F::ButtonActionDestination { url, why } => Self::ButtonActionDestination { url, why },
            F::ButtonActionSubmitFlags { why } => Self::ButtonActionSubmitFlags { why },
            F::ButtonActionHideTargetNotTerminal { name } => {
                Self::ButtonActionHideTargetNotTerminal { name }
            }
            F::ButtonActionHideNoTargets => Self::ButtonActionHideNoTargets,
            F::FieldAuthoring(e) => Self::FieldAuthoring(e),
            F::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
            F::WidgetTurnNeedsAppearance { name, index } => turn_refusal(name, index, false),
            F::WidgetTurnSharedAppearance { name, index } => turn_refusal(name, index, true),
            F::VariableText(e) => Self::VariableText(e),
            F::FieldNotFillable { name } => Self::FieldNotFillable { name },
            F::FieldIsRichText { name } => Self::FieldIsRichText { name },
            F::FieldNotRichText { name } => Self::FieldNotRichText { name },
            F::FieldStateUnknown {
                name,
                state,
                available,
            } => Self::FieldStateUnknown {
                name,
                state,
                available,
            },
            F::NoInteractiveForm => Self::NoInteractiveForm,
            F::FieldLockedBySignature => Self::FieldLockedBySignature,
            F::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            F::ChoiceRequiresMultiSelect { name, count } => {
                Self::ChoiceRequiresMultiSelect { name, count }
            }
            F::ChoiceValueNotInOptions {
                name,
                value,
                available,
            } => Self::ChoiceValueNotInOptions {
                name,
                value,
                available,
            },
            F::CertificationForbidsChange { permission } => {
                Self::CertificationForbidsChange { permission }
            }
            F::DocumentEncrypted => Self::DocumentEncrypted,
            F::InvalidRichText { name, source } => Self::InvalidRichText { name, source },
            F::FieldNotFound { name } => Self::FieldNotFound { name },
            F::ResizeFactorInvalid { axis, value } => Self::ResizeFactorInvalid { axis, value },
            F::WidgetTurnIsQuarterTurn { degrees } => Self::WidgetTurnIsQuarterTurn { degrees },
            F::FieldHasNoWidget { name } => Self::FieldHasNoWidget { name },
            F::SignedFieldNotCopyable { name } => Self::SignedFieldNotCopyable { name },
            F::Paste(p) => p.into(),
            F::NotAGroupingNode { name } => Self::NotAGroupingNode { name },
            F::WidgetIndexOutOfRange {
                name,
                index,
                widgets,
            } => widget_oob(name, index, widgets),
            F::FieldObjectIsInPageTree { name, object } => {
                Self::FieldObjectIsInPageTree { name, object }
            }
            F::Widget(w) => w.into(),
            F::Authoring(a) => a.into(),
        }
    }
}

/// `WidgetIndexOutOfRange`, kept out of line so the `From<F>` match stays under the function limit.
fn widget_oob(name: String, index: usize, widgets: usize) -> EditError {
    EditError::WidgetIndexOutOfRange {
        name,
        index,
        widgets,
    }
}

/// `FieldScriptWrongFieldType`, from its three static phrases as `[article, kind, trigger]`.
fn script_wrong_field_type(name: String, words: [&'static str; 3]) -> EditError {
    let [article, kind, trigger] = words;
    EditError::FieldScriptWrongFieldType {
        name,
        article,
        kind,
        trigger,
    }
}

impl From<pdfcer_forms::verbs::PasteRefusal> for EditError {
    fn from(e: pdfcer_forms::verbs::PasteRefusal) -> Self {
        use pdfcer_forms::verbs::PasteRefusal as P;
        match e {
            P::Clip(e) => Self::Clip(e),
            P::FieldClipUntyped { name } => Self::FieldClipUntyped { name },
            P::FieldNameTaken { name } => Self::FieldNameTaken { name },
            P::PasteNamesCount { fields, names } => Self::PasteNamesCount { fields, names },
            P::PastePlacementsCount { fields, placements } => {
                Self::PastePlacementsCount { fields, placements }
            }
            P::SelectionTooLargeForOneUndo { targets, limit } => {
                Self::SelectionTooLargeForOneUndo { targets, limit }
            }
        }
    }
}

impl From<pdfcer_forms::verbs::WidgetRefusal> for EditError {
    fn from(e: pdfcer_forms::verbs::WidgetRefusal) -> Self {
        use pdfcer_forms::verbs::WidgetRefusal as W;
        match e {
            W::RotationNotQuarterTurn { degrees } => Self::WidgetRotationNotQuarterTurn { degrees },
            W::Turned {
                name,
                index,
                degrees,
                operation,
            } => Self::WidgetTurned {
                name,
                index,
                degrees,
                operation,
            },
            W::RectMissing { name, index } => Self::WidgetRectMissing { name, index },
        }
    }
}

impl From<pdfcer_forms::verbs::FieldRefusal> for EditError {
    fn from(e: pdfcer_forms::verbs::FieldRefusal) -> Self {
        use pdfcer_forms::verbs::FieldRefusal as A;
        match e {
            A::AnnotsNotAnArray { page } => Self::AnnotsNotAnArray { page },
            A::Annot(e) => e.into(),
            A::FieldNameEmpty => Self::FieldNameEmpty,
            A::TooltipDecisionRequired { name } => Self::TooltipDecisionRequired { name },
            A::FieldRectDegenerate { w, h } => Self::FieldRectDegenerate { w, h },
            A::FieldAuthoringRefusedXfa { name } => Self::FieldAuthoringRefusedXfa { name },
            A::CombPreconditionUnmet { name, reason } => {
                Self::CombPreconditionUnmet { name, reason }
            }
            A::FieldAppearanceOnMerge { name } => Self::FieldAppearanceOnMerge { name },
            A::FieldFontNotInResources { name, available } => {
                Self::FieldFontNotInResources { name, available }
            }
            A::CheckBoxOnStateInvalid { name } => Self::CheckBoxOnStateInvalid { name },
            A::ChoiceEditRequiresCombo => Self::ChoiceEditRequiresCombo,
            A::ChoiceEditWithoutCombo { name } => Self::ChoiceEditWithoutCombo { name },
            A::QuaddingInvalid { given } => Self::QuaddingInvalid { given },
            A::FieldPropertyTypeMismatch {
                name,
                property,
                field_type,
            } => Self::FieldPropertyTypeMismatch {
                name,
                property,
                field_type,
            },
            A::ChoiceOptionDuplicate { value } => Self::ChoiceOptionDuplicate { value },
            A::RadioExportValueTaken { fqn, state } => Self::RadioExportValueTaken { fqn, state },
            A::RadioGroupUsesPositionalOpt { fqn } => Self::RadioGroupUsesPositionalOpt { fqn },
            A::NotARadioGroup { fqn } => Self::NotARadioGroup { fqn },
            A::WidgetAlreadyInField { fqn } => Self::WidgetAlreadyInField { fqn },
            A::NotAWidget { id } => Self::NotAWidget { id },
            A::WidgetAlreadyOwned { id } => Self::WidgetAlreadyOwned { id },
            A::WidgetHasNoFieldIdentity { id } => Self::WidgetHasNoFieldIdentity { id },
            A::NotAPushButton { name } => Self::NotAPushButton { name },
            A::WidgetOpacityOutOfRange { value } => Self::WidgetOpacityOutOfRange { value },
            A::ResizeAppearanceNotRebuildable {
                subtype,
                uniform,
                why,
            } => Self::ResizeAppearanceNotRebuildable {
                subtype,
                uniform,
                why,
            },
        }
    }
}

impl From<pdfcer_forms::verbs::annot_burn::AnnotBurnFault> for EditError {
    fn from(e: pdfcer_forms::verbs::annot_burn::AnnotBurnFault) -> Self {
        match e {
            pdfcer_forms::verbs::annot_burn::AnnotBurnFault::ObjectNumbersExhausted => {
                Self::ObjectNumbersExhausted
            }
        }
    }
}
