//! Signature verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::SigningMut` is the public surface,
//! and each of its methods is a one-line delegator that maps [`SignEditError`]
//! onto `pdfcer_core::edit::EditError` variant for variant. A verb takes a
//! [`SignHost`], so the wrapper's commit hooks run exactly as when the body
//! lived in core.

mod appearance;
mod ltv;
mod reuse;
mod sign;
mod sign_dict;
mod sign_finish;
pub mod signing_handle;
mod timestamp;

pub use ltv::add_validation_material;
pub use sign::sign;
pub use timestamp::add_document_timestamp;

use pdfcer_forms::forms_author::FormAuthorError;
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_model::writer::{SaveOptions, SaveReport, WriteError};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;

use crate::sign::apply::SignApplyError;
use crate::sign::cms_build::CmsBuildError;
use crate::sign::ltv::MaterialKind;
use crate::sign::timestamp::TimestampError;

/// Allocate the next object number, generation 0.
fn alloc<H: SessionHost + ?Sized>(host: &mut H) -> Result<ObjId, SignEditError> {
    host.core_mut()
        .alloc_number()
        .map(|n| ObjId::new(n, 0))
        .ok_or(SignEditError::ObjectNumbersExhausted)
}

/// A name object from raw bytes.
fn name_object(name: &[u8]) -> Object {
    Object::Name(Name::from(name))
}

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum SignEditError {
    NotADictionary {
        id: ObjId,
        key: &'static str,
    },
    ObjectNumbersExhausted,
    PageTree(PageTreeError),
    DocumentEncrypted,
    ObjectCreationWouldExposeHiddenObjects {
        count: usize,
    },
    NoSignatureToValidate,
    DssUnderNoChangesCertification,
    ValidationMaterialUnreadable {
        kind: MaterialKind,
        index: usize,
        reason: String,
    },
    FieldAuthoring(FormAuthorError),
    Annot(pdfcer_annot::verbs::AnnotEditError),
}

impl From<PageTreeError> for SignEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

impl From<pdfcer_annot::verbs::AnnotEditError> for SignEditError {
    fn from(e: pdfcer_annot::verbs::AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

/// What the signing verbs refuse with: the public signing refusal, or one of
/// the session-level refusals core reports as an `EditError` boxed inside
/// `SignApplyError::Edit`.
///
/// Workspace-internal.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is described on its payload type
pub enum SignVerbError {
    Apply(SignApplyError),
    Edit(SignEditError),
}

impl From<SignApplyError> for SignVerbError {
    fn from(e: SignApplyError) -> Self {
        Self::Apply(e)
    }
}

impl From<SignEditError> for SignVerbError {
    fn from(e: SignEditError) -> Self {
        Self::Edit(e)
    }
}

impl From<PageTreeError> for SignVerbError {
    fn from(e: PageTreeError) -> Self {
        Self::Edit(e.into())
    }
}

impl From<pdfcer_annot::verbs::AnnotEditError> for SignVerbError {
    fn from(e: pdfcer_annot::verbs::AnnotEditError) -> Self {
        Self::Edit(e.into())
    }
}

impl From<WriteError> for SignVerbError {
    fn from(e: WriteError) -> Self {
        Self::Apply(e.into())
    }
}

impl From<CmsBuildError> for SignVerbError {
    fn from(e: CmsBuildError) -> Self {
        Self::Apply(e.into())
    }
}

impl From<TimestampError> for SignVerbError {
    fn from(e: TimestampError) -> Self {
        Self::Apply(e.into())
    }
}

/// What the signing verbs need from the session that the session base does
/// not hold: the deferred-redaction flag, the form and image staging that
/// other features share, and the incremental serialiser.
///
/// Workspace-internal; `pdfcer-core`'s `EditSession` is the one implementor.
/// Errors cross as [`SignApplyError`] because core reports them boxed in
/// `SignApplyError::Edit`.
pub trait SignHost: SessionHost {
    /// Whether a deferred redaction is pending (an incremental save would
    /// leak the unredacted content, so signing refuses).
    fn redaction_pending(&self) -> bool;

    /// Stage `img` (and its soft mask) as image XObjects into `objects`;
    /// the image's id.
    ///
    /// # Errors
    ///
    /// As the host's image staging.
    fn stage_image_xobject(
        &mut self,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, SignApplyError>;

    /// The writes that register `field_id` in `/AcroForm /Fields`, creating
    /// the form and its `/DR` when the document has none: the form's own
    /// write, then any held companion writes.
    ///
    /// # Errors
    ///
    /// As the host's form registration.
    fn register_field(
        &mut self,
        field_id: ObjId,
    ) -> Result<(ObjectWrite, Vec<ObjectWrite>), SignApplyError>;

    /// The session as an incremental update (ISO 32000-1 §7.5.6).
    ///
    /// # Errors
    ///
    /// [`WriteError`], including a refusal while a redaction is pending.
    fn to_incremental_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError>;
}
