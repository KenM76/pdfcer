//! The cross-document page import: the deep copy of a page and everything it
//! references, under the rules a page insert or merge applies while it is in
//! flight, mirroring [`crate::assemble`]'s copier.
//!
//! - **Page barrier.** A reference to a source page that is not being copied
//!   (a link to page 50 on an inserted page 1) is refused rather than
//!   followed: an array holding one is refused whole, a dictionary drops the
//!   entry. Followed, it copied the page — content, resources and all — as an
//!   unreachable phantom, and the link pointed at it.
//! - **No structure tree.** The source's tags do not travel (there is no
//!   structure-tree merge), so a structure destination (ISO 32000-2
//!   §12.3.2.3) is re-pointed at its element's page, or the source's first
//!   page when the element marks none; a GoTo `/SD` (§12.6.4.2) becomes the
//!   `/D` when there is none and is dropped otherwise; and `/StructParents` /
//!   `/StructParent` (§14.7.5.4) are dropped, because they index the SOURCE
//!   parent tree and in a tagged target would name an unrelated element.
//! - **Separation sets.** A page's `/SeparationInfo` (§14.11.4) names its
//!   sibling plates, so the walk holds it and [`import_separations`] rebuilds
//!   it after every page is copied: `/Pages` names only the plates copied in
//!   the same call, under the insert's [`SeparationPolicy`], the same rule
//!   [`crate::assemble`] applies.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{InheritedRaw, PageSlot};
use pdfcer_model::view::DocumentView;
use pdfcer_session::apply::SessionHost;
use pdfcer_structure::struct_page;

use super::{PageEditError, preserve_inherited};
use crate::separation::{
    self, CopiedSeparation, SeparationImpact, SeparationPolicy, rebuilt_info, source_info,
};

/// State of one page import, live from the page copy to the outcome.
#[derive(Debug, Default)]
pub struct PageImportGuard {
    /// Source pages NOT being copied.
    barrier: BTreeSet<ObjId>,
    /// The source's first page, the fallback target of a structure link.
    first_page: Option<ObjId>,
    /// Element → its page, memoised.
    element_pages: BTreeMap<ObjId, Option<ObjId>>,
    report: PageImportReport,
    /// What a split separation set gets.
    policy: SeparationPolicy,
    /// What the separation pass did.
    separations: SeparationImpact,
}

/// What the guard did, for the outcome structs.
#[derive(Debug, Default, Clone, Copy)]
pub struct PageImportReport {
    /// References refused because they named a page left behind.
    pub links_to_pages_left_behind: usize,
    /// Structure destinations re-pointed at a page.
    pub structure_links_to_pages: usize,
    /// Of those, the ones whose element marked no page.
    pub structure_links_to_first_page: usize,
}

/// One copied page: its source object, its copy, and whether the copy is a
/// repeat (a page named again, copied through a fresh mapping).
#[derive(Debug, Clone, Copy)]
struct PageCopy {
    source: ObjId,
    copy: ObjId,
    repeat: bool,
}

/// A session host that carries the live [`PageImportGuard`].
pub trait PageImportHost: SessionHost {
    /// The import in flight, if any.
    fn page_import(&self) -> &Option<PageImportGuard>;
    /// The import in flight, if any, for update.
    fn page_import_mut(&mut self) -> &mut Option<PageImportGuard>;
}

/// Start the page import of `selected` (indices into `slots`, the source's
/// pages in order); the public verb ends it by clearing the guard.
pub fn begin_page_import<H: PageImportHost + ?Sized>(
    host: &mut H,
    slots: &[PageSlot],
    selected: &[usize],
    policy: SeparationPolicy,
) {
    let chosen: BTreeSet<ObjId> = selected
        .iter()
        .filter_map(|i| slots.get(*i).map(|s| s.id))
        .collect();
    *host.page_import_mut() = Some(PageImportGuard {
        barrier: slots
            .iter()
            .map(|s| s.id)
            .filter(|p| !chosen.contains(p))
            .collect(),
        first_page: slots.first().map(|s| s.id),
        policy,
        ..PageImportGuard::default()
    });
}

/// The live import's report, and whether `source` was tagged.
pub fn page_import_report<H: PageImportHost + ?Sized>(
    host: &H,
    source: &DocumentView<'_>,
) -> (PageImportReport, bool) {
    let report = host.page_import().as_ref().map(|g| g.report);
    let tagged = source
        .graph()
        .catalog_dict()
        .is_some_and(|c| c.contains_key(b"StructTreeRoot"));
    (report.unwrap_or_default(), tagged)
}

/// What the live import's separation pass did.
pub fn page_import_separations<H: PageImportHost + ?Sized>(host: &H) -> SeparationImpact {
    host.page_import()
        .as_ref()
        .map(|g| g.separations.clone())
        .unwrap_or_default()
}

/// Whether a page import is in flight and `id` is a page it refuses; counts
/// the refusal.
fn import_refuses<H: PageImportHost + ?Sized>(host: &mut H, id: ObjId) -> bool {
    let Some(guard) = host.page_import_mut().as_mut() else {
        return false;
    };
    let refused = guard.barrier.contains(&id);
    guard.report.links_to_pages_left_behind += usize::from(refused);
    refused
}

/// `items` re-pointed at its element's page when it is a structure
/// destination and a page import is in flight; `None` otherwise.
fn import_struct_dest<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    items: &[Object],
) -> Option<Vec<Object>> {
    host.page_import().as_ref()?;
    let elem = struct_page::struct_target(source.graph(), items)?;
    let guard = host.page_import_mut().as_mut()?;
    let found = *guard
        .element_pages
        .entry(elem)
        .or_insert_with(|| struct_page::element_page(source.graph(), elem));
    guard.report.structure_links_to_pages += 1;
    let page = found.or_else(|| {
        guard.report.structure_links_to_first_page += 1;
        guard.first_page
    });
    let mut out = vec![page.map_or(Object::Null, Object::Reference)];
    out.extend(items.iter().skip(1).cloned());
    Some(out)
}

/// The key `key` of `dict` takes in the copy, or `None` to drop it.
fn import_key<H: PageImportHost + ?Sized>(host: &H, dict: &Dict, key: &Name) -> Option<Name> {
    if host.page_import().is_none() {
        return Some(key.clone());
    }
    match key.as_bytes() {
        b"StructParents" | b"StructParent" => None,
        b"SD" if struct_page::goto_like(dict) => dict.get(b"D").is_none().then(|| Name::from(b"D")),
        _ => Some(key.clone()),
    }
}

/// Whether the import walk holds `key` of `dict` (writing a null in its
/// place) for [`import_separations`] to fill.
fn import_holds<H: PageImportHost + ?Sized>(host: &H, dict: &Dict, key: &Name) -> bool {
    host.page_import().is_some()
        && key.as_bytes() == b"SeparationInfo"
        && dict.get(b"Type").and_then(Object::as_name) == Some(&Name::from(b"Page"))
}

/// Allocate the next free object number, or report the number space exhausted.
pub(super) fn alloc_id<H: SessionHost + ?Sized>(host: &mut H) -> Result<ObjId, PageEditError> {
    let number = host
        .core_mut()
        .alloc_number()
        .ok_or(PageEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

/// Copy one source object, and everything it references, into the session at
/// fresh object numbers; returns the new identity of `id`.
///
/// Idempotent per object: `mapping` is consulted first, so a resource shared
/// by two imported pages is copied **once** and both pages point at the same
/// copy — which is also what stops a cyclic reference from recursing
/// forever, because the mapping entry is inserted **before** the children
/// are walked.
///
/// Stream payloads are re-staged into the session's buffer (R45) and given
/// a span in the session's coordinate system. A copied stream that kept its
/// source span would slice this document's bytes at an offset that means
/// nothing here — the classic cross-document span mis-slice.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`].
pub fn import_object<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    id: ObjId,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<ObjId, PageEditError> {
    if let Some(existing) = mapping.get(&id) {
        return Ok(*existing);
    }
    let new_id = alloc_id(host)?;
    // Inserted BEFORE the walk. A page whose resources refer back to it —
    // legal, and real in the wild — would otherwise recurse until the stack
    // ran out.
    mapping.insert(id, new_id);

    let Some(value) = source.graph().value(id) else {
        // A dangling reference resolves to null (§7.3.10, "shall not be
        // considered an error"), so it is copied as null rather than failing
        // the whole insert.
        scratch.insert(new_id, Object::Null);
        return Ok(new_id);
    };
    let owned = value.clone();
    let copied = import_value(host, source, &owned, mapping, scratch)?;
    scratch.insert(new_id, copied);
    Ok(new_id)
}

/// The value half of [`import_object`] — deep-copies a value, replacing every
/// reference with its imported counterpart. A value the page barrier refuses
/// becomes `null`.
///
/// # Errors
///
/// As [`import_object`].
pub fn import_value<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    value: &Object,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<Object, PageEditError> {
    Ok(import_or_refuse(host, source, value, mapping, scratch)?.unwrap_or(Object::Null))
}

/// [`import_value`], with `None` for a value the page barrier refuses: a
/// reference to a page left behind, or an array holding one.
fn import_or_refuse<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    value: &Object,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<Option<Object>, PageEditError> {
    Ok(Some(match value {
        Object::Reference(id) if !mapping.contains_key(id) && import_refuses(host, *id) => {
            return Ok(None);
        }
        Object::Reference(id) => {
            Object::Reference(import_object(host, source, *id, mapping, scratch)?)
        }
        Object::Array(items) => {
            let redirected = import_struct_dest(host, source, items);
            let items = redirected.as_deref().unwrap_or(items);
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let Some(copied) = import_or_refuse(host, source, item, mapping, scratch)? else {
                    return Ok(None);
                };
                out.push(copied);
            }
            Object::Array(out)
        }
        Object::Dict(dict) => Object::Dict(import_dict(host, source, dict, mapping, scratch)?),
        Object::Stream(stream) => {
            let dict = import_dict(host, source, &stream.dict, mapping, scratch)?;
            // `None` means the span could not be served — a logic error
            // rather than a data error (see `StreamSource::slice`). An empty
            // payload keeps the object well-formed instead of failing the
            // whole insert on one unreadable stream.
            let bytes: Vec<u8> = source
                .source()
                .slice(stream.data_span)
                .unwrap_or(&[])
                .to_vec();
            let span = host.core_mut().stage_bytes(&bytes);
            Object::Stream(Stream {
                dict,
                data_span: span,
            })
        }
        other => other.clone(),
    }))
}

/// Dictionary half of the import walk, split out so `/Parent` is dropped in
/// exactly one place.
fn import_dict<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    dict: &Dict,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<Dict, PageEditError> {
    let mut out = Dict::new();
    for (key, item) in dict.iter() {
        // `/Parent` is dropped from EVERY dictionary. On a page it points up
        // the source's page tree, which must not come across; the caller
        // re-points it. On a widget (§12.7.3.1) it points at the field,
        // whose `/Kids` reach sibling widgets on pages that were not
        // inserted. The field tree is carried separately, with that barrier,
        // and re-parents what it claims; a widget it does not claim is
        // counted in `InsertOutcome::orphaned_widgets`.
        if key.as_bytes() == b"Parent" {
            continue;
        }
        if import_holds(host, dict, key) {
            out.insert(key.clone(), Object::Null);
            continue;
        }
        let Some(key) = import_key(host, dict, key) else {
            continue;
        };
        // A refused entry is dropped: §7.3.7 makes it the same as null.
        if let Some(copied) = import_or_refuse(host, source, item, mapping, scratch)? {
            out.insert(key, copied);
        }
    }
    Ok(out)
}

/// Copy each of `source_pages` under `parent_id`, in order; returns the new
/// page ids.
///
/// A page named again gets its own complete copy (a fresh mapping), as a
/// separate call would: through the shared mapping a repeat resolved to the
/// first copy, and `/Kids` listing one page twice is a cycle to the
/// page-tree walk. `mapping` holds each page's first copy only, which is
/// what a merge's field import (never a repeat) needs.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`], or
/// [`PageEditError::SeparationSplit`] under [`SeparationPolicy::Refuse`].
pub fn import_pages<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    source_slots: &[PageSlot],
    source_pages: &[usize],
    parent_id: ObjId,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<Vec<ObjId>, PageEditError> {
    let mut new_page_ids = Vec::with_capacity(source_pages.len());
    let mut copies = Vec::with_capacity(source_pages.len());
    let mut seen = BTreeSet::new();
    for index in source_pages {
        let Some(slot) = source_slots.get(*index) else {
            continue;
        };
        let first = seen.insert(*index);
        let new_id = if first {
            import_object(host, source, slot.id, mapping, scratch)?
        } else {
            import_object(host, source, slot.id, &mut BTreeMap::new(), scratch)?
        };
        if let Some(Object::Dict(mut page)) = scratch.get(&new_id).cloned() {
            // Re-point /Parent at the target's node; following the source's
            // would have dragged its whole page tree over.
            page.insert(Name::from(b"Parent"), Object::Reference(parent_id));
            // An attribute the source page INHERITED but its new parent does
            // not supply is written onto the page itself, as a reorder does
            // when a page changes parent.
            let landing = InheritedRaw::default();
            for (key, replacement) in preserve_inherited(&page, &slot.inherited, &landing) {
                page.insert(Name::from(key), replacement);
            }
            scratch.insert(new_id, Object::Dict(page));
        }
        new_page_ids.push(new_id);
        copies.push(PageCopy {
            source: slot.id,
            copy: new_id,
            repeat: !first,
        });
    }
    import_separations(host, source, &copies, mapping, scratch)?;
    Ok(new_page_ids)
}

/// Fill each copied page's held `/SeparationInfo`: `/Pages` names the copies
/// of the plates copied in this call, or for a repeat only the repeat
/// itself; the guard's policy applies to a split set. A set the source
/// shares through one indirect object stays one shared object across the
/// first copies.
fn import_separations<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    copies: &[PageCopy],
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<(), PageEditError> {
    let Some(policy) = host.page_import().as_ref().map(|g| g.policy) else {
        return Ok(());
    };
    let mut split_sets = HashSet::new();
    for page_copy in copies {
        let Some(page) = source.graph().resolved(page_copy.source).as_dict() else {
            continue;
        };
        if !page.contains_key(b"SeparationInfo") {
            continue;
        }
        let (plan, impact) = separation::plan_copied(
            source.graph(),
            page,
            |member| {
                if page_copy.repeat {
                    (member == page_copy.source).then_some(page_copy.copy)
                } else {
                    mapping.get(&member).copied()
                }
            },
            policy,
            &mut split_sets,
        )?;
        if let Some(guard) = host.page_import_mut().as_mut() {
            separation::accumulate(&mut guard.separations, &impact);
        }
        let value = if page_copy.repeat {
            import_separation(host, source, page, plan, &mut BTreeMap::new(), scratch)?
        } else {
            import_separation(host, source, page, plan, mapping, scratch)?
        };
        if let Some(Object::Dict(copied)) = scratch.get_mut(&page_copy.copy) {
            match value {
                Some(value) => copied.insert(Name::from(b"SeparationInfo"), value),
                None => drop(copied.remove(b"SeparationInfo")),
            }
        }
    }
    Ok(())
}

/// The value one copied page's `/SeparationInfo` takes under `plan`, `None`
/// to drop it. An indirect source dictionary is memoised in `mapping`, so
/// plates sharing it share the rebuilt copy.
fn import_separation<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    page: &Dict,
    plan: CopiedSeparation,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<Option<Object>, PageEditError> {
    let members = match plan {
        CopiedSeparation::Discard => return Ok(None),
        CopiedSeparation::Members(members) => members,
        CopiedSeparation::Untouched => {
            let Some(original) = page.get(b"SeparationInfo") else {
                return Ok(None);
            };
            return import_or_refuse(host, source, original, mapping, scratch);
        }
    };
    let Some((info, shared)) = source_info(source.graph(), page) else {
        return Ok(None);
    };
    if let Some(existing) = shared.and_then(|id| mapping.get(&id).copied()) {
        return Ok(Some(Object::Reference(existing)));
    }
    let number = match shared {
        Some(id) => {
            let new_id = alloc_id(host)?;
            mapping.insert(id, new_id);
            Some(new_id)
        }
        None => None,
    };
    let rebuilt = rebuilt_info(info, &members, |value| {
        import_or_refuse(host, source, value, mapping, scratch)
    })?;
    Ok(Some(match number {
        Some(new_id) => {
            scratch.insert(new_id, Object::Dict(rebuilt));
            Object::Reference(new_id)
        }
        None => Object::Dict(rebuilt),
    }))
}
