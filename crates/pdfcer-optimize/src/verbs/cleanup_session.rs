//! The session half of an optimize clean-up: planning over the edited
//! document and the one named-destination rewrite it commits itself. Link and
//! bookmark deletion stays with the session's delete verbs.

use std::collections::{BTreeMap, HashSet};

use pdfcer_annot::outline::{DestinationReader, read_outline};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::name_tree::name_tree_entries;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_pageops::references::DestinationResolver;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::census;

use super::cleanup;
use crate::cleanup::{CleanupOptions, CleanupPlan};

/// Why [`remove_named_destinations`] refused. Nothing is committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedDestError {
    /// The catalog is missing or not a dictionary.
    NotADictionary {
        /// The offending object.
        id: ObjId,
        /// The key the edit wanted to write.
        key: &'static str,
    },
    /// The name tree spans several nodes; this verb reads them but does not
    /// rebuild one.
    NameTreeUnsupported,
}

/// What `options` would clean up in the session's current document, with a
/// note for every check that was skipped or that the operator must weigh.
pub fn plan_cleanup(
    core: &SessionCore,
    options: &CleanupOptions,
    notes: &mut Vec<String>,
) -> CleanupPlan {
    let mut plan = CleanupPlan::default();
    if options.is_none() {
        return plan;
    }
    if census(core).forbids_structural_change() {
        notes.push("a certification signature forbids deletions; nothing was cleaned up".into());
        return plan;
    }
    if options.invalid_links || options.invalid_bookmarks {
        let reader = DestinationReader::new(core);
        if reader.page_tree_error().is_some() {
            notes.push(
                "the page tree cannot be walked; links and bookmarks were not checked".into(),
            );
        } else {
            if options.invalid_links {
                plan.links = cleanup::broken_links(core, &reader);
            }
            if options.invalid_bookmarks {
                plan.bookmarks = cleanup::broken_bookmarks(&read_outline(core).items);
            }
        }
    }
    if options.unreferenced_destinations {
        plan.destinations = unreferenced_destinations(core, notes);
        if !plan.destinations.is_empty() {
            notes.push(format!(
                "{} named destination(s) removed; a link from another file to one of them \
                 no longer resolves",
                plan.destinations.len()
            ));
        }
    }
    plan
}

fn unreferenced_destinations(core: &SessionCore, notes: &mut Vec<String>) -> Vec<Vec<u8>> {
    let defined = DestinationResolver::new(core);
    if defined.named_count() == 0 {
        return Vec::new();
    }
    if let Some(tree) = cleanup::dests_tree(core)
        && name_tree_entries(core, tree).is_none()
    {
        notes.push("the named-destination tree is too deep to read whole; kept".into());
        return Vec::new();
    }
    let mut named = HashSet::new();
    let mut javascript = false;
    for id in core.live_object_ids() {
        if let Some(value) = core.value(id) {
            cleanup::scan_names(value, &mut named, &mut javascript);
        }
    }
    if javascript {
        notes.push(
            "the file holds JavaScript, which can name a destination; named destinations \
             were kept"
                .into(),
        );
        return Vec::new();
    }
    let mut todo: Vec<Vec<u8>> = named.iter().cloned().collect();
    while let Some(key) = todo.pop() {
        if let Some(next) = defined
            .lookup(&key)
            .and_then(|v| cleanup::name_bytes(core.resolve(v)))
            && named.insert(next.clone())
        {
            todo.push(next);
        }
    }
    let mut out: Vec<Vec<u8>> = defined
        .iter()
        .map(|(k, _)| k.to_vec())
        .filter(|k| !named.contains(k))
        .collect();
    out.sort();
    out
}

/// Remove `names` from both destination namespaces in one committed command.
/// Returns how many names were asked for.
///
/// # Errors
///
/// [`NamedDestError`]; nothing is committed.
pub fn remove_named_destinations<H: SessionHost + ?Sized>(
    host: &mut H,
    names: &[Vec<u8>],
) -> Result<usize, NamedDestError> {
    let gone: HashSet<&[u8]> = names.iter().map(Vec::as_slice).collect();
    let core = host.core();
    let root = |id| NamedDestError::NotADictionary { id, key: "Root" };
    let catalog_id = core.catalog_id().ok_or_else(|| root(ObjId::new(0, 0)))?;
    let Some(Object::Dict(mut catalog)) = core.value(catalog_id).cloned() else {
        return Err(root(catalog_id));
    };
    let mut writes: BTreeMap<ObjId, Object> = BTreeMap::new();
    if let Some(legacy) = catalog.get(b"Dests").cloned() {
        let pruned = core
            .deref_dict(Some(&legacy))
            .map(|d| cleanup::prune_dict(&d, &gone));
        place(core, &mut catalog, b"Dests", &legacy, pruned, &mut writes);
    }
    if let Some(names_obj) = catalog.get(b"Names").cloned()
        && let Some(mut names_dict) = core.deref_dict(Some(&names_obj))
        && let Some(tree_obj) = names_dict.get(b"Dests").cloned()
    {
        let entries = cleanup::dests_tree(core).and_then(|t| name_tree_entries(core, t));
        let Some(entries) = entries else {
            return Err(NamedDestError::NameTreeUnsupported);
        };
        let leaf = cleanup::flat_leaf(entries, &gone);
        let is_leaf = core
            .deref_dict(Some(&tree_obj))
            .is_some_and(|d| !d.contains_key(b"Kids"));
        if is_leaf {
            let value = Some(leaf);
            place(
                core,
                &mut names_dict,
                b"Dests",
                &tree_obj,
                value,
                &mut writes,
            );
        } else {
            names_dict.insert(Name::from(&b"Dests"[..]), Object::Dict(leaf));
        }
        let names_dict = Object::Dict(names_dict);
        match names_obj {
            Object::Reference(id) => {
                writes.insert(id, names_dict);
            }
            _ => catalog.insert(Name::from(&b"Names"[..]), names_dict),
        }
    }
    writes.entry(catalog_id).or_insert(Object::Dict(catalog));
    let objects: Vec<ObjectWrite> = writes
        .into_iter()
        .map(|(id, after)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(after),
        })
        .collect();
    apply::commit(
        host,
        Command {
            kind: CommandKind::Optimize { count: names.len() },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(names.len())
}

/// Replace `holder[key]` with `value`, or the object `original` refers to
/// when that is a dictionary.
fn place(
    core: &SessionCore,
    holder: &mut Dict,
    key: &[u8],
    original: &Object,
    value: Option<Dict>,
    writes: &mut BTreeMap<ObjId, Object>,
) {
    let Some(value) = value else { return };
    match original {
        Object::Reference(id) if matches!(core.value(*id), Some(Object::Dict(_))) => {
            writes.insert(*id, Object::Dict(value));
        }
        _ => holder.insert(Name::from(key), Object::Dict(value)),
    }
}
