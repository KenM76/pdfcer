//! The refusals shared by `delete_annotation` and its preview.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::acroform_id;
use crate::forms::parse_acroform;

/// Why an annotation may not be deleted.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum AnnotDeleteFault {
    /// A refusal the annotation verbs already name.
    Annot(AnnotEditError),
    ObjectIsStructural {
        id: ObjId,
        what: &'static str,
    },
    IsTrapNet {
        id: ObjId,
    },
    IsWidget {
        id: ObjId,
        name: String,
    },
}

impl From<AnnotEditError> for AnnotDeleteFault {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<pdfcer_model::page_tree::PageTreeError> for AnnotDeleteFault {
    fn from(e: pdfcer_model::page_tree::PageTreeError) -> Self {
        Self::Annot(e.into())
    }
}

/// Every refusal `delete_annotation` applies to `target` (the annotation at
/// `annot_id`), in order, before anything is routed or written.
///
/// An `/Annots` entry that is not an annotation is refused rather than
/// deleted: a page whose `/Annots` names the catalog, a page-tree node, the
/// `/AcroForm` or any object in the page tree would otherwise lose part of the
/// document's structure and still report success. Then `/F` Locked (§12.5.3
/// Table 165 bit 8; `LockedContents` does not restrict deletion), a
/// `/TrapNet` (§12.5.6.21), a `/Widget` (widget-or-whole-field is the
/// caller's choice), encryption and certification.
///
/// # Errors
///
/// One [`AnnotDeleteFault`] per refusal above; the first that applies wins.
pub fn annotation_deletion_guards(
    core: &SessionCore,
    annot_id: ObjId,
    target: &Annotation,
) -> Result<(), AnnotDeleteFault> {
    refuse_in_page_tree(core, annot_id)?;
    refuse_structural(core, annot_id)?;
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: target.subtype_label(),
        }
        .into());
    }
    if target.subtype == b"TrapNet" {
        return Err(AnnotDeleteFault::IsTrapNet { id: annot_id });
    }
    if target.is_widget() {
        return Err(AnnotDeleteFault::IsWidget {
            id: annot_id,
            name: widget_field_name(core, annot_id),
        });
    }
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    pdfcer_annot::verbs::check_certification_for_annotation(core)?;
    Ok(())
}

fn refuse_in_page_tree(core: &SessionCore, annot_id: ObjId) -> Result<(), AnnotDeleteFault> {
    match core.first_in_page_tree(&[annot_id])? {
        Some(id) => Err(AnnotEditError::ObjectInPageTree {
            name: "the annotation".to_owned(),
            object: id.num,
        }
        .into()),
        None => Ok(()),
    }
}

/// Refuse an entry that is the catalog, the `/AcroForm`, or whose own `/Type`
/// names the catalog, a page-tree node or a page. `/Type` is optional on an
/// annotation, so its absence proves nothing; its presence naming something
/// else is decisive, and catches a `/Catalog` or orphaned `/Pages` node the
/// page-tree walk cannot reach.
fn refuse_structural(core: &SessionCore, annot_id: ObjId) -> Result<(), AnnotDeleteFault> {
    let root = core.trailer.get(b"Root").and_then(Object::as_reference);
    if acroform_id(core)
        .into_iter()
        .chain(root)
        .any(|structural| structural == annot_id)
    {
        return Err(AnnotDeleteFault::ObjectIsStructural {
            id: annot_id,
            what: "the document catalog",
        });
    }
    if let Some(Object::Dict(d)) = core.value(annot_id)
        && let Some(Object::Name(ty)) = d.get(b"Type").map(|o| core.resolve(o).clone())
    {
        let what = match ty.0.as_slice() {
            b"Catalog" => Some("the document catalog"),
            b"Pages" => Some("a page-tree node"),
            b"Page" => Some("a page"),
            _ => None,
        };
        if let Some(what) = what {
            return Err(AnnotDeleteFault::ObjectIsStructural { id: annot_id, what });
        }
    }
    Ok(())
}

fn widget_field_name(core: &SessionCore, annot_id: ObjId) -> String {
    parse_acroform(core)
        .and_then(|form| {
            form.fields
                .iter()
                .find(|f| f.widgets.iter().any(|w| w.id == annot_id))
                .map(|f| f.fully_qualified_name.clone())
        })
        .unwrap_or_else(|| "(unresolved)".to_owned())
}
