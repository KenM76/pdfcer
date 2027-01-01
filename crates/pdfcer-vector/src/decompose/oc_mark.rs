//! The `/OC` of one open marked-content section.

use super::XObjectResolver;
use pdfcer_model::object::{Dict, ObjId};

/// One marked-content section's `/OC` (ISO 32000-1 §8.11.3.2).
#[derive(Debug, Clone)]
pub(super) enum OcMark {
    /// Not an `/OC` section, or one whose `/Pn` did not resolve.
    Plain,
    /// A referenced group or membership dictionary.
    Group(ObjId),
    /// A membership dictionary written in place.
    InPlace(Dict),
}

impl OcMark {
    /// §8.11.3.2: `BDC /OC /Pn` names `/Pn` in the `/Properties`
    /// subdictionary; `Plain` when `key` is missing or names nothing
    /// optional. Membership only; visibility is evaluated later.
    pub(super) fn resolve(xobjects: &dyn XObjectResolver, key: Option<&Vec<u8>>) -> OcMark {
        let Some(key) = key else {
            return OcMark::Plain;
        };
        if let Some(g) = xobjects.oc_group(key) {
            OcMark::Group(g)
        } else if let Some(d) = xobjects.oc_in_place(key) {
            OcMark::InPlace(d)
        } else {
            OcMark::Plain
        }
    }

    /// The group id, for a section whose `/OC` is a reference.
    pub(super) fn group(&self) -> Option<ObjId> {
        match self {
            OcMark::Group(g) => Some(*g),
            _ => None,
        }
    }
}
