//! Carry form-field definitions across a page insert (`Pass 102.1`), and the
//! field-tree helpers `merge_acroform` shares with it.
//!
//! A widget on an inserted page arrives through the page's `/Annots`; its
//! field lives in `/AcroForm /Fields` and does not (ISO 32000-1 §12.7.3.1).
//! This module walks the SOURCE field tree and carries every terminal field
//! whose widgets **all** arrived, under pruned copies of its ancestors so
//! inherited `/FT`, `/Ff`, `/V`, `/DV`, `/DA` and `/Q` (§12.7.3.2) still
//! reach it. A terminal field split across inserted and non-inserted pages
//! is not carried — half a field is refused rather than trimmed, as in
//! `pageops::assemble` — and is counted in `InsertOutcome::fields_split`.

use std::collections::{BTreeMap, BTreeSet};

pub(super) use pdfcer_forms::verbs::insert_fields::{
    Coverage, MAX_FIELD_DEPTH, count_orphans, count_terminals, coverage, has_signature_field,
    is_field_kid, kid_refs, rename_if_taken, reparent_subtree, taken_root_names,
};

use super::{EditError, EditSession};
use crate::graph::ObjectGraph;
use crate::object::{Dict, Name, ObjId, Object};
use crate::view::DocumentView;

/// What [`EditSession::carry_inserted_fields`] did.
#[derive(Debug, Default)]
pub(super) struct FieldCarry {
    /// Terminal fields carried.
    pub(super) carried: usize,
    /// Carried top-level fields renamed on a name collision.
    pub(super) renamed: usize,
    /// Terminal fields with widgets on both inserted and other pages.
    pub(super) split: usize,
    /// Whether the target had no `/AcroForm` and one was created.
    pub(super) created: bool,
    /// Every new object id inside a carried field subtree.
    pub(super) claimed: BTreeSet<ObjId>,
}

impl EditSession {
    /// Carry the source fields whose widgets all arrived with the inserted
    /// pages into this document's `/AcroForm`. Writes into `scratch`;
    /// commits nothing. See the module header for the rule.
    pub(super) fn carry_inserted_fields(
        &mut self,
        source: &DocumentView<'_>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<FieldCarry, EditError> {
        let mut out = FieldCarry::default();
        let Some(src_form) = source
            .graph()
            .catalog_dict()
            .and_then(|c| c.get(b"AcroForm"))
            .map(|o| source.graph().resolve(o))
            .and_then(Object::as_dict)
            .cloned()
        else {
            return Ok(out);
        };
        let roots: Vec<ObjId> = src_form
            .get(b"Fields")
            .map(|o| source.graph().resolve(o))
            .and_then(Object::as_array)
            .map(|f| f.iter().filter_map(Object::as_reference).collect())
            .unwrap_or_default();

        let mut new_roots = Vec::new();
        for root in roots {
            if let Some(new_id) = self.carry_field(source, root, 0, mapping, scratch, &mut out)? {
                new_roots.push(new_id);
            }
        }
        if new_roots.is_empty() {
            return Ok(out);
        }

        let mut taken = taken_root_names(&self.graph());
        for &id in &new_roots {
            if let Some(Object::Dict(field)) = scratch.get_mut(&id) {
                field.remove(b"Parent");
                out.renamed += usize::from(rename_if_taken(field, &mut taken));
            }
            out.claimed.extend(reparent_subtree(id, scratch));
        }
        let sig_flags = if has_signature_field(&out.claimed, scratch) {
            match src_form.get(b"SigFlags").map(|o| source.graph().resolve(o)) {
                Some(Object::Integer(n)) => *n,
                _ => 0,
            }
        } else {
            0
        };
        let refs = new_roots.into_iter().map(Object::Reference).collect();
        out.created = self.splice_acroform(source, &src_form, refs, sig_flags, mapping, scratch)?;
        Ok(out)
    }

    /// Carry one source field: whole when every widget arrived, as a pruned
    /// copy holding only its carried field kids when some did, or not at
    /// all. Returns the staged id.
    fn carry_field(
        &mut self,
        source: &DocumentView<'_>,
        id: ObjId,
        depth: usize,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
        out: &mut FieldCarry,
    ) -> Result<Option<ObjId>, EditError> {
        if depth > MAX_FIELD_DEPTH {
            return Ok(None);
        }
        match coverage(source, id, mapping) {
            Coverage::None => Ok(None),
            Coverage::Full => {
                out.carried += count_terminals(source, id);
                Ok(Some(self.import_object(source, id, mapping, scratch)?))
            }
            Coverage::Partial => {
                let Some(dict) = source.graph().resolved(id).as_dict().cloned() else {
                    return Ok(None);
                };
                let field_kids: Vec<ObjId> = kid_refs(source, &dict)
                    .into_iter()
                    .filter(|k| {
                        source
                            .graph()
                            .resolved(*k)
                            .as_dict()
                            .is_some_and(is_field_kid)
                    })
                    .collect();
                if field_kids.is_empty() {
                    out.split += 1;
                    return Ok(None);
                }
                let mut carried_kids = Vec::new();
                for kid in field_kids {
                    if let Some(new_kid) =
                        self.carry_field(source, kid, depth + 1, mapping, scratch, out)?
                    {
                        carried_kids.push(Object::Reference(new_kid));
                    }
                }
                if carried_kids.is_empty() {
                    return Ok(None);
                }
                self.pruned_copy(source, &dict, carried_kids, mapping, scratch)
                    .map(Some)
            }
        }
    }

    /// A new copy of a non-terminal field holding only `kids`. Not entered
    /// in `mapping`: it is not the source object, and a later import of the
    /// source id must not resolve to this subset.
    fn pruned_copy(
        &mut self,
        source: &DocumentView<'_>,
        dict: &Dict,
        kids: Vec<Object>,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<ObjId, EditError> {
        let mut copy = Dict::new();
        for (key, value) in dict.iter() {
            if matches!(key.as_bytes(), b"Kids" | b"Parent") {
                continue;
            }
            let imported = self.import_value(source, value, mapping, scratch)?;
            copy.insert(key.clone(), imported);
        }
        copy.insert(Name::from(b"Kids"), Object::Array(kids));
        let new_id = ObjId::new(self.alloc_number()?, 0);
        scratch.insert(new_id, Object::Dict(copy));
        Ok(new_id)
    }

    /// Append `new_fields` to this document's `/AcroForm /Fields`, creating
    /// the dictionary when absent, and fold in the source form's
    /// `/NeedAppearances` (OR), `sig_flags` (bitwise OR), `/DR` (target wins
    /// per key) and `/DA` (when absent). Returns whether it created
    /// `/AcroForm`. Table 218/219; §12.7.3.3 for `/DR`.
    pub(super) fn splice_acroform(
        &mut self,
        source: &DocumentView<'_>,
        src_form: &Dict,
        new_fields: Vec<Object>,
        sig_flags: i64,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<bool, EditError> {
        let catalog_id = self.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let Some(mut catalog) = self.core.staged_dict(catalog_id, scratch) else {
            return Err(EditError::NotADictionary {
                id: catalog_id,
                key: "Root",
            });
        };
        let existing = catalog.get(b"AcroForm").cloned();
        let created = existing.is_none();
        let mut form = match &existing {
            Some(obj) => self.deref_dict(Some(obj)).unwrap_or_default(),
            None => Dict::new(),
        };
        let mut fields = form
            .get(b"Fields")
            .map(|o| self.resolve_value(o))
            .and_then(Object::as_array)
            .map(<[Object]>::to_vec)
            .unwrap_or_default();
        fields.extend(new_fields);
        form.insert(Name::from(b"Fields"), Object::Array(fields));
        self.fold_form_keys(source, src_form, sig_flags, &mut form, mapping, scratch)?;
        match existing {
            Some(Object::Reference(form_id)) => {
                scratch.insert(form_id, Object::Dict(form));
            }
            _ => {
                catalog.insert(Name::from(b"AcroForm"), Object::Dict(form));
                scratch.insert(catalog_id, Object::Dict(catalog));
            }
        }
        Ok(created)
    }

    /// The document-level `/AcroForm` keys [`Self::splice_acroform`] folds.
    ///
    /// `/NeedAppearances` and `/SigFlags` are ORed, never overwritten: either
    /// document's "appearances may be stale" or "signature fields exist" is
    /// still true of the union. Carrying `/SigFlags` claims structure only —
    /// a carried signature VALUE is already broken by the renumbering.
    fn fold_form_keys(
        &mut self,
        source: &DocumentView<'_>,
        src_form: &Dict,
        sig_flags: i64,
        form: &mut Dict,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<(), EditError> {
        if matches!(
            src_form
                .get(b"NeedAppearances")
                .map(|o| source.graph().resolve(o)),
            Some(Object::Boolean(true))
        ) {
            form.insert(Name::from(b"NeedAppearances"), Object::Boolean(true));
        }
        if sig_flags != 0 {
            let existing = form
                .get(b"SigFlags")
                .and_then(|o| match self.resolve_value(o) {
                    Object::Integer(n) => Some(*n),
                    _ => None,
                })
                .unwrap_or(0);
            form.insert(
                Name::from(b"SigFlags"),
                Object::Integer(existing | sig_flags),
            );
        }
        if let Some(src_dr) = src_form
            .get(b"DR")
            .map(|o| source.graph().resolve(o))
            .and_then(Object::as_dict)
            .cloned()
        {
            let mut dr = form
                .get(b"DR")
                .and_then(|o| self.deref_dict(Some(o)))
                .unwrap_or_default();
            for (key, value) in src_dr.iter() {
                if !dr.contains_key(key.as_bytes()) {
                    let imported = self.import_value(source, value, mapping, scratch)?;
                    dr.insert(key.clone(), imported);
                }
            }
            form.insert(Name::from(b"DR"), Object::Dict(dr));
        }
        if !form.contains_key(b"DA")
            && let Some(da) = src_form.get(b"DA")
        {
            let da = self.import_value(source, da, mapping, scratch)?;
            form.insert(Name::from(b"DA"), da);
        }
        Ok(())
    }
}
