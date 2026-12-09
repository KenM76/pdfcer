//! pdfcer's `/PieceInfo` entry (ISO 32000-1 §14.5): where the ce dimension
//! sidecar is stored in a document.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};

use crate::sidecar::PIECE_KEYS;
use crate::{DimensionModel, serialize_model};

/// The `/PieceInfo` key pdfcer writes.
const OWN_KEY: &[u8] = PIECE_KEYS[0];

/// The `/LastModified` pdfcer writes: fixed, so a save is reproducible.
const LAST_MODIFIED: &[u8] = b"D:20260801000000Z";

/// A sidecar found in a document.
#[derive(Debug, Clone)]
pub struct Located {
    /// The `/PieceInfo` data dictionary.
    pub data: Dict,
    /// Its `/Private` value: the serialized model.
    pub private: Object,
    /// Whether it is under pdfcer's own key, not another writer's.
    pub own: bool,
}

/// The document's sidecar, under the first of
/// [`PIECE_KEYS`](crate::sidecar::PIECE_KEYS) that has one.
pub fn locate<G: ObjectGraph + ?Sized>(graph: &G) -> Option<Located> {
    let dict = |o: Option<&Object>| match graph.resolve(o?) {
        Object::Dict(dict) => Some(dict.clone()),
        Object::Stream(stream) => Some(stream.dict.clone()),
        _ => None,
    };
    let piece = dict(graph.catalog_dict()?.get(b"PieceInfo"))?;
    let (index, data) = PIECE_KEYS
        .iter()
        .enumerate()
        .find_map(|(i, key)| Some((i, dict(piece.get(key))?)))?;
    let private = graph.resolve(data.get(b"Private")?).clone();
    Some(Located {
        data,
        private,
        own: index == 0,
    })
}

/// The `/LastModified` value an authored sidecar carries.
#[must_use]
pub fn stamp() -> Object {
    Object::String(LAST_MODIFIED.to_vec())
}

/// Store `model` in the `/PieceInfo` dictionary `piece`, under pdfcer's own
/// key. Other products' entries are kept.
pub fn store(piece: &mut Dict, stamp: Option<Object>, model: &DimensionModel) {
    let mut data = Dict::new();
    if let Some(stamp) = stamp {
        data.insert(Name::from(b"LastModified"), stamp);
    }
    data.insert(Name::from(b"Private"), serialize_model(model));
    piece.insert(Name::from(OWN_KEY), Object::Dict(data));
}
