//! The staging half of metadata removal: direct edits to `/Info`, `/Metadata`,
//! `/PieceInfo`, thumbnails, JavaScript slots and the file identifier, and the
//! one command that commits them with the objects they orphaned.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::reach::{collect_references, reachable};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

use crate::doc_metadata::{
    DocumentIdAction, JsSlot, MetadataItemId, MetadataRemoval, MetadataRemoveOptions, NotRemoved,
    Target,
};

/// Edits staged for the one direct-edit command.
#[derive(Default)]
pub struct Staged {
    pub scratch: BTreeMap<ObjId, Object>,
    pub trailer: Option<Dict>,
    pub detached: Vec<Object>,
}

/// Stages removal of every metadata kind `options` selects in `target`
/// into `st`, without committing; `remove_metadata` and `optimize` share it.
pub fn stage_metadata(
    core: &SessionCore,
    target: &Target,
    options: &MetadataRemoveOptions,
    st: &mut Staged,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    match target {
        Target::Info(key) => stage_info(core, key, st),
        Target::Xmp(owner) => strip_metadata_key(core, st, *owner, &[b"Metadata"]),
        Target::PieceInfo(owner) => strip_metadata_key(core, st, *owner, &[b"PieceInfo"]),
        Target::Thumb(owner) => strip_metadata_key(core, st, *owner, &[b"Thumb"]),
        Target::Js(owner, JsSlot::OpenAction) => {
            strip_metadata_key(core, st, *owner, &[b"OpenAction"])
        }
        Target::Js(owner, JsSlot::Action) => strip_metadata_key(core, st, *owner, &[b"A"]),
        Target::Js(owner, JsSlot::Additional(trigger)) => {
            strip_metadata_key(core, st, *owner, &[b"AA", trigger])
        }
        Target::JsNames => {
            let catalog = core.trailer.get(b"Root").and_then(Object::as_reference);
            strip_metadata_key(
                core,
                st,
                catalog.ok_or("no catalog")?,
                &[b"Names", b"JavaScript"],
            )
        }
        Target::Revisions => {
            notes.push("earlier revisions are dropped by a full rewrite".to_owned());
            Ok(())
        }
        Target::DocumentId => stage_document_id(core, options.document_id, st, notes),
        _ => Err("not a direct edit".to_owned()),
    }
}

fn stage_info(core: &SessionCore, key: &[u8], st: &mut Staged) -> Result<(), String> {
    match core.trailer.get(b"Info") {
        Some(Object::Reference(info)) => strip_metadata_key(core, st, *info, &[key]),
        Some(Object::Dict(_)) => {
            let trailer = st.trailer.get_or_insert_with(|| core.trailer.clone());
            let mut info = trailer.remove(b"Info").ok_or("no document information")?;
            let removed = match &mut info {
                Object::Dict(d) => d.remove(key),
                _ => None,
            };
            trailer.insert(Name::from(b"Info"), info);
            removed
                .map(|v| st.detached.push(v))
                .ok_or_else(|| "already absent".to_owned())
        }
        _ => Err("no document information".to_owned()),
    }
}

fn stage_document_id(
    core: &SessionCore,
    action: DocumentIdAction,
    st: &mut Staged,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    if core.trailer.get(b"Encrypt").is_some() {
        return Err("an encrypted file's key is derived from its identifier".to_owned());
    }
    let trailer = st.trailer.get_or_insert_with(|| core.trailer.clone());
    match action {
        DocumentIdAction::Remove => {
            trailer.remove(b"ID").ok_or("already absent")?;
            if core.base.version().major >= 2 {
                notes.push("PDF 2.0 requires a file identifier; this file now has none".to_owned());
            }
        }
        _ => {
            let pair = (
                pdfcer_model::crypto::rng::array::<16>(),
                pdfcer_model::crypto::rng::array::<16>(),
            );
            let (Ok(a), Ok(b)) = pair else {
                return Err("no random source on this platform to make a new identifier".to_owned());
            };
            let id = vec![Object::String(a.to_vec()), Object::String(b.to_vec())];
            trailer.insert(Name::from(b"ID"), Object::Array(id));
        }
    }
    Ok(())
}

/// Delete the entry at `path` under `owner`, following an indirect
/// dictionary on the way; a direct dictionary emptied by it goes too.
pub fn strip_metadata_key(
    core: &SessionCore,
    st: &mut Staged,
    owner: ObjId,
    path: &[&[u8]],
) -> Result<(), String> {
    let mut obj = st
        .scratch
        .get(&owner)
        .or_else(|| core.value(owner))
        .cloned()
        .ok_or("the object no longer exists")?;
    let dict = match &mut obj {
        Object::Dict(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return Err("not a dictionary".to_owned()),
    };
    match strip_dict(dict, path, 0)? {
        Stripped::Value(v) => {
            st.detached.push(v);
            st.scratch.insert(owner, obj);
            Ok(())
        }
        Stripped::Follow(next, rest) => strip_metadata_key(core, st, next, rest),
    }
}

/// An `/Info` emptied by the removals is dropped from the trailer.
pub fn drop_emptied_info(core: &SessionCore, st: &mut Staged) {
    let Some(info) = core.trailer.get(b"Info").and_then(Object::as_reference) else {
        return;
    };
    let empty = st
        .scratch
        .get(&info)
        .and_then(Object::as_dict)
        .is_some_and(Dict::is_empty);
    if empty {
        st.scratch.remove(&info);
        let trailer = st.trailer.get_or_insert_with(|| core.trailer.clone());
        trailer.remove(b"Info");
        st.detached.push(Object::Reference(info));
    }
}

/// Commit the staged writes with every object they orphaned removed;
/// returns how many were removed.
pub fn commit_metadata_edits<H: SessionHost + ?Sized>(host: &mut H, st: Staged) -> usize {
    if st.scratch.is_empty() && st.trailer.is_none() {
        return 0;
    }
    let removals: Vec<Removal> = orphaned_by(host.core(), &st)
        .into_iter()
        .map(|id| Removal {
            id,
            was_deleted: false,
            is_deleted: true,
        })
        .collect();
    let freed = removals.len();
    let objects = st
        .scratch
        .into_iter()
        .map(|(id, after)| ObjectWrite {
            id,
            before: host.core().state.get(&id).cloned(),
            after: Some(after),
        })
        .collect();
    let trailer = st.trailer.map(|after| (host.core().trailer.clone(), after));
    apply::commit(
        host,
        Command {
            kind: CommandKind::RemoveMetadata,
            objects,
            removals,
            trailer,
        },
    );
    freed
}

/// Every object the staged edits leave unreachable that they detached.
pub fn orphaned_by(core: &SessionCore, st: &Staged) -> Vec<ObjId> {
    let mut seeds = Vec::new();
    for value in &st.detached {
        collect_references(value, false, 0, &mut seeds);
    }
    let candidates = reachable(core, &seeds, &HashSet::new());
    let trailer = st.trailer.as_ref().unwrap_or(&core.trailer);
    let roots: Vec<ObjId> = [b"Root".as_slice(), b"Info"]
        .iter()
        .filter_map(|k| trailer.get(k).and_then(Object::as_reference))
        .collect();
    let none = HashSet::new();
    let pending = PendingGraph {
        core,
        scratch: &st.scratch,
        removed: &none,
    };
    let live = reachable(&pending, &roots, &HashSet::new());
    candidates
        .into_iter()
        .filter(|id| !live.contains(id) && !core.deleted.contains(id) && core.value(*id).is_some())
        .collect()
}

/// Files one item's staging result: removed, or not removed with the reason
/// the report discloses.
pub fn record(out: &mut MetadataRemoval, id: MetadataItemId, result: Result<(), String>) {
    match result {
        Ok(()) => out.removed.push(id),
        Err(reason) => out.not_removed.push(NotRemoved::new(id, reason)),
    }
}

enum Stripped<'p> {
    Value(Object),
    Follow(ObjId, &'p [&'p [u8]]),
}

/// Paths are at most two keys long; `depth` bounds the recursion anyway.
fn strip_dict<'p>(
    dict: &mut Dict,
    path: &'p [&'p [u8]],
    depth: usize,
) -> Result<Stripped<'p>, String> {
    let [first, rest @ ..] = path else {
        return Err("empty path".to_owned());
    };
    if rest.is_empty() {
        return dict
            .remove(first)
            .map(Stripped::Value)
            .ok_or_else(|| "already absent".to_owned());
    }
    match dict.remove(first) {
        Some(Object::Reference(next)) => {
            dict.insert(Name::from(*first), Object::Reference(next));
            Ok(Stripped::Follow(next, rest))
        }
        Some(Object::Dict(mut inner)) if depth < 4 => {
            let result = strip_dict(&mut inner, rest, depth.saturating_add(1));
            if !inner.is_empty() {
                dict.insert(Name::from(*first), Object::Dict(inner));
            }
            result
        }
        Some(other) => {
            dict.insert(Name::from(*first), other);
            Err("already absent".to_owned())
        }
        None => Err("already absent".to_owned()),
    }
}
