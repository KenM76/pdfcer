//! The optional-content questions a content stream asks: is a `BDC /OC`
//! section hidden, and is a form or image XObject hidden by its own `/OC`.

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object, Stream};
use pdfcer_model::optional_content::{group_id, is_ocmd, oc_object_is_hidden, oc_refs};

use super::Interpreter;
use crate::UnregisteredGroup;
use crate::canvas::Canvas;

/// The optional-content sets a content stream computes on first use.
#[derive(Default)]
pub(super) struct OcSets {
    /// The groups that are OFF, each as listed and as its chain's end.
    pub(super) off: Option<BTreeSet<ObjId>>,
    /// `/OCProperties /OCGs`, for [`UnregisteredGroup::Ignore`].
    pub(super) registered: Option<BTreeSet<ObjId>>,
}

/// Whether the `/Properties` entry `key`, named by `BDC /OC`, hides its
/// section; `None` when the resources have no such entry or it cannot be
/// classified.
///
/// The entry is an optional content group, which §8.11.3.2 requires to be
/// indirect, or a membership dictionary, which may be written in place;
/// both are evaluated, and its `/Type` may be indirect (§7.3.10). A group
/// written in place has no identity to key visibility on, so it is
/// unclassifiable. Under [`UnregisteredGroup::Ignore`] a group missing from
/// `/OCProperties /OCGs` is not optional content (ISO 32000-2 §8.11.3.2), so
/// its section shows.
pub(super) fn property_hidden(interp: &mut Interpreter<'_>, key: &[u8]) -> Option<bool> {
    let doc = interp.doc;
    let entry = interp
        .resources
        .get(b"Properties")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)?
        .get(key)?;
    let classifiable = match entry {
        Object::Reference(_) => true,
        Object::Dict(d) => d
            .get(b"Type")
            .and_then(|t| doc.resolve(t).as_name())
            .is_some_and(|n| n.as_bytes() == b"OCMD"),
        _ => false,
    };
    if let Object::Reference(id) = entry
        && interp.policy.unregistered_group == UnregisteredGroup::Ignore
        && !doc
            .resolve(entry)
            .as_dict()
            .is_some_and(|d| is_ocmd(doc, d))
        && !registered(interp).contains(&group_id(doc, *id))
    {
        return Some(false);
    }
    classifiable.then(|| oc_object_is_hidden(doc, entry, interp.oc_off_set()))
}

/// The groups `/OCProperties /OCGs` lists, each as its reference chain's
/// end ([`group_id`]), computed on first use.
fn registered<'s>(interp: &'s mut Interpreter<'_>) -> &'s BTreeSet<ObjId> {
    let doc = interp.doc;
    interp.oc.registered.get_or_insert_with(|| {
        let ocgs = doc
            .catalog_dict()
            .and_then(|c| c.get(b"OCProperties"))
            .and_then(|o| doc.resolve(o).as_dict())
            .and_then(|ocp| ocp.get(b"OCGs"));
        oc_refs(doc, ocgs)
            .into_iter()
            .map(|g| group_id(doc, g))
            .collect()
    })
}

/// Whether an XObject's own `/OC` entry (§8.11.3.3) hides it; `false`
/// without one.
pub(super) fn own_hidden(interp: &mut Interpreter<'_>, dict: &Dict) -> bool {
    let doc = interp.doc;
    dict.get(b"OC")
        .is_some_and(|oc| oc_object_is_hidden(doc, oc, interp.oc_off_set()))
}

/// Run a top-level form (an annotation appearance) unless its own `/OC`
/// hides it: an appearance stream on an OFF layer paints nothing.
pub(super) fn run_top_form(
    interp: &mut Interpreter<'_>,
    id: Option<ObjId>,
    stream: &Stream,
    canvas: &mut Canvas<'_>,
) {
    if own_hidden(interp, &stream.dict) {
        interp.diag.oc_sections_hidden += 1;
    } else {
        interp.do_form(id, stream, canvas, false);
    }
}
