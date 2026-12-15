//! Pure field-tree helpers shared by `merge_acroform` and the page-insert
//! field carry: coverage of a source field by inserted pages, root-name
//! collision handling, subtree reparenting and orphan counting
//! (ISO 32000-1 §12.7.3.1).

use std::collections::{BTreeMap, BTreeSet};

use crate::forms;
use pdfcer_fonts::textstring::{decode_text_string, encode_text_string};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::view::DocumentView;

/// Deepest field tree walked. §12.7.3.1 sets no limit; real forms nest a
/// handful of levels, and a cycle or hostile chain stops here
/// (`ARCHITECTURE.md` §10).
pub const MAX_FIELD_DEPTH: usize = 32;

/// How a source field's widgets sit relative to the inserted pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// No widget arrived (or the field has none).
    None,
    /// Some arrived and some did not.
    Partial,
    /// At least one arrived and every widget did.
    Full,
}

/// Whether `dict`, a `/Kids` entry, is a field rather than a widget.
///
/// §12.7.3.1: a non-terminal field's kids are fields, a terminal field's
/// kids are widgets, and only a field carries a partial name. `/Kids` is
/// accepted too so a nameless intermediate node is not mistaken for a
/// widget.
pub fn is_field_kid(dict: &Dict) -> bool {
    dict.contains_key(b"T") || dict.contains_key(b"Kids")
}

/// The `/Kids` references of a dictionary, in order.
pub fn kid_refs(view: &DocumentView<'_>, dict: &Dict) -> Vec<ObjId> {
    dict.get(b"Kids")
        .map(|o| view.graph().resolve(o))
        .and_then(Object::as_array)
        .map(|kids| kids.iter().filter_map(Object::as_reference).collect())
        .unwrap_or_default()
}

/// Classify a source field's widgets against `mapping` (what the page copy
/// brought across). A leaf with `/Rect` that did not arrive is a widget
/// left behind; a leaf with neither is a pure container and counts as
/// nothing.
pub fn coverage(
    view: &DocumentView<'_>,
    root: ObjId,
    mapping: &BTreeMap<ObjId, ObjId>,
) -> Coverage {
    let (mut on, mut off) = (0usize, 0usize);
    let mut stack = vec![(root, 0usize)];
    let mut visited = BTreeSet::new();
    while let Some((id, depth)) = stack.pop() {
        if depth > MAX_FIELD_DEPTH || !visited.insert(id) {
            continue;
        }
        let Some(dict) = view.graph().resolved(id).as_dict() else {
            continue;
        };
        let kids = kid_refs(view, dict);
        if kids.is_empty() {
            if mapping.contains_key(&id) {
                on = on.saturating_add(1);
            } else if dict.contains_key(b"Rect") {
                off = off.saturating_add(1);
            }
        } else {
            stack.extend(kids.into_iter().map(|k| (k, depth.saturating_add(1))));
        }
    }
    match (on, off) {
        (0, _) => Coverage::None,
        (_, 0) => Coverage::Full,
        _ => Coverage::Partial,
    }
}

/// Terminal fields at or below `root` in the source.
pub fn count_terminals(view: &DocumentView<'_>, root: ObjId) -> usize {
    let mut count = 0usize;
    let mut stack = vec![(root, 0usize)];
    let mut visited = BTreeSet::new();
    while let Some((id, depth)) = stack.pop() {
        if depth > MAX_FIELD_DEPTH || !visited.insert(id) {
            continue;
        }
        let Some(dict) = view.graph().resolved(id).as_dict() else {
            continue;
        };
        let field_kids: Vec<ObjId> = kid_refs(view, dict)
            .into_iter()
            .filter(|k| {
                view.graph()
                    .resolved(*k)
                    .as_dict()
                    .is_some_and(is_field_kid)
            })
            .collect();
        if field_kids.is_empty() {
            count = count.saturating_add(1);
        } else {
            stack.extend(field_kids.into_iter().map(|k| (k, depth.saturating_add(1))));
        }
    }
    count
}

/// The first segments of every fully qualified name in `graph`'s form: the
/// names a new top-level field must not reuse.
///
/// Root names, not terminal names: a target holding `Name.First` and an
/// arriving root `Name` with kid `Last` share the root `Name`, and two root
/// dictionaries with one name are one field by §12.7.3.1. Comparing against
/// terminal names alone passes them both; the group names supply the
/// non-terminal roots.
pub fn taken_root_names<G: ObjectGraph + ?Sized>(graph: &G) -> BTreeSet<String> {
    forms::parse_acroform(graph)
        .map(|f| {
            f.fields
                .iter()
                .map(|x| x.fully_qualified_name.as_str())
                .chain(f.groups.iter().map(|g| g.fully_qualified_name.as_str()))
                .map(|fqn| fqn.split('.').next().unwrap_or(fqn).to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Rename a staged top-level field when its `/T` is already in `taken`;
/// records the name it ends with. Returns whether it renamed.
pub fn rename_if_taken(field: &mut Dict, taken: &mut BTreeSet<String>) -> bool {
    let Some(Object::String(bytes)) = field.get(b"T") else {
        return false;
    };
    let original = decode_text_string(bytes).text;
    if taken.contains(&original) {
        let renamed = unique_field_name(&original, taken);
        field.insert(
            Name::from(b"T"),
            Object::String(encode_text_string(&renamed)),
        );
        taken.insert(renamed);
        true
    } else {
        taken.insert(original);
        false
    }
}

/// Point every staged kid below `root` back at its parent, at every level,
/// and return the ids of the subtree (`root` included).
///
/// The copy drops `/Parent` (`import_dict`), so without this a grandchild
/// widget is reachable from its field and not the other way round, and
/// inheritance (§12.7.3.2) stops at the first level.
pub fn reparent_subtree(root: ObjId, scratch: &mut BTreeMap<ObjId, Object>) -> BTreeSet<ObjId> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![(root, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        if depth > MAX_FIELD_DEPTH || !seen.insert(id) {
            continue;
        }
        let kids: Vec<ObjId> = match scratch.get(&id) {
            Some(Object::Dict(d)) => match d.get(b"Kids") {
                Some(Object::Array(k)) => k.iter().filter_map(Object::as_reference).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        for kid in kids {
            if let Some(Object::Dict(kid_dict)) = scratch.get_mut(&kid) {
                kid_dict.insert(Name::from(b"Parent"), Object::Reference(id));
                stack.push((kid, depth.saturating_add(1)));
            }
        }
    }
    seen
}

/// Widgets on the new pages that no carried field claims, and the subset
/// with no `/T` of their own (a bare kid whose name, type and value were
/// only in an ancestor). Returns `(orphaned, unrecoverable)`.
///
/// Counted from `scratch`: the copy keeps `/T` exactly when the source had
/// it, so the copy answers the same question the source would.
pub fn count_orphans(
    new_pages: &[ObjId],
    claimed: &BTreeSet<ObjId>,
    scratch: &BTreeMap<ObjId, Object>,
) -> (usize, usize) {
    let (mut orphaned, mut unrecoverable) = (0usize, 0usize);
    for page in new_pages {
        let Some(Object::Dict(page)) = scratch.get(page) else {
            continue;
        };
        let annots = match page.get(b"Annots") {
            Some(Object::Array(list)) => list.as_slice(),
            Some(Object::Reference(r)) => match scratch.get(r) {
                Some(Object::Array(list)) => list.as_slice(),
                _ => continue,
            },
            _ => continue,
        };
        for id in annots.iter().filter_map(Object::as_reference) {
            if claimed.contains(&id) {
                continue;
            }
            let Some(Object::Dict(annot)) = scratch.get(&id) else {
                continue;
            };
            if matches!(annot.get(b"Subtype"), Some(Object::Name(n)) if n.as_bytes() == b"Widget") {
                orphaned = orphaned.saturating_add(1);
                unrecoverable =
                    unrecoverable.saturating_add(usize::from(!annot.contains_key(b"T")));
            }
        }
    }
    (orphaned, unrecoverable)
}

/// Whether any staged node in `ids` is a signature field (`/FT /Sig`).
pub fn has_signature_field(ids: &BTreeSet<ObjId>, scratch: &BTreeMap<ObjId, Object>) -> bool {
    ids.iter().any(|id| {
        matches!(scratch.get(id), Some(Object::Dict(d))
            if matches!(d.get(b"FT"), Some(Object::Name(n)) if n.as_bytes() == b"Sig"))
    })
}

/// A field name not already in `taken`, derived from `base`.
///
/// `Address` → `Address_2` → `Address_3`. The suffix starts at 2 because the
/// unsuffixed name is conceptually the first, and an `Address_1` beside a
/// bare `Address` reads as though a numbering scheme was intended.
///
/// Bounded by a counter rather than looping forever: a document that somehow
/// holds every candidate falls back to appending the field index, which is
/// unique by construction.
pub fn unique_field_name(base: &str, taken: &BTreeSet<String>) -> String {
    for n in 2..10_000u32 {
        let candidate = format!("{base}_{n}");
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    format!("{base}_{}", taken.len())
}
