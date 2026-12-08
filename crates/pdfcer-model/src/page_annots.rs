//! The bounded walk over a page's `/Annots` array (ISO 32000-1 §12.5.2,
//! Table 164). Shared so the annotation model and the layers scan visit
//! exactly the same entries.

use crate::graph::ObjectGraph;
use crate::limits::MAX_ANNOTS_PER_PAGE;
use crate::object::{Dict, ObjId};

/// Call `visit` with each annotation dictionary on `page_id`, in `/Annots`
/// order, together with its object identity when reached by reference.
///
/// `/Annots` is not inheritable (§7.7.3.4), so only the page's own entry is
/// read. A null (dangling reference, §7.3.10) or non-dictionary entry is
/// skipped. At most [`MAX_ANNOTS_PER_PAGE`] dictionaries are visited.
pub fn for_each_annot_dict<'g, G, F>(graph: &'g G, page_id: ObjId, mut visit: F)
where
    G: ObjectGraph + ?Sized,
    F: FnMut(Option<ObjId>, &'g Dict),
{
    let Some(page_dict) = graph.resolved(page_id).as_dict() else {
        return;
    };
    let Some(annots_obj) = page_dict.get(b"Annots") else {
        return;
    };
    let Some(array) = graph.resolve(annots_obj).as_array() else {
        return;
    };
    let mut visited = 0;
    for entry in array {
        if visited >= MAX_ANNOTS_PER_PAGE {
            break;
        }
        let Some(dict) = graph.resolve(entry).as_dict() else {
            continue;
        };
        visited += 1;
        visit(entry.as_reference(), dict);
    }
}
