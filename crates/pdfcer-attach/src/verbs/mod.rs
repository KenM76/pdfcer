//! Attachment verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::AttachmentsMut` is the public
//! surface, and each of its methods is a one-line delegator mapping
//! [`AttachEditError`] onto `pdfcer_core::edit::EditError` variant for
//! variant. A verb takes any [`SessionHost`](pdfcer_session::apply::SessionHost),
//! so the wrapper's commit hooks run exactly as when the body lived in core.

mod associated;
mod attach;
mod attachment_annot;
mod clip;
mod detach;
mod handle;
mod key_refusal;
pub mod metadata_remove;
pub use pdfcer_layers::verbs::{layer_delete, layer_folder, layer_order, layer_props};
#[doc(hidden)]
pub mod metadata_stage;
mod outcome;
mod release;
mod still_used;
mod tree;

pub use attach::attach_file_with;
pub use attachment_annot::add_file_attachment_annotation;
pub use clip::{copy_attachment, cut_attachment, paste_attachment};
pub use detach::{detach_file, purge_attachment};
pub use handle::{AttachFileOptions, AttachHost, Attachments, AttachmentsMut};
pub use key_refusal::{AttachmentKeyRefusal, refuse_new_attachment};
pub use outcome::{
    AttachOutcome, CutAttachmentOutcome, DetachOutcome, StillInDocument, entry_replaced_by,
};

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum AttachEditError {
    DocumentEncrypted,
    ObjectNumbersExhausted,
    PageTree(PageTreeError),
    NotADictionary { id: ObjId, key: &'static str },
    CertificationForbidsChange { permission: u8 },
    ObjectCreationWouldExposeHiddenObjects { count: usize },
    AttachmentTreeUnsupported,
    AttachmentNotFound,
    FieldObjectIsInPageTree { name: String, object: u32 },
    AttachmentKey(AttachmentKeyRefusal),
}

impl From<PageTreeError> for AttachEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

/// The catalog id and a clone of its dictionary.
fn catalog_dict(core: &SessionCore) -> Result<(ObjId, Dict), AttachEditError> {
    let not_a_dict = |id| AttachEditError::NotADictionary { id, key: "Root" };
    let catalog_id = core
        .catalog_id()
        .ok_or_else(|| not_a_dict(ObjId::new(0, 0)))?;
    match core.value(catalog_id) {
        Some(Object::Dict(d)) => Ok((catalog_id, d.clone())),
        _ => Err(not_a_dict(catalog_id)),
    }
}

/// Refuse when an encrypted document's permissions lack `bit`.
fn check_encryption(core: &SessionCore, bit: PermissionBit) -> Result<(), AttachEditError> {
    if encryption_forbids(&core.base, &[bit]) {
        return Err(AttachEditError::DocumentEncrypted);
    }
    Ok(())
}

/// Refuse when a certification signature's `/P` forbids annotation-tier
/// changes (§12.8.2.2 Table 254).
fn check_certification(core: &SessionCore) -> Result<(), AttachEditError> {
    match census(core).annotation_refusal() {
        Some(permission) => Err(AttachEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The guards every object-creating verb applies, in their order
/// (encryption, certification, a filtering `/Size`), then the catalog.
fn creation_catalog(core: &SessionCore) -> Result<(ObjId, Dict), AttachEditError> {
    check_encryption(core, PermissionBit::Annotate)?;
    check_certification(core)?;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AttachEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    catalog_dict(core)
}
