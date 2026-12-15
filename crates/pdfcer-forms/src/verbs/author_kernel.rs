//! The field-authoring kernel: preflight, merge/promote/retarget and
//! placement of a new field, the `/DR` font plumbing and the `/DA` a creation
//! verb writes (ISO 32000-2 §12.7.4.3). Shared by every `add_*_field` body; the rest of the kernel lives in the
//! `author_merge`, `author_place`, `author_dr` and `author_da` modules, re-exported here.

pub use super::author_da::*;
pub use super::author_dr::*;
pub use super::author_merge::*;
pub use super::author_place::*;
use super::author_spec::*;
use super::{FieldRefusal, FormEditError};
use crate::forms;
use crate::forms_author::{self};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot, page_slots};
use pdfcer_session::session::encryption_forbids;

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
    let path = refuse_name_collision(core, name, want, want_button)?;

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

    let disclosures = base_disclosures(core, tooltip, page_id);
    Ok((page_id, slots, path, disclosures))
}

/// Resolves what `name` denotes and refuses a grouping node or a terminal of another type.
fn refuse_name_collision(
    core: &SessionCore,
    name: &str,
    want: forms::FieldType,
    want_button: Option<forms::ButtonKind>,
) -> Result<forms_author::FieldPath, FormEditError> {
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
    Ok(path)
}

/// The disclosures every creation starts from; the caller sets the verb-specific ones.
fn base_disclosures(
    core: &SessionCore,
    tooltip: &TooltipChoice,
    page_id: ObjId,
) -> FieldAuthorDisclosures {
    FieldAuthorDisclosures {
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
    }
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
