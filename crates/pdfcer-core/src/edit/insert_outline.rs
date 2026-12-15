//! The bookmarks (ISO 32000-1 §12.3.3) and named destinations (§12.3.2.3)
//! an in-session insert carries for the pages it copied.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::{EditError, EditSession, unique_dest_key};
use crate::object::{Dict, Name, ObjId, Object};
use crate::pageops::insert_outline::{
    Entry, SourceDests, count, dest_key, explicit_array, link_children, prune, read_outline,
    rewrite_links, write_heading,
};
use crate::pageops::references::DestinationResolver;
use crate::pageops::{InsertOptions, InsertedOutline};
use crate::view::DocumentView;
use pdfcer_annot::verbs::outline::append_outline_items;

/// What the carry added, for `InsertOutcome`.
#[derive(Debug, Default)]
pub(super) struct OutlineCarry {
    pub(super) items: usize,
    pub(super) dests: usize,
    pub(super) dests_renamed: usize,
    /// Source bookmarks among [`Self::items`] (the heading excluded).
    pub(super) from_source: usize,
}

impl EditSession {
    /// Carry what `opts` asks for: named destinations naming an inserted
    /// page (and the links on the new pages that use them), then bookmarks
    /// aimed at one. Writes into `scratch`.
    pub(super) fn carry_inserted_outline(
        &mut self,
        source: &DocumentView<'_>,
        opts: &InsertOptions,
        new_page_ids: &[ObjId],
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<OutlineCarry, EditError> {
        let mut out = OutlineCarry::default();
        if !opts.named_destinations && opts.outline == InsertedOutline::Drop {
            return Ok(out);
        }
        let new: HashSet<ObjId> = new_page_ids.iter().copied().collect();
        let mut carry = SourceDests {
            inserted: mapping
                .iter()
                .filter(|(_, n)| new.contains(n))
                .map(|(s, _)| *s)
                .collect(),
            keys: BTreeMap::new(),
            resolver: DestinationResolver::new(source.graph()),
            source,
        };
        if opts.named_destinations {
            (out.dests, out.dests_renamed) = self.carry_dests(&mut carry, mapping, scratch)?;
            rewrite_links(new_page_ids, &carry.keys, scratch);
        }
        let Some(first_page) = new_page_ids.first().copied() else {
            return Ok(out);
        };
        if opts.outline == InsertedOutline::Drop {
            return Ok(out);
        }
        let entries = prune(read_outline(&carry), &carry.inserted);
        let top = self.emit(&entries, ObjId::new(0, 0), &carry, mapping, scratch)?;
        out.from_source = count(&entries);
        out.items = out.from_source;
        if let InsertedOutline::UnderParent(title) = &opts.outline {
            let parent = self.heading(title, first_page, &top, scratch)?;
            append_outline_items(&mut self.core, &[parent], scratch)?;
            out.items += 1;
        } else {
            append_outline_items(&mut self.core, &top, scratch)?;
        }
        Ok(out)
    }

    /// Copy the source's named destinations that resolve to an inserted
    /// page, suffixing a key the target defines; `(carried, renamed)`.
    fn carry_dests(
        &mut self,
        carry: &mut SourceDests<'_, '_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<(usize, usize), EditError> {
        let graph = carry.source.graph();
        let mut names: Vec<(Vec<u8>, Object)> = carry
            .resolver
            .iter()
            .filter(|(_, v)| {
                carry
                    .resolver
                    .resolve_destination(graph, v)
                    .is_some_and(|p| carry.inserted.contains(&p))
            })
            .map(|(k, v)| (k.to_vec(), v.clone()))
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        let mut taken: BTreeSet<Vec<u8>> = DestinationResolver::new(&self.graph())
            .iter()
            .map(|(k, _)| k.to_vec())
            .collect();
        let mut entries = Vec::with_capacity(names.len());
        let mut renamed = 0;
        for (key, value) in names {
            let value = self.import_value(carry.source, &value, mapping, scratch)?;
            let final_key = if taken.contains(&key) {
                renamed += 1;
                unique_dest_key(&key, &taken)
            } else {
                key.clone()
            };
            taken.insert(final_key.clone());
            carry.keys.insert(key, final_key.clone());
            entries.push((final_key, value));
        }
        let carried = entries.len();
        pdfcer_pageops::verbs::append_named_destinations(&self.core, entries, scratch)?;
        Ok((carried, renamed))
    }

    /// Write one sibling chain under `parent`, every item closed; returns
    /// the new ids in order.
    fn emit(
        &mut self,
        entries: &[Entry],
        parent: ObjId,
        carry: &SourceDests<'_, '_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Vec<ObjId>, EditError> {
        let mut ids = Vec::with_capacity(entries.len());
        for _ in entries {
            ids.push(ObjId::new(self.alloc_number()?, 0));
        }
        for (i, (entry, id)) in entries.iter().zip(&ids).enumerate() {
            let mut d = Dict::new();
            d.insert(Name::from(b"Title"), entry.title.clone());
            d.insert(Name::from(b"Parent"), Object::Reference(parent));
            for (k, v) in &entry.style {
                d.insert(k.clone(), v.clone());
            }
            if let Some(prev) = i.checked_sub(1).and_then(|p| ids.get(p)) {
                d.insert(Name::from(b"Prev"), Object::Reference(*prev));
            }
            if let Some(next) = ids.get(i + 1) {
                d.insert(Name::from(b"Next"), Object::Reference(*next));
            }
            if let Some(dest) = self.destination(entry, carry, mapping, scratch)? {
                d.insert(Name::from(b"Dest"), dest);
            }
            let kids = self.emit(&entry.children, *id, carry, mapping, scratch)?;
            link_children(&mut d, &kids);
            scratch.insert(*id, Object::Dict(d));
        }
        Ok(ids)
    }

    /// The carried item's `/Dest`: its key when that named destination was
    /// carried, else the explicit array it resolves to with the page
    /// rebound, else `[page /Fit]`.
    fn destination(
        &mut self,
        entry: &Entry,
        carry: &SourceDests<'_, '_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Option<Object>, EditError> {
        let (Some(page), Some(dest)) = (entry.page, entry.dest.as_ref()) else {
            return Ok(None);
        };
        if let Some(key) = dest_key(dest).and_then(|k| carry.keys.get(k)) {
            return Ok(Some(Object::String(key.clone())));
        }
        if let Some(array) = explicit_array(carry, dest)
            && array.first().and_then(Object::as_reference) == Some(page)
        {
            return self
                .import_value(carry.source, &Object::Array(array), mapping, scratch)
                .map(Some);
        }
        let Some(new_page) = mapping.get(&page) else {
            return Ok(None);
        };
        Ok(Some(Object::Array(vec![
            Object::Reference(*new_page),
            Object::Name(Name::from(b"Fit")),
        ])))
    }

    /// The `UnderParent` heading: `title`, aimed at `first_page` with
    /// `/Fit`, closed over `kids`.
    fn heading(
        &mut self,
        title: &str,
        first_page: ObjId,
        kids: &[ObjId],
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<ObjId, EditError> {
        let id = ObjId::new(self.alloc_number()?, 0);
        write_heading(id, title, first_page, kids, scratch);
        Ok(id)
    }
}

/// Whether `source`'s catalog has the entry `key`.
pub(super) fn catalog_has(source: &DocumentView<'_>, key: &[u8]) -> bool {
    source
        .graph()
        .catalog_dict()
        .is_some_and(|c| c.contains_key(key))
}
