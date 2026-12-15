//! The field-authoring kernel: preflight, merge/promote/retarget and
//! placement of a new field, the `/DR` font plumbing and the `/DA` a creation
//! verb writes (ISO 32000-2 §12.7.4.3). Shared by every `add_*_field` body.

use super::author_spec::*;
use super::button_look::std14_resource_key;
use super::{
    FieldRefusal, FormEditError, acroform_write, acroform_write_parts, appearance::resolve_dr_fonts,
};
use crate::annot_author;
use crate::forms;
use crate::forms_author::{self, FieldShape};
use pdfcer_annot::style::{BorderSpec, Visibility};
use pdfcer_fonts::fontdata::Std14;
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_fonts::vartext::{FontResource, TextColor};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot, page_slots};
use pdfcer_session::session::encryption_forbids;

use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// The guard sequence EVERY field-authoring verb runs before it writes
/// anything, returning the resolved page object and the page slots.
///
/// # Why this is shared rather than copied per field type
///
/// Eight refusals in a fixed order, and the order is load-bearing: the
/// cheap structural checks come first so a malformed request never
/// reaches the parser, and `check_certification` comes before anything
/// that inspects the form so a certified document is refused for being
/// certified rather than for whatever the form happens to contain.
///
/// Three copies of that sequence — one per field type — is how the third
/// one ends up missing a guard that the first two have. There would be no
/// test failure: the field would be created, would parse, and would be
/// refused by nothing. Keeping it in one place makes "check boxes forgot
/// the encryption guard" unrepresentable rather than merely unlikely.
///
/// `want` is the type being created. **Any** existing field with the
/// requested fully-qualified name is refused — see below.
///
/// # Same-name is REFUSED, and the resolver is owed
///
/// §12.7.3.2 makes two widgets sharing a `/T` two views of ONE field, and
/// that is a real feature — it is how a check box appears on every page
/// of a multi-page form, and it is the mechanism a radio group is built
/// from. pdfcer cannot do it: performing the merge needs a write-side
/// resolver that answers *what does this name currently name?* and
/// promotes a merged single-widget field into a field-with-`/Kids`.
///
/// Without that resolver the only alternative to refusing is appending a
/// second top-level field with the same name, which emits a document
/// whose two fields have the same identity and no disambiguator. That is
/// not a deferred refactor — it is corrupt output, and it is unrecoverable
/// in a way a refusal is not: a missing capability can be added later and
/// the operator loses nothing, whereas a duplicate-named pair cannot be
/// resolved after the fact because nothing records which one was meant.
///
/// So this refuses, by name, and the merge is owed. Both refusals live
/// here rather than in the three callers for the reason given above.
///
/// # Errors
///
/// In evaluation order: [`FieldRefusal::FieldNameEmpty`],
/// [`FieldRefusal::FieldRectDegenerate`], [`FormEditError::DocumentEncrypted`],
/// a certification refusal, [`FieldRefusal::FieldAuthoringRefusedXfa`],
/// a [`crate::forms_author::FormAuthorError`] collision refusal,
/// [`FormEditError::PageOutOfRange`],
/// and [`FormEditError::ObjectCreationWouldExposeHiddenObjects`].
pub fn field_authoring_preflight(
    core: &mut SessionCore,
    name: &str,
    rect: page_tree::Rect,
    page_index: usize,
    want: forms::FieldType,
    want_button: Option<forms::ButtonKind>,
    tooltip: &TooltipChoice,
) -> Result<
    (
        ObjId,
        Vec<PageSlot>,
        forms_author::FieldPath,
        FieldAuthorDisclosures,
    ),
    FormEditError,
> {
    if name.trim().is_empty() {
        return Err(FieldRefusal::FieldNameEmpty.into());
    }
    // R105, and FIRST among the content checks: an undecided
    // accessibility name is refused before pdfcer spends any effort on a
    // field it is not going to create.
    if *tooltip == TooltipChoice::Undecided {
        return Err(FormEditError::Authoring(
            FieldRefusal::TooltipDecisionRequired {
                name: name.to_owned(),
            },
        ));
    }
    let (w, h) = (rect.urx - rect.llx, rect.ury - rect.lly);
    if w <= 0.0 || h <= 0.0 {
        return Err(FormEditError::Authoring(
            FieldRefusal::FieldRectDegenerate { w, h },
        ));
    }
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(FormEditError::DocumentEncrypted);
    }
    super::check_certification(core)?;

    // XFA and same-name checks both read the CURRENT form, so they see
    // fields added earlier in this session, not just those in the file.
    let form = forms::parse_acroform(core);
    if let Some(f) = &form
        && f.xfa.is_present()
    {
        return Err(FormEditError::Authoring(
            FieldRefusal::FieldAuthoringRefusedXfa {
                name: "/AcroForm /XFA".to_owned(),
            },
        ));
    }
    // THE RESOLVER (R100). Every authoring write learns what its name
    // currently denotes here and nowhere else, so the collision branch
    // exists once and cannot drift between the verbs that use it.
    let path = forms_author::resolve_field_path(core, name)?;
    match &path {
        // A grouping node cannot become a field: Table 220 gives a
        // non-terminal no type of its own, and it is the container the
        // fields beneath it hang from.
        forms_author::FieldPath::Grouping { .. } => {
            return Err(forms_author::FormAuthorError::NameIsGroupingNode {
                fqn: name.to_owned(),
            }
            .into());
        }
        // A terminal of a DIFFERENT type. Not merged, because
        // §12.7.3.2 makes same-FQN nodes representations of ONE field,
        // and one field has one type — one `/V` cannot simultaneously be
        // a text string and a button on-state.
        forms_author::FieldPath::Terminal { ft, kind, .. }
            if !types_merge(*ft, *kind, want, want_button) =>
        {
            return Err(forms_author::FormAuthorError::FieldTypeCollision {
                fqn: name.to_owned(),
                existing: type_token(*ft, *kind),
                requested: type_token(Some(want), want_button),
            }
            .into());
        }
        // Vacant (create) or a same-type terminal (merge). Both proceed.
        _ => {}
    }

    let slots = page_slots(core)?;
    let page_id = slots
        .get(page_index)
        .ok_or(FormEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(FormEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }

    let disclosures = FieldAuthorDisclosures {
        tooltip_declined: *tooltip == TooltipChoice::Declined,
        tagged_document: document_is_tagged(core),
        structure_tab_order: page_uses_structure_tab_order(core, page_id),
        has_no_options: false,
        group_flags_ignored: false,
        // Set by the CALLER, not the preflight: `--defaults-from` is
        // applied to the spec before the spec reaches this point, so the
        // preflight cannot see whether a template contributed anything.
        defaults_type_mismatch: false,
        defaults_on_state_ambiguous: false,
        // Set by `add_push_button`, which is the only caller that can
        // know: the preflight is shared by all five creation verbs and
        // sees a `FieldType`, not a spec.
        push_button_inert: false,
        push_button_no_caption: false,
    };
    Ok((page_id, slots, path, disclosures))
}

/// Whether the document carries `/StructTreeRoot` (§14.7, Tagged PDF).
///
/// Field creation discloses this because pdfcer has no structure-tree
/// writer, so a field it adds to a tagged document is **not** in that
/// document's tag tree. Decision 020 §3.5.3 ships the disclosure rather
/// than a partial writer: a half-written tag tree claims a completeness
/// the document does not have, which is worse than an honestly absent
/// one. The same R73 posture redaction already takes.
pub fn document_is_tagged(core: &SessionCore) -> bool {
    core.catalog_dict()
        .is_some_and(|c| c.contains_key(b"StructTreeRoot"))
}

/// Whether a page declares `/Tabs /S` — structure tab order (Table 30).
///
/// # Why this is worth its own check
///
/// §14.7 derives structure tab order from the TAG TREE. A pdfcer-authored
/// field is untagged, so on such a page it has no tab position **at
/// all** — not "last", *undefined* — and viewers are free to differ.
/// That is a functional defect in the form rather than only an
/// accessibility gap, so it is disclosed separately from
/// [`document_is_tagged`].
///
/// # `/Tabs` is NOT inheritable, and this walks ancestors anyway
///
/// This comment previously read *"`/Tabs` is inheritable through the page
/// tree (Table 30)"*. **That is false.** ISO 32000 Table 30's preamble:
/// *"Attributes that are **not** explicitly identified in the table as
/// inheritable **shall not** be inherited"* — and an exhaustive search of
/// that table for the `(…; inheritable)` marker yields **exactly four**:
/// `Resources`, `MediaBox`, `CropBox`, `Rotate`. `/Tabs` is not among
/// them, so per the standard a page with no `/Tabs` of its own **names no
/// tab order at all**, whatever its ancestors say.
///
/// Reported by the `pdfcer-gui` session (2026-08-14), sourced from
/// `PDF_Spec/iso32000/iso32000__s__7.7.3.md` and verified here against the
/// same section. **Their own request two hours earlier asserted the same
/// wrong thing**, having taken it from this comment — which is precisely
/// the cost of a false sentence in a doc comment: it propagates outward as
/// a fact about the format.
///
/// # Why the walk is KEPT despite that
///
/// It is now a **deliberately conservative** check, not an application of
/// inheritance, and the distinction changes what it claims rather than
/// what it does.
///
/// This feeds one disclosure — [`FieldAuthorDisclosures::structure_tab_order`]
/// — whose purpose is to warn that a pdfcer-authored field may have no tab
/// position. Walking ancestors over-warns on pages the standard says carry
/// no `/Tabs`; it never under-warns. **A viewer that inherits anyway would
/// use the ancestor's `/S`**, and the failure this disclosure guards
/// against is silent, so erring toward warning is the right direction.
///
/// **It must not become a `/Tabs` READER on that basis.** A reader that
/// reported an ancestor's mode as the page's mode would be asserting the
/// false thing this comment used to say. If one is built, it owes three
/// distinct answers — absent / on this page / on an ancestor — and the
/// third is disclosed, never applied.
pub fn page_uses_structure_tab_order(core: &SessionCore, page_id: ObjId) -> bool {
    let graph = core;
    let mut current = Some(page_id);
    for _ in 0..page_tree::MAX_TREE_DEPTH {
        let Some(id) = current else { return false };
        let Some(d) = graph.resolved(id).as_dict() else {
            return false;
        };
        if let Some(tabs) = d
            .get(b"Tabs")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_name)
        {
            return tabs.as_bytes() == b"S";
        }
        current = d.get(b"Parent").and_then(Object::as_reference);
    }
    false
}

/// Whether an existing field's type accepts a merge from a requested one.
///
/// `/FT` alone does not decide it for buttons: a check box and a radio
/// group are both `/FT /Btn`, and merging one into the other would give a
/// single field widgets that disagree about what they are — a check box
/// toggles independently, a radio member is mutually exclusive with its
/// siblings, and one `/V` cannot mean both.
///
/// A field with NO resolvable `/FT` never accepts a merge. That is
/// malformed input, and attaching a widget to it would make pdfcer a
/// second author of a field it cannot classify.
pub fn types_merge(
    existing_ft: Option<forms::FieldType>,
    existing_kind: Option<forms::ButtonKind>,
    want: forms::FieldType,
    want_kind: Option<forms::ButtonKind>,
) -> bool {
    if existing_ft != Some(want) {
        return false;
    }
    if want == forms::FieldType::Button {
        return existing_kind == want_kind;
    }
    true
}

/// A short operator-facing token for a field type, distinguishing the
/// three button kinds — because "a button field already exists" would not
/// tell an operator why their radio button collided with a check box.
pub fn type_token(ft: Option<forms::FieldType>, kind: Option<forms::ButtonKind>) -> &'static str {
    match ft {
        Some(forms::FieldType::Button) => match kind {
            Some(forms::ButtonKind::Radio) => "radio button",
            Some(forms::ButtonKind::Push) => "push button",
            _ => "check box",
        },
        Some(forms::FieldType::Choice) => "choice",
        Some(forms::FieldType::Signature) => "signature",
        Some(forms::FieldType::Text) => "text",
        None => "untyped",
    }
}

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

/// Build everything a new terminal field needs to HANG somewhere: the
/// intermediate grouping nodes a dotted path requires, the `/Kids` links
/// down to the field, and the `/AcroForm /Fields` registration of
/// whichever node is the root (§3.1.4).
///
/// # Why this is one function and not "create parents, then register"
///
/// The first draft split it, and the split was wrong in a way worth
/// recording: the registration step read the parent back with
/// `value(core, parent_id)` to append to its `/Kids`, and a parent this
/// same call had just created is NOT there to read — its `ObjectWrite` is
/// still pending in the command being assembled, and `self.value` sees
/// committed state. Creating `Personal.Address.Zip` on a formless page
/// therefore failed with *"object 6 0 is not a dictionary, so /Kids
/// cannot be set on it"*.
///
/// So the chain is wired at BUILD time instead: each created node is
/// emitted with its `/Kids` already pointing at the next one down, and
/// the only dictionary read back is one that genuinely pre-existed.
///
/// # What comes back
///
/// The writes, the parent the terminal hangs from (`None` ⇒ it is itself
/// a `/Fields` root), and the terminal's OWN partial name — the LAST path
/// segment, never the dotted string. §12.7.3.2 composes the FQN from the
/// ancestors' `/T`s, so writing `Personal.Address.Zip` as a `/T` under
/// `Address` would yield `Personal.Address.Personal.Address.Zip`.
///
/// # The registration rule
///
/// §12.7.3.1 makes `/Fields` the ROOT list. A node that has a `/Parent`
/// must NOT also appear there: the walk would reach it twice and give it
/// two fully-qualified names. So exactly one node is registered — the
/// topmost one this call created — and nothing is registered at all when
/// the path hangs off an existing node, because that node's own root is
/// already listed.
pub fn place_new_field(
    core: &mut SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
    field_id: ObjId,
) -> Result<(Vec<ObjectWrite>, Option<ObjId>, String), FormEditError> {
    place_new_field_needing(core, deepest, remaining, field_id, None)
}

/// [`place_new_field`], also adding `needs` to `/AcroForm /DR
/// /Font` in the same single `/AcroForm` write, for a `/DA` naming it.
pub fn place_new_field_needing(
    core: &mut SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
    field_id: ObjId,
    needs: Option<pdfcer_fonts::fontdata::Std14>,
) -> Result<(Vec<ObjectWrite>, Option<ObjId>, String), FormEditError> {
    let (mut writes, parent, partial, register) =
        place_new_field_deferred(core, deepest, remaining, field_id)?;
    if let Some(root) = register {
        let also: Vec<_> = needs.into_iter().collect();
        let dr_fonts = dr_font_objects(core, &also)?;
        let (af, held) = acroform_register_write(core, root, &dr_fonts)?;
        writes.push(af);
        writes.extend(held);
    } else if let Some(face) = needs {
        writes.extend(acroform_ensure_font_write(core, face)?.unwrap_or_default());
    }
    Ok((writes, parent, partial))
}

/// [`place_new_field`] without the `/AcroForm` write.
///
/// # Why the split exists
///
/// The registration is a whole-dictionary write to the `/AcroForm` (or to
/// the catalog holding it inline), and **two whole-dictionary writes to
/// one object inside one command do not compose** -- each is computed from
/// the pre-command state, so the second silently discards the first.
///
/// Every `add_*_field` verb touches the `/AcroForm` exactly once, so the
/// wrapper above is right for them. [`paste_field`] touches it four
/// ways at once -- `/Fields`, the carried `/DR` font, `/CO` and
/// `/SigFlags` -- so it needs the root handed back and does its own single
/// patch.
///
/// The fourth return value is the node to register, or `None` when the
/// path hangs off something already rooted.
pub fn place_new_field_deferred(
    core: &mut SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
    field_id: ObjId,
) -> Result<FieldPlacement, FormEditError> {
    let mut writes = Vec::new();
    let Some((terminal, groups)) = remaining.split_last() else {
        return Err(FieldRefusal::FieldNameEmpty.into());
    };

    // THE PATH MUST NOT DESCEND THROUGH AN EXISTING TERMINAL FIELD
    // (`Pass 174.8`).
    //
    // `resolve_field_path` returns `Vacant { deepest, remaining }` for
    // BOTH "nothing below this group exists yet" and "the path wants to
    // descend through a terminal", and its own comment says the caller
    // "can refuse or create beneath it as its own rules require".
    // **No caller refused**, so `add-text-field --name "Text.2"` against
    // an existing terminal `Text` appended a `/Kids` to it, which by
    // §12.7.3.1 makes `Text` non-terminal — and Table 220 gives a
    // non-terminal no type of its own, so its `/FT`, its `/V` and its
    // widget stopped belonging to any field. Measured on the shell's own
    // four-command reproduction: a filled-in field gone from the listing,
    // its box still drawn on the page and belonging to nothing
    // addressable, and the command reporting success with `changed=4`.
    //
    // NOT "the value is deleted" -- see `FieldPathCrossesTerminal`'s own
    // docs for the object graph. The `/V` survives in the bytes; what it
    // stops being is a FIELD's. The distinction matters to anyone
    // diagnosing it, because an orphaned-widget census reports nothing.
    //
    // The test is "has no field kids", not a heuristic about `/FT` or
    // `/V`, because that IS §12.7.3.1's definition of terminal: *"a field
    // that does not have kids that are fields"*. An empty grouping node
    // is a terminal by the standard's own words, so refusing there is
    // correct rather than conservative — and nothing in pdfcer authors one.
    //
    // Placed HERE, in the single deferred choke point, rather than in each
    // `add_*_field`: all three authoring verbs and `paste_field` reach it,
    // and the sibling guard this mirrors (`NameIsGroupingNode`) is spread
    // across five call sites and had to be written five times.
    //
    // `fqn` IS REBUILT FROM THE TERMINAL'S OWN NAME PLUS THE TAIL, NOT
    // TAKEN FROM `remaining`. `remaining` is only the UNMATCHED tail — for
    // `Text.2` over an existing `Text` it is just `["2"]`, and the first
    // draft of this guard duly told the operator *"cannot create `2`"*,
    // which is not a name they typed and not one they could search for.
    // A refusal that renames the request is a refusal the operator has to
    // decode before they can act on it.
    if let Some(existing) = deepest.filter(|id| forms_author::child_field_count(core, *id) == 0) {
        let terminal = forms_author::fully_qualified_name(core, existing)
            .unwrap_or_else(|| "<unnamed>".to_owned());
        let mut fqn = terminal.clone();
        fqn.push('.');
        fqn.push_str(&remaining.join("."));
        return Err(
            forms_author::FormAuthorError::FieldPathCrossesTerminal { fqn, terminal }.into(),
        );
    }

    // Allocate every grouping node first, so each can name the next.
    let mut group_ids = Vec::with_capacity(groups.len());
    for _ in groups {
        group_ids.push(ObjId::new(
            core.alloc_number()
                .ok_or(FormEditError::ObjectNumbersExhausted)?,
            0,
        ));
    }

    for (i, segment) in groups.iter().enumerate() {
        let Some(id) = group_ids.get(i).copied() else {
            continue;
        };
        let mut d = Dict::new();
        d.insert(
            Name::from(b"T"),
            Object::String(encode_text_string(segment)),
        );
        // NO `/FT`: Table 220 — a non-terminal field has no type of its
        // own. Writing one would make every terminal beneath it inherit a
        // type the operator never asked these siblings to share.
        let child = group_ids.get(i + 1).copied().unwrap_or(field_id);
        d.insert(
            Name::from(b"Kids"),
            Object::Array(vec![Object::Reference(child)]),
        );
        // The first group's parent is whatever already existed; the rest
        // chain to the group above them.
        let parent = if i == 0 {
            deepest
        } else {
            group_ids.get(i - 1).copied()
        };
        if let Some(p) = parent {
            d.insert(Name::from(b"Parent"), Object::Reference(p));
        }
        writes.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(d)),
        });
    }

    // The node the terminal hangs from: the last group created, or the
    // pre-existing `deepest` when the path needed no new groups.
    let field_parent = group_ids.last().copied().or(deepest);

    // The topmost node this call introduced — the one that needs a home.
    let root_of_new_chain = group_ids.first().copied().unwrap_or(field_id);

    match deepest {
        // Hanging off something that already exists: append to ITS
        // `/Kids`. That object is committed, so reading it back is safe.
        Some(existing) => {
            let Some(Object::Dict(pd)) = core.value(existing) else {
                return Err(FormEditError::NotADictionary {
                    id: existing,
                    key: "Kids",
                });
            };
            let mut updated = pd.clone();
            let mut kids: Vec<Object> = pd
                .get(b"Kids")
                .map(|o| core.resolve(o).clone())
                .and_then(|o| o.as_array().map(<[Object]>::to_vec))
                .unwrap_or_default();
            kids.push(Object::Reference(root_of_new_chain));
            updated.insert(Name::from(b"Kids"), Object::Array(kids));
            let before = core.state.get(&existing).cloned();
            writes.push(ObjectWrite {
                id: existing,
                before,
                after: Some(Object::Dict(updated)),
            });
        }
        // Nothing on the path existed: the chain's top is a new root,
        // which the CALLER registers -- see this function's doc comment.
        None => {
            return Ok((
                writes,
                field_parent,
                terminal.clone(),
                Some(root_of_new_chain),
            ));
        }
    }

    Ok((writes, field_parent, terminal.clone(), None))
}

/// The `/Rect`, `/P`, `/T`, `/F` and `/TU` entries every authored widget
/// carries, as a merged field+widget dictionary (§12.5.6.19).
///
/// `/F 4` is §12.5.3 Table 165 bit 3 (Print). Without it the field is on
/// screen and absent from paper, which is not what an operator placing a
/// form field means — and is a difference they would not see until
/// printing.
pub fn widget_base_dict(
    name: &str,
    rect: page_tree::Rect,
    page_id: ObjId,
    tooltip: &TooltipChoice,
    border: BorderSpec,
    dash: Option<&annot_author::BorderDash>,
    visibility: Visibility,
) -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    d.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
    d.insert(Name::from(b"T"), Object::String(encode_text_string(name)));
    d.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(rect.llx),
            Object::Real(rect.lly),
            Object::Real(rect.urx),
            Object::Real(rect.ury),
        ]),
    );
    d.insert(Name::from(b"P"), Object::Reference(page_id));
    // `/F` and `/BS` are parameters rather than the hard-coded defaults
    // they used to be.
    //
    // # Why they moved HERE rather than into each field type
    //
    // Border style and visibility are properties of a WIDGET
    // ANNOTATION (§12.5.3 Table 165, §12.5.4 Table 166), not of a field.
    // A check box has a border for exactly the same reason a text field
    // does. They landed on `NewTextField` alone first, which made a
    // capability arbitrary by field type — an operator could give a text
    // field a dashed border and not a check box, for no reason either
    // could see.
    //
    // Putting them in the shared base means the four field types cannot
    // drift apart on this, which is R171's shape: one rule, one place.
    // Password and comb correctly stay on `NewTextField` — those really
    // are text-only, being `/Ff` bits on a `/Tx` field.
    d.insert(Name::from(b"F"), Object::Integer(visibility.flags()));
    d.insert(Name::from(b"BS"), Object::Dict(border_dict(border, dash)));
    // `/TU` only when the operator SUPPLIED one. A declined tooltip
    // writes nothing and is reported instead (R105) — an empty `/TU`
    // would be worse than none, because a screen reader would announce
    // an empty accessibility name rather than falling back to `/T`.
    if let Some(tu) = tooltip.text() {
        d.insert(Name::from(b"TU"), Object::String(encode_text_string(tu)));
    }
    d
}

/// Read the facts about an existing radio group that a new member has to
/// be checked against.
///
/// Read through [`forms::parse_acroform`] rather than off the raw dict so
/// that inherited flags and `/Kids` widgets are resolved the same way
/// every other consumer resolves them — a second, private reading of the
/// same graph is how two parts of a program come to disagree about what a
/// document says.
pub fn radio_group_state(
    core: &SessionCore,
    field_id: ObjId,
    fqn: &str,
) -> Result<RadioGroupState, FormEditError> {
    let form = forms::parse_acroform(core).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let field = form
        .fields
        .iter()
        .find(|f| f.id == field_id)
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?;
    Ok(RadioGroupState {
        // `radios_in_unison()` is the TYPE-GATED predicate: `/Ff` bit 26
        // is `RichText` on a text field and only means unison on a radio,
        // so the raw bit is never tested directly.
        in_unison: field.radios_in_unison(),
        no_toggle_to_off: field.flags.has(forms::FieldFlags::NO_TOGGLE_TO_OFF),
        // A button field carrying `/Opt` is using Table 227's positional
        // form: its `/AP /N` keys are indices into that array.
        positional_opt: !field.options.is_empty(),
        on_states: field
            .widgets
            .iter()
            .flat_map(|w| w.on_states.iter().cloned())
            .collect(),
    })
}

/// Register `field_id` in the catalog's `/AcroForm` `/Fields`, creating
/// the `/AcroForm` dictionary (with `/DR` and `/DA`) when the document
/// has none.
///
/// # Why `/DR` matters and is not optional
///
/// §12.7.3.3: a variable-text field's `/DA` names a font (`/Helv` here)
/// that must be resolvable in the AcroForm's `/DR` `/Font`. Writing the
/// `/DA` without the matching `/DR` entry produces a field whose
/// appearance pdfcer can regenerate (its `/AP` carries its own resources)
/// but which another viewer re-generating from `/DA` cannot resolve —
/// a document that works here and not elsewhere.
// `&self`, not `&mut self`. It allocates no object number and stages no
// bytes — it only reads the catalog and returns a write for the caller to
// commit. That is what lets `adopt_preview` share `adopt_plan` with
// `adopt_widget` outright instead of duplicating sixty lines of guards,
// which is the cost `pdfcer-gui` asked about when requesting the preview.
/// An [`ObjectWrite`] adding `font` to `/AcroForm` `/DR` `/Font`, or
/// `None` when it is already there and nothing needs writing.
///
/// # Why `edit_field` needs this and field AUTHORING did not
///
/// Authoring goes through [`acroform_register_write`], which already
/// touches the `/AcroForm` to append `/Fields` and calls
/// [`ensure_default_resources`] on the way past. `edit_field` does
/// not touch the `/AcroForm` at all — it edits one field dictionary — so
/// a `/DA` naming a face nobody had authored would resolve to nothing.
///
/// Returns `None` for "already present" rather than an empty write, so
/// setting `/DA` twice does not put the `/AcroForm` in the dirty set the
/// second time. The incremental save is a diff against the base
/// (`ARCHITECTURE.md` §11.1), and an object rewritten to its own bytes
/// still lands in the saved revision.
pub fn acroform_ensure_font_write(
    core: &mut SessionCore,
    font: pdfcer_fonts::fontdata::Std14,
) -> Result<Option<Vec<ObjectWrite>>, FormEditError> {
    let key = std14_resource_key(font);
    if acroform_dr_font_keys(core).iter().any(|k| k == key) {
        return Ok(None);
    }
    let (fonts, mut writes) = dr_font_objects(core, &[font])?;
    // Both `/AcroForm` shapes: the inline one is what pdfcer's own field
    // authoring produces on a document that had no form.
    writes.extend(acroform_write(core, &mut |af| {
        ensure_default_resources(af, &fonts)
    })?);
    Ok(Some(writes))
}

/// Register `field_id` in `/AcroForm /Fields`, creating the form if
/// needed; see [`acroform_write_parts`] for the returned pair.
pub fn acroform_register_write(
    core: &SessionCore,
    field_id: ObjId,
    dr_fonts: &DrFonts,
) -> Result<(ObjectWrite, Vec<ObjectWrite>), FormEditError> {
    let (fonts, font_writes) = dr_fonts;
    let (main, mut held) = acroform_write_parts(core, &mut |af| {
        let mut fields = match af.get(b"Fields") {
            Some(Object::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        fields.push(Object::Reference(field_id));
        af.insert(Name::from(b"Fields"), Object::Array(fields));
        ensure_default_resources(af, fonts);
    })?;
    held.extend(font_writes.iter().cloned());
    Ok((main, held))
}

/// The keys in `/AcroForm` `/DR` `/Font`, for validating a
/// [`FieldFont::Resource`] and for naming the alternatives in the refusal.
///
/// Empty when there is no `/AcroForm`, no `/DR` or no `/Font` — all three
/// mean the same thing to a caller asking *"can I name this font?"*, and
/// the refusal says which it was in words rather than returning three
/// indistinguishable empties.
pub fn acroform_dr_font_keys(core: &SessionCore) -> Vec<Vec<u8>> {
    let g = core;
    let Some(Object::Dict(af)) = g
        .trailer_entry(b"Root")
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|root| root.get(b"AcroForm"))
        .map(|o| g.resolve(o).clone())
    else {
        return Vec::new();
    };
    let Some(Object::Dict(dr)) = af.get(b"DR").map(|o| g.resolve(o).clone()) else {
        return Vec::new();
    };
    let Some(Object::Dict(fonts)) = dr.get(b"Font").map(|o| g.resolve(o).clone()) else {
        return Vec::new();
    };
    fonts.0.iter().map(|(k, _)| k.as_bytes().to_vec()).collect()
}

/// The standard-14 faces `/AcroForm /DR /Font` lacks among Helvetica plus
/// `also`, each allocated as a NEW indirect font object: the ids for
/// [`ensure_default_resources`] and the writes that create them.
///
/// Indirect because Acrobat draws nothing for a filled text field whose
/// `/DA` font resolves to an inline `/DR` dictionary (pdfceGUI G068,
/// measured). §12.7.3 Table 224 does not require it; Acrobat relies on it.
/// A face already present is not re-added, so a second field reuses the
/// first field's object: one object per face per document.
pub fn dr_font_objects(
    core: &mut SessionCore,
    also: &[pdfcer_fonts::fontdata::Std14],
) -> Result<DrFonts, FormEditError> {
    let planned = planned_dr_font_objects(core, also)?;
    // Consume exactly the numbers the plan used, in order.
    for (_, id) in &planned.0 {
        let n = core
            .alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?;
        debug_assert_eq!(n, id.num);
    }
    Ok(planned)
}

/// [`dr_font_objects`] without consuming object numbers, for a
/// side-effect-free preview. The ids are the ones the allocating form would
/// hand out next; nothing may commit them.
pub fn planned_dr_font_objects(
    core: &SessionCore,
    also: &[pdfcer_fonts::fontdata::Std14],
) -> Result<DrFonts, FormEditError> {
    let present = acroform_dr_font_keys(core);
    let mut faces = vec![pdfcer_fonts::fontdata::Std14::Helvetica];
    for face in also {
        if !faces.contains(face) {
            faces.push(*face);
        }
    }
    let mut ids = Vec::new();
    let mut writes = Vec::new();
    let mut next = core.next_number;
    for face in faces {
        let key = std14_resource_key(face);
        if present.iter().any(|k| k == key) {
            continue;
        }
        let num = next.ok_or(FormEditError::ObjectNumbersExhausted)?;
        next = num.checked_add(1);
        let id = ObjId::new(num, 0);
        writes.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(pdfcer_fonts::vartext::standard14_font_dict(
                face,
            ))),
        });
        ids.push((face, id));
    }
    Ok((ids, writes))
}

/// Ensure an `/AcroForm` carries a `/DA`, and a `/DR /Font` entry for each
/// face in `fonts` (from [`dr_font_objects`]) that the authored
/// fields' `/DA` can resolve against (§12.7.3.3).
///
/// Only ADDS what is missing — an existing `/DR` or `/DA` belongs to the
/// document's own author and is left exactly as found. The ONE place that
/// decides what `/DR /Font` gains, so no two writers disagree about
/// whether a key was already present.
pub fn ensure_default_resources(af: &mut Dict, fonts: &[(pdfcer_fonts::fontdata::Std14, ObjId)]) {
    if af.get(b"DA").is_none() {
        af.insert(
            Name::from(b"DA"),
            Object::String(pdfcer_fonts::vartext::default_appearance_string(
                b"Helv",
                0.0,
                pdfcer_fonts::vartext::TextColor::Gray(0.0),
            )),
        );
    }
    let mut dr = match af.get(b"DR") {
        Some(Object::Dict(d)) => d.clone(),
        _ => Dict::new(),
    };
    let mut font_dict = match dr.get(b"Font") {
        Some(Object::Dict(d)) => d.clone(),
        _ => Dict::new(),
    };
    for (face, id) in fonts {
        let key = std14_resource_key(*face);
        if font_dict.get(key).is_none() {
            font_dict.insert(Name::from(key), Object::Reference(*id));
        }
    }
    dr.insert(Name::from(b"Font"), Object::Dict(font_dict));
    af.insert(Name::from(b"DR"), Object::Dict(dr));
}

/// The `/DR /Font` key `app`'s `/DA` names; refused with
/// [`FieldRefusal::FieldFontNotInResources`] when a
/// [`FieldFont::Resource`] is not in `/DR /Font`. A standard face cannot
/// fail: the caller adds its resource.
pub fn field_da_key(core: &SessionCore, app: &FieldAppearance) -> Result<Vec<u8>, FormEditError> {
    match &app.font {
        FieldFont::Standard(f) => Ok(std14_resource_key(*f).to_vec()),
        FieldFont::Resource(name) => {
            let present: Vec<String> = acroform_dr_font_keys(core)
                .iter()
                .map(|k| String::from_utf8_lossy(k).into_owned())
                .collect();
            if present.iter().any(|k| k.as_bytes() == name.as_slice()) {
                return Ok(name.clone());
            }
            Err(FormEditError::Authoring(
                FieldRefusal::FieldFontNotInResources {
                    name: String::from_utf8_lossy(name).into_owned(),
                    available: if present.is_empty() {
                        "none -- the AcroForm has no /DR /Font dictionary".to_owned()
                    } else {
                        present.join(", ")
                    },
                },
            ))
        }
    }
}

/// The `/DA` for a new text or choice field: `None` is the creation
/// default, Helvetica at auto size in black, byte-identical to what the
/// verbs wrote before they took an appearance.
pub fn creation_da(
    core: &SessionCore,
    app: Option<&FieldAppearance>,
) -> Result<CreationDa, FormEditError> {
    let Some(app) = app else {
        return Ok(CreationDa {
            da: pdfcer_fonts::vartext::default_appearance_string(
                b"Helv",
                0.0,
                TextColor::Gray(0.0),
            ),
            resources: vec![FontResource {
                name: b"Helv".to_vec(),
                font: Std14::Helvetica,
                widths: None,
                ascent: None,
                descent: None,
                codes: None,
                cid: None,
            }],
            needs: None,
            bind: false,
        });
    };
    let key = field_da_key(core, app)?;
    let mut resources = resolve_dr_fonts(core);
    let needs = match app.font {
        FieldFont::Standard(f) => {
            // The face this command adds to `/DR`, so the builder lays
            // out with it rather than falling back to Helvetica.
            if !resources.iter().any(|r| r.name == key) {
                resources.push(FontResource {
                    name: key.clone(),
                    font: f,
                    widths: None,
                    ascent: None,
                    descent: None,
                    codes: None,
                    cid: None,
                });
            }
            Some(f)
        }
        FieldFont::Resource(_) => None,
    };
    Ok(CreationDa {
        da: pdfcer_fonts::vartext::default_appearance_string(&key, app.size, app.color),
        resources,
        needs,
        bind: true,
    })
}
/// Append one annotation reference to a page's `/Annots`
/// ([`pdfcer_annot::verbs::annots_append`]), refusing in this crate's terms.
pub fn annots_writes(
    core: &mut SessionCore,
    page_id: ObjId,
    annot_ref_id: ObjId,
    slots: &[PageSlot],
) -> Result<Vec<ObjectWrite>, FormEditError> {
    use pdfcer_annot::verbs::AnnotEditError as A;
    pdfcer_annot::verbs::annots_append(core, page_id, &[annot_ref_id], slots).map_err(|e| match e {
        A::NotADictionary { id, key } => FormEditError::NotADictionary { id, key },
        A::AnnotsNotAnArray { page } => FieldRefusal::AnnotsNotAnArray { page }.into(),
        A::ObjectNumbersExhausted => FormEditError::ObjectNumbersExhausted,
        // `annots_append` documents exactly the three refusals above.
        other => unreachable!("annots_append refused with {other:?}"),
    })
}

/// A `/DR /Font` entry list and the writes that created the fonts missing from it.
pub type DrFonts = (Vec<(Std14, ObjId)>, Vec<ObjectWrite>);

/// `(writes, the terminal's parent, the terminal's own partial name, the node
/// to register)`.
pub type FieldPlacement = (Vec<ObjectWrite>, Option<ObjId>, String, Option<ObjId>);

/// What a creation verb draws and writes its variable text with.
pub struct CreationDa {
    /// The `/DA` string.
    pub da: Vec<u8>,
    /// The fonts the appearance builder resolves the `/DA` name against.
    pub resources: Vec<FontResource>,
    /// A standard-14 face `/AcroForm /DR /Font` must gain for `da` to resolve.
    pub needs: Option<Std14>,
    /// Whether the built stream's fonts are pointed at `/DR`.
    pub bind: bool,
}
