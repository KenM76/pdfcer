//! Carrying form-field definitions across a page insert or a merge, and the
//! `/AcroForm` fold they share.
//!
//! A widget on an inserted page arrives through the page's `/Annots`; its
//! field lives in `/AcroForm /Fields` and does not (ISO 32000-1 §12.7.3.1).
//! [`carry_inserted_fields`] walks the SOURCE field tree and carries every
//! terminal field whose widgets **all** arrived, under pruned copies of its
//! ancestors so inherited `/FT`, `/Ff`, `/V`, `/DV`, `/DA` and `/Q`
//! (§12.7.3.2) still reach it. A terminal field split across inserted and
//! non-inserted pages is not carried: half a field is refused rather than
//! trimmed, and is counted in [`FieldCarryReport::split`].

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_forms::verbs::insert_fields::{
    Coverage, MAX_FIELD_DEPTH, count_terminals, coverage, has_signature_field, is_field_kid,
    kid_refs, rename_if_taken, reparent_subtree, taken_root_names,
};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::view::DocumentView;

use super::PageEditError;
use super::import::{PageImportHost, alloc_id, import_object, import_value};

/// What [`carry_inserted_fields`] did.
#[derive(Debug, Default)]
pub struct FieldCarryReport {
    /// Terminal fields carried.
    pub carried: usize,
    /// Carried top-level fields renamed on a name collision.
    pub renamed: usize,
    /// Terminal fields with widgets on both inserted and other pages.
    pub split: usize,
    /// Whether the target had no `/AcroForm` and one was created.
    pub created: bool,
    /// Every new object id inside a carried field subtree.
    pub claimed: BTreeSet<ObjId>,
}

/// The `/AcroForm` half of a merge.
#[derive(Debug, Clone, Copy, Default)]
pub struct AcroFormMerge {
    /// Top-level fields that arrived.
    pub merged: usize,
    /// Of those, how many were renamed on a name collision.
    pub renamed: usize,
    /// Whether the target had no `/AcroForm` and one was created.
    pub created: bool,
}

/// Carry the source fields whose widgets all arrived with the inserted pages
/// into the target's `/AcroForm`. Writes into `scratch`; commits nothing.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`],
/// [`PageEditError::NotADictionary`] for an unusable catalog.
pub fn carry_inserted_fields<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<FieldCarryReport, PageEditError> {
    let mut out = FieldCarryReport::default();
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
        if let Some(new_id) = carry_field(host, source, root, 0, mapping, scratch, &mut out)? {
            new_roots.push(new_id);
        }
    }
    if new_roots.is_empty() {
        return Ok(out);
    }

    let mut taken = taken_root_names(host.core());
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
    out.created = splice_acroform(host, source, &src_form, refs, sig_flags, mapping, scratch)?;
    Ok(out)
}

/// Carry one source field: whole when every widget arrived, as a pruned copy
/// holding only its carried field kids when some did, or not at all. Returns
/// the staged id.
fn carry_field<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    id: ObjId,
    depth: usize,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
    out: &mut FieldCarryReport,
) -> Result<Option<ObjId>, PageEditError> {
    if depth > MAX_FIELD_DEPTH {
        return Ok(None);
    }
    match coverage(source, id, mapping) {
        Coverage::None => Ok(None),
        Coverage::Full => {
            out.carried += count_terminals(source, id);
            Ok(Some(import_object(host, source, id, mapping, scratch)?))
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
                    carry_field(host, source, kid, depth + 1, mapping, scratch, out)?
                {
                    carried_kids.push(Object::Reference(new_kid));
                }
            }
            if carried_kids.is_empty() {
                return Ok(None);
            }
            pruned_copy(host, source, &dict, carried_kids, mapping, scratch).map(Some)
        }
    }
}

/// A new copy of a non-terminal field holding only `kids`. Not entered in
/// `mapping`: it is not the source object, and a later import of the source
/// id must not resolve to this subset.
fn pruned_copy<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    dict: &Dict,
    kids: Vec<Object>,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<ObjId, PageEditError> {
    let mut copy = Dict::new();
    for (key, value) in dict.iter() {
        if matches!(key.as_bytes(), b"Kids" | b"Parent") {
            continue;
        }
        let imported = import_value(host, source, value, mapping, scratch)?;
        copy.insert(key.clone(), imported);
    }
    copy.insert(Name::from(b"Kids"), Object::Array(kids));
    let new_id = alloc_id(host)?;
    scratch.insert(new_id, Object::Dict(copy));
    Ok(new_id)
}

/// Append `new_fields` to the target's `/AcroForm /Fields`, creating the
/// dictionary when absent, and fold in the source form's `/NeedAppearances`
/// (OR), `sig_flags` (bitwise OR), `/DR` (target wins per key) and `/DA`
/// (when absent). Returns whether it created `/AcroForm`. Table 218/219;
/// §12.7.3.3 for `/DR`.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`],
/// [`PageEditError::NotADictionary`] for an unusable catalog.
pub fn splice_acroform<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    src_form: &Dict,
    new_fields: Vec<Object>,
    sig_flags: i64,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<bool, PageEditError> {
    let catalog_id = host
        .core()
        .catalog_id()
        .ok_or(PageEditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
    let Some(mut catalog) = host.core().staged_dict(catalog_id, scratch) else {
        return Err(PageEditError::NotADictionary {
            id: catalog_id,
            key: "Root",
        });
    };
    let existing = catalog.get(b"AcroForm").cloned();
    let created = existing.is_none();
    let mut form = match &existing {
        Some(obj) => host.core().deref_dict(Some(obj)).unwrap_or_default(),
        None => Dict::new(),
    };
    let mut fields = form
        .get(b"Fields")
        .map(|o| host.core().resolve(o))
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
        .unwrap_or_default();
    fields.extend(new_fields);
    form.insert(Name::from(b"Fields"), Object::Array(fields));
    fold_form_keys(
        host, source, src_form, sig_flags, &mut form, mapping, scratch,
    )?;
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

/// The document-level `/AcroForm` keys [`splice_acroform`] folds.
///
/// `/NeedAppearances` and `/SigFlags` are ORed, never overwritten: either
/// document's "appearances may be stale" or "signature fields exist" is
/// still true of the union. Carrying `/SigFlags` claims structure only; a
/// carried signature VALUE is already broken by the renumbering.
fn fold_form_keys<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    src_form: &Dict,
    sig_flags: i64,
    form: &mut Dict,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<(), PageEditError> {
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
            .and_then(|o| match host.core().resolve(o) {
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
            .and_then(|o| host.core().deref_dict(Some(o)))
            .unwrap_or_default();
        for (key, value) in src_dr.iter() {
            if !dr.contains_key(key.as_bytes()) {
                let imported = import_value(host, source, value, mapping, scratch)?;
                dr.insert(key.clone(), imported);
            }
        }
        form.insert(Name::from(b"DR"), Object::Dict(dr));
    }
    if !form.contains_key(b"DA")
        && let Some(da) = src_form.get(b"DA")
    {
        let da = import_value(host, source, da, mapping, scratch)?;
        form.insert(Name::from(b"DA"), da);
    }
    Ok(())
}

/// Merge the source's `/AcroForm` field tree into the target's, renaming
/// top-level collisions. Writes into `scratch`; commits nothing.
///
/// # Errors
///
/// As [`splice_acroform`].
pub fn merge_acroform<H: PageImportHost + ?Sized>(
    host: &mut H,
    source: &DocumentView<'_>,
    mapping: &mut BTreeMap<ObjId, ObjId>,
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<AcroFormMerge, PageEditError> {
    let Some(src_form) = source
        .graph()
        .catalog_dict()
        .and_then(|c| {
            c.get(b"AcroForm")
                .map(|o| source.graph().resolve(o).clone())
        })
        .and_then(|o| o.as_dict().cloned())
    else {
        return Ok(AcroFormMerge::default());
    };
    let Some(Object::Array(src_fields)) = src_form
        .get(b"Fields")
        .map(|o| source.graph().resolve(o).clone())
    else {
        return Ok(AcroFormMerge::default());
    };
    // A performance guard, not a correctness one: the `new_field_ids`
    // emptiness check below already declines to touch the catalog. What this
    // saves is building `taken`, which parses the whole target AcroForm.
    if src_fields.is_empty() {
        return Ok(AcroFormMerge::default());
    }

    // Root names already spoken for in the TARGET, read before anything is
    // imported so an arrival cannot collide with another arrival's renamed
    // form. Root names, not full names: see `taken_root_names`.
    let mut taken = taken_root_names(host.core());

    let mut out = AcroFormMerge::default();
    let mut new_field_ids: Vec<Object> = Vec::new();
    for entry in &src_fields {
        let Object::Reference(src_id) = entry else {
            continue;
        };
        let new_id = import_object(host, source, *src_id, mapping, scratch)?;
        let Some(Object::Dict(field)) = scratch.get_mut(&new_id) else {
            continue;
        };
        // §12.7.3.1: the fully qualified name IS the identity, so a duplicate
        // root makes one field of two and filling either fills both. The copy
        // dropped `/Parent`, which is right: it is top level.
        out.renamed += usize::from(rename_if_taken(field, &mut taken));
        field.remove(b"Parent");
        // Every kid's `/Parent`, at every depth, or inheritance of `/FT`,
        // `/Ff`, `/V` and `/DA` (§12.7.3.2) stops at the first level.
        reparent_subtree(new_id, scratch);
        new_field_ids.push(Object::Reference(new_id));
        out.merged += 1;
    }
    if new_field_ids.is_empty() {
        return Ok(out);
    }
    let src_sig = match src_form.get(b"SigFlags") {
        Some(Object::Integer(n)) => *n,
        _ => 0,
    };
    out.created = splice_acroform(
        host,
        source,
        &src_form,
        new_field_ids,
        src_sig,
        mapping,
        scratch,
    )?;
    Ok(out)
}
