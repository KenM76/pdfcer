//! 3D-annotation verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::ThreeDMut` is the public surface,
//! and each of its methods is a delegator mapping [`ThreeDEditError`] onto
//! `pdfcer_core::edit::EditError` variant for variant. A verb takes any
//! [`SessionHost`](pdfcer_session::apply::SessionHost), so the wrapper's
//! commit hooks run exactly as when the body lived in core.

mod embed;
mod handle;
mod opening;
mod poster;
mod view_measures;
mod views;

pub use embed::{add_3d_annotation, attach_fitted_image};
pub use handle::ThreeDMut;
pub use opening::set_3d_opening_view;
pub use poster::{FittedPoster, ThreeDHost, set_3d_poster};
pub use view_measures::set_3d_view_measurements;
pub use views::set_3d_views;

use pdfcer_annot::annot::{Annotation, page_annotations};
use pdfcer_annot::verbs::{AnnotEditError, annotation_author_target};
use pdfcer_model::filters::flate;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use crate::{ThreeDEmbedError, ThreeDFormat, ThreeDSpec};

/// A refusal from a verb in this module: an annotation-level refusal
/// (`pdfcer_core::edit::EditError`'s variant of the same name) or a 3D-specific
/// one (`EditError::ThreeD`).
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
pub enum ThreeDEditError {
    /// Refused by the annotation guards or the object store.
    Annot(AnnotEditError),
    /// Refused for a 3D-specific reason.
    ThreeD(ThreeDEmbedError),
}

impl From<AnnotEditError> for ThreeDEditError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<ThreeDEmbedError> for ThreeDEditError {
    fn from(e: ThreeDEmbedError) -> Self {
        Self::ThreeD(e)
    }
}

/// The `/3D` annotation `annot_id` on page `page_index` and its dictionary,
/// refused as `ThreeDMut::set_3d_poster` documents (encrypted, certification,
/// page, not listed, another subtype, locked).
///
/// # Errors
///
/// As that verb.
pub fn three_d_annot(
    core: &SessionCore,
    page_index: usize,
    annot_id: ObjId,
) -> Result<(Annotation, Dict), ThreeDEditError> {
    let (_slots, page_id) = annotation_author_target(core, page_index)?;
    let target = page_annotations(core, page_id)
        .into_iter()
        .find(|a| a.id == Some(annot_id))
        .ok_or(AnnotEditError::AnnotationNotFound { id: annot_id })?;
    let subtype = String::from_utf8_lossy(&target.subtype).into_owned();
    if target.subtype != b"3D" {
        return Err(ThreeDEmbedError::NotA3dAnnotation { subtype }.into());
    }
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype,
        }
        .into());
    }
    let Some(Object::Dict(dict)) = core.value(annot_id).cloned() else {
        return Err(AnnotEditError::AnnotationNotFound { id: annot_id }.into());
    };
    Ok((target, dict))
}

/// The 3D stream `annot`'s `/3DD` names, and whether it is reached through a
/// 3D reference dictionary (§13.6.3.3), which other annotations may share.
///
/// # Errors
///
/// [`ThreeDEmbedError::NoThreeDStream`] when `/3DD` names no 3D stream.
pub fn three_d_stream_id(
    core: &SessionCore,
    annot: &Dict,
) -> Result<(ObjId, bool), ThreeDEditError> {
    let is_3d_stream = |id: ObjId| {
        matches!(core.value(id), Some(Object::Stream(s))
            if s.dict.get(b"Type").and_then(Object::as_name).map(Name::as_bytes) == Some(b"3D"))
    };
    let reference_dict = match annot.get(b"3DD") {
        Some(Object::Reference(id)) if is_3d_stream(*id) => return Ok((*id, false)),
        Some(Object::Reference(id)) => core.value(*id),
        other => other,
    };
    if let Some(Object::Dict(r)) = reference_dict
        && let Some(Object::Reference(id)) = r.get(b"3D")
        && is_3d_stream(*id)
    {
        return Ok((*id, true));
    }
    Err(ThreeDEmbedError::NoThreeDStream.into())
}

/// Allocate and stage `spec`'s 3D stream (§13.6.3 Table 300).
///
/// # Errors
///
/// [`AnnotEditError::ObjectNumbersExhausted`].
pub fn stage_three_d_stream(
    core: &mut SessionCore,
    spec: &ThreeDSpec,
) -> Result<(ObjId, ObjectWrite), ThreeDEditError> {
    let stream_id = ObjId::new(
        core.alloc_number()
            .ok_or(AnnotEditError::ObjectNumbersExhausted)?,
        0,
    );
    let encoded = flate::encode(&spec.data);
    let mut dict = Dict::new();
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"3D")));
    let subtype: &[u8] = match spec.format {
        ThreeDFormat::Prc => b"PRC",
        _ => b"U3D",
    };
    dict.insert(Name::from(b"Subtype"), Object::Name(Name::from(subtype)));
    dict.insert(
        Name::from(b"Filter"),
        Object::Name(Name::from(b"FlateDecode")),
    );
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(encoded.len()).unwrap_or(i64::MAX)),
    );
    let data_span = core.stage_bytes(&encoded);
    Ok((
        stream_id,
        ObjectWrite {
            id: stream_id,
            before: None,
            after: Some(Object::Stream(Stream { dict, data_span })),
        },
    ))
}
