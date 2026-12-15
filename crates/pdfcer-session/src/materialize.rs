//! Materialising a clip's owned closure into a session: the inverse of
//! [`Closure`](crate::clip::Closure), shared by every paste verb.

use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, ObjId, Object, Stream};

use crate::clip::{ClipError, ClipObject};
use crate::history::ObjectWrite;
use crate::session::SessionCore;

/// Why a clip object could not be materialised.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MaterializeError {
    /// The clip is inconsistent: it names an object it does not carry.
    #[error(transparent)]
    Clip(#[from] ClipError),
    /// The document's object-number space is exhausted.
    #[error("the document has no object numbers left")]
    ObjectNumbersExhausted,
}

/// Clip-local object number to the session object it was materialised as.
pub type Imported = BTreeMap<u32, ObjId>;

/// [`materialize`] every object of `clip`, in id order.
///
/// # Errors
///
/// As [`materialize`].
pub fn materialize_all(
    core: &mut SessionCore,
    clip: &BTreeMap<u32, ClipObject>,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), MaterializeError> {
    for &clip_id in clip.keys() {
        materialize(core, clip, clip_id, imported, objects)?;
    }
    Ok(())
}

/// Materialise clip object `clip_id` at a fresh number, recursively,
/// remapping clip-local references. `imported` is both the cycle guard (the
/// mapping is recorded before descending) and the share-once map.
///
/// # Errors
///
/// A dangling clip reference, or no object numbers left.
pub fn materialize(
    core: &mut SessionCore,
    clip: &BTreeMap<u32, ClipObject>,
    clip_id: u32,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, MaterializeError> {
    if let Some(existing) = imported.get(&clip_id) {
        return Ok(*existing);
    }
    let number = core
        .alloc_number()
        .ok_or(MaterializeError::ObjectNumbersExhausted)?;
    let new_id = ObjId::new(number, 0);
    materialize_into(core, clip, clip_id, new_id, imported, objects)?;
    Ok(new_id)
}

/// [`materialize`] at a chosen object `id`, which may already exist: its
/// current value is the write's `before`.
///
/// # Errors
///
/// As [`materialize`].
pub fn materialize_into(
    core: &mut SessionCore,
    clip: &BTreeMap<u32, ClipObject>,
    clip_id: u32,
    id: ObjId,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), MaterializeError> {
    imported.insert(clip_id, id);
    let Some(source) = clip.get(&clip_id) else {
        return Err(ClipError::DanglingClipObject { object: clip_id }.into());
    };
    let value = match (&source.value, &source.payload) {
        (Object::Stream(stream), Some(bytes)) => {
            let dict = materialize_value(
                core,
                clip,
                &Object::Dict(stream.dict.clone()),
                imported,
                objects,
            )?;
            let span = core.stage_bytes(bytes);
            Object::Stream(Stream {
                dict: dict.as_dict().cloned().unwrap_or_default(),
                data_span: span,
            })
        }
        (other, _) => materialize_value(core, clip, other, imported, objects)?,
    };
    objects.push(ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(value),
    });
    Ok(())
}

/// The value half of [`materialize`].
///
/// # Errors
///
/// As [`materialize`].
pub fn materialize_value(
    core: &mut SessionCore,
    clip: &BTreeMap<u32, ClipObject>,
    value: &Object,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
) -> Result<Object, MaterializeError> {
    Ok(match value {
        Object::Reference(id) => {
            Object::Reference(materialize(core, clip, id.num, imported, objects)?)
        }
        Object::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(materialize_value(core, clip, item, imported, objects)?);
            }
            Object::Array(out)
        }
        Object::Dict(dict) => {
            let mut out = Dict::new();
            for (key, v) in dict.iter() {
                out.insert(
                    key.clone(),
                    materialize_value(core, clip, v, imported, objects)?,
                );
            }
            Object::Dict(out)
        }
        other => other.clone(),
    })
}
