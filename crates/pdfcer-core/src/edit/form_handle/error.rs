//! `FormEditError` → [`EditError`], variant for variant: the form verb bodies
//! in `pdfcer_forms::verbs` refuse with the twin, and the public surface
//! reports the original.

use crate::edit::EditError;
use pdfcer_forms::verbs::FormEditError as F;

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
            } => Self::FieldScriptWrongFieldType {
                name,
                article,
                kind,
                trigger,
            },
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
            F::CertificationForbidsChange { permission } => {
                Self::CertificationForbidsChange { permission }
            }
            F::DocumentEncrypted => Self::DocumentEncrypted,
            F::FieldNotFound { name } => Self::FieldNotFound { name },
            F::NotAGroupingNode { name } => Self::NotAGroupingNode { name },
            F::WidgetIndexOutOfRange {
                name,
                index,
                widgets,
            } => Self::WidgetIndexOutOfRange {
                name,
                index,
                widgets,
            },
            F::FieldObjectIsInPageTree { name, object } => {
                Self::FieldObjectIsInPageTree { name, object }
            }
        }
    }
}
