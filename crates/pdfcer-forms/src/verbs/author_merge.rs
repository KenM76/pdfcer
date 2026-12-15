//! Merging a new widget into an existing field: promote a merged field, retarget its annotation.

use super::FormEditError;
use super::author_kernel::*;
use crate::forms_author::{self, FieldShape};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::PageSlot;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Attach a widget to an EXISTING field, promoting Shape A to Shape B if
/// it is still merged (decision 020 §3.1.5 — the load-bearing primitive).
///
/// # What a merge is, and why it is not an append
///
/// §12.7.3.2 makes two widgets sharing a fully-qualified name **two views
/// of one field**. That is not a degenerate case to be tolerated — it is
/// how a check box appears on every page of a form, how a reference
/// number repeats in a header, and how a radio group is built. The whole
/// group shares one `/V`, so setting it changes every view at once.
///
/// §12.5.6.19 lets a field and its SOLE widget live in one dictionary
/// (Shape A, "merged"), and Table 220 permits that **only** while there
/// is exactly one widget. So attaching a second is a **split**:
///
/// 1. Allocate a widget object and MOVE the annotation keys onto it
///    ([`crate::forms_author::WIDGET_KEYS_TO_MOVE`]). Field keys — `/FT`,
///    `/T`, `/Ff`, `/V`, `/DV`, `/AA`, `/Opt`, `/MaxLen`, `/Q` — stay,
///    because the field is what owns a name and a value.
/// 2. Remove those keys from the field dictionary.
/// 3. Write `/Kids [widget1 widget2]` on the field, `/Parent` on each.
/// 4. **Retarget the page's `/Annots`.** This is the step that is easy to
///    miss and expensive to miss: the existing `/Annots` entry references
///    the merged dict, which after step 2 is no longer an annotation. Left
///    alone, the page points at a dictionary with no `/Subtype /Widget` —
///    and `dict_is_widget`'s defensive "or it has `/Rect` or `/AP`"
///    fallback would PARTIALLY mask it, giving a document that half-works
///    in pdfcer and misbehaves elsewhere.
/// 5. Add the new widget to its page's `/Annots`.
///
/// A field already in Shape B skips steps 1-4: it has `/Kids` already, so
/// this is a genuine append.
///
/// # Never collapsed back (R102)
///
/// Nothing here ever turns Shape B back into Shape A. `ARCHITECTURE.md`
/// §5.6 — "never normalize" — forbids rewriting two objects for a purely
/// cosmetic tidy-up, and a 2->1 deletion leaving Shape B intact is
/// correct, not a leftover.
///
/// Returns the writes plus the new widget's id.
pub fn merge_widget_into_field(
    core: &mut SessionCore,
    field_id: ObjId,
    shape: FieldShape,
    widget_extra: Dict,
    page_id: ObjId,
    slots: &[PageSlot],
) -> Result<(Vec<ObjectWrite>, ObjId), FormEditError> {
    let mut writes = Vec::new();
    let new_widget_id = ObjId::new(
        core.alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?,
        0,
    );
    // Whether the promotion's page write already carried the new widget's
    // `/Annots` entry, so it is not appended a second time below.
    let mut appended_here = false;

    let Some(Object::Dict(field_dict)) = core.value(field_id) else {
        return Err(FormEditError::NotADictionary {
            id: field_id,
            key: "Kids",
        });
    };
    let field_dict = field_dict.clone();
    let mut updated_field = field_dict.clone();

    let new_widget = merge_widget_dict(widget_extra, field_id);

    let mut kids: Vec<Object> = match shape {
        FieldShape::MergedSingleWidget => {
            let (promotion, promoted_id, appended) = promote_merged_field(
                core,
                field_id,
                &field_dict,
                &mut updated_field,
                slots,
                Some((page_id, new_widget_id)),
            )?;
            writes.extend(promotion);
            appended_here = appended;
            vec![Object::Reference(promoted_id)]
        }
        FieldShape::KidsWidgets { .. } => field_dict
            .get(b"Kids")
            .map(|o| core.resolve(o).clone())
            .and_then(|o| o.as_array().map(<[Object]>::to_vec))
            .unwrap_or_default(),
    };

    kids.push(Object::Reference(new_widget_id));
    updated_field.insert(Name::from(b"Kids"), Object::Array(kids));

    writes.push(ObjectWrite {
        id: new_widget_id,
        before: None,
        after: Some(Object::Dict(new_widget)),
    });
    writes.push(ObjectWrite {
        id: field_id,
        before: core.state.get(&field_id).cloned(),
        after: Some(Object::Dict(updated_field)),
    });
    if !appended_here {
        writes.extend(annots_writes(core, page_id, new_widget_id, slots)?);
    }
    Ok((writes, new_widget_id))
}

/// The widget half of a merged field: the caller's keys plus the wiring that makes it a kid.
fn merge_widget_dict(widget_extra: Dict, field_id: ObjId) -> Dict {
    // Build the new widget: the caller's keys (rect, appearance, /MK, /P)
    // plus the wiring that makes it a kid of this field.
    let mut new_widget = widget_extra;
    new_widget.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    new_widget.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
    new_widget.insert(Name::from(b"Parent"), Object::Reference(field_id));
    // STRIP EVERY FIELD KEY. The callers hand this path a dictionary they
    // built to be a MERGED field+widget (§12.5.6.19); it is about to be
    // only the widget half, and the field half already exists.
    //
    // `/T`, `/FT` and `/Kids` are the load-bearing three (R101): the
    // reader classifies a `/Kids` entry as a child FIELD when it carries
    // any of them, so a widget written with a `/T` would not be a second
    // view of this field — it would be a second field underneath it,
    // silently, with the FQN `Ref.Ref`.
    //
    // The rest matter to the operator rather than to the parser. `/Opt`
    // is the one that surfaced the list: a choice field's options belong
    // to the FIELD, and a copy on each widget means two `add-choice-field`
    // calls under one name leave two disagreeing option lists in one
    // document with no rule for which wins.
    for key in forms_author::FIELD_ONLY_KEYS {
        new_widget.remove(key);
    }
    new_widget
}

/// THE PROMOTION of a Shape A field (one dict that is field and widget,
/// §12.7.3.1) to Shape B: the widget keys move to a new object that
/// replaces the field in its page's `/Annots`, in place. `append` folds a
/// further `/Annots` entry into the same page write when it lands on that
/// page; returns the writes, the promoted widget's id, and whether it did.
pub fn promote_merged_field(
    core: &mut SessionCore,
    field_id: ObjId,
    field_dict: &Dict,
    updated_field: &mut Dict,
    slots: &[PageSlot],
    append: Option<(ObjId, ObjId)>,
) -> Result<(Vec<ObjectWrite>, ObjId, bool), FormEditError> {
    let mut writes = Vec::new();
    let mut appended = false;
    let promoted_id = ObjId::new(
        core.alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?,
        0,
    );
    let mut promoted = Dict::new();
    promoted.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    promoted.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
    promoted.insert(Name::from(b"Parent"), Object::Reference(field_id));
    for key in forms_author::WIDGET_KEYS_TO_MOVE {
        if let Some(v) = field_dict.get(key) {
            promoted.insert(Name::from(*key), v.clone());
        }
        updated_field.remove(key);
    }
    // `/Type /Annot` goes too. It is not in the move list because
    // the new widget gets a FRESH one written rather than a moved
    // one (so a document that omitted it does not have the
    // omission propagated) — but leaving it on the field dict
    // would label a dictionary that is no longer an annotation as
    // one, which is exactly the confusion `dict_is_widget`'s
    // defensive fallback then has to guess its way out of.
    updated_field.remove(b"Type");
    writes.push(ObjectWrite {
        id: promoted_id,
        before: None,
        after: Some(Object::Dict(promoted)),
    });

    // STEP 4 — retarget every page that referenced the field
    // dict as an annotation. `/P` names the page it was on; when
    // the dict had no `/P`, every page is checked, because an
    // `/Annots` entry with no back-reference is still an entry.
    let old_page = field_dict.get(b"P").and_then(Object::as_reference);
    let candidates: Vec<ObjId> = match old_page {
        Some(p) => vec![p],
        None => slots.iter().map(|sl| sl.id).collect(),
    };
    for page in candidates {
        // THE RETARGET AND THE APPEND ARE ONE WRITE when they
        // land on the same page — and they usually do, because
        // the common merge puts the second widget on the page the
        // first is already on.
        //
        // Two separate whole-dictionary writes to one page in one
        // command do not compose: each is computed from the
        // pre-command state, so applying both leaves only the
        // last. That is not hypothetical — it is precisely the
        // defect the R85 preview-equals-saved oracle caught in
        // `flatten_fields`, where three page writes in one command
        // meant every flattened form lost its visible values. Here
        // it showed as `/Annots [<field> <new widget>]`: the
        // append had silently replaced the retarget, so the page
        // still pointed at a dictionary that was no longer an
        // annotation.
        let also_append = append.and_then(|(p, id)| (p == page).then_some(id));
        writes.extend(retarget_annot(
            core,
            page,
            field_id,
            promoted_id,
            also_append,
        )?);
        appended |= also_append.is_some();
    }
    Ok((writes, promoted_id, appended))
}

/// Replace one `/Annots` entry with another and — optionally, in the
/// SAME write — append a further one.
///
/// Used by the Shape A→B promotion to point the page at the widget that
/// took over the field dictionary's annotation role.
///
/// # Two reasons the shape is what it is
///
/// **A replace, not a remove-plus-append.** `/Annots` order is paint
/// order, and (absent `/Tabs`) tab order — so removing the old entry and
/// pushing a new one would silently move the field to the end of both.
/// The operator asked to add a second view of a field, not to reorder the
/// page.
///
/// **The append is folded in rather than left to a second call.** Two
/// whole-dictionary writes to one page dict in one command do not
/// compose: both are computed from the pre-command state, so applying
/// them leaves only the last. This is the same failure the R85 oracle
/// caught in `flatten_fields`, and it showed here as a page whose
/// `/Annots` still named the field dictionary that had just stopped being
/// an annotation.
pub fn retarget_annot(
    core: &mut SessionCore,
    page_id: ObjId,
    from: ObjId,
    to: ObjId,
    append: Option<ObjId>,
) -> Result<Vec<ObjectWrite>, FormEditError> {
    let Some(Object::Dict(page)) = core.value(page_id) else {
        return Ok(Vec::new());
    };
    let page = page.clone();
    let swap = |entries: &[Object]| -> (Vec<Object>, bool) {
        let mut hit = false;
        let mut out: Vec<Object> = entries
            .iter()
            .map(|o| {
                if o.as_reference() == Some(from) {
                    hit = true;
                    Object::Reference(to)
                } else {
                    o.clone()
                }
            })
            .collect();
        if let Some(extra) = append {
            out.push(Object::Reference(extra));
            hit = true;
        }
        (out, hit)
    };
    match page.get(b"Annots").cloned() {
        Some(Object::Array(entries)) => {
            let (kept, hit) = swap(&entries);
            if !hit {
                return Ok(Vec::new());
            }
            let mut updated = page;
            updated.insert(Name::from(b"Annots"), Object::Array(kept));
            Ok(vec![ObjectWrite {
                id: page_id,
                before: core.state.get(&page_id).cloned(),
                after: Some(Object::Dict(updated)),
            }])
        }
        Some(Object::Reference(arr_id)) => {
            let entries = core
                .value(arr_id)
                .and_then(Object::as_array)
                .map(<[Object]>::to_vec)
                .unwrap_or_default();
            let (kept, hit) = swap(&entries);
            if !hit {
                return Ok(Vec::new());
            }
            Ok(vec![ObjectWrite {
                id: arr_id,
                before: core.state.get(&arr_id).cloned(),
                after: Some(Object::Array(kept)),
            }])
        }
        _ => Ok(Vec::new()),
    }
}
