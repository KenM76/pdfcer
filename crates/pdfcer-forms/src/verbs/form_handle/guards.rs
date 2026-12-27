//! Read-only refusal queries and previews on [`Forms`].

use pdfcer_session::session::SessionCore;

use super::prelude::*;
use super::{Forms, FormsHost};
use crate::verbs::flatten::flatten_guards;
use crate::verbs::{ResetPreviewRow, check_certification, fill_guards};

/// The gate every structural change to the form shares: encryption, then the
/// strict certification gate.
fn structural_form_refusal<E: From<FormEditError>>(core: &SessionCore) -> Option<E> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Some(FormEditError::DocumentEncrypted.into());
    }
    check_certification(core).err().map(Into::into)
}

impl<H: FormsHost> Forms<'_, H> {
    /// What `forms_mut().reset_form` would do, without doing any of it.
    ///
    /// # Why this is in the core rather than in each shell
    ///
    /// Because both shells need it and they were each deciding it for
    /// themselves. The CLI's dry run and the GUI's panel independently
    /// re-derived which fields are eligible and what each would become —
    /// two implementations of one rule, free to drift, with the drift
    /// showing only as "the CLI says it will clear five fields and the GUI
    /// says four". That is exactly the shape standing rule **R171** names:
    /// read the value off the one place that owns it, never restate it.
    ///
    /// The rule is owned here because `forms_mut().reset_form` enforces it, and
    /// a preview that disagreed with the act it previews would be worse than
    /// no preview at all.
    ///
    /// Rows are returned for **every** field in scope, including ineligible
    /// ones and ones already at their default. Filtering is the shell's
    /// business; a preview that silently dropped rows could not be used to
    /// explain why a field the operator expected to see is missing.
    #[must_use]
    pub fn reset_preview(&self, only: Option<&[String]>) -> Vec<ResetPreviewRow> {
        crate::verbs::reset_preview(self.session.core(), only)
    }

    /// What `forms_mut().adopt_widget` **would** do, deciding nothing and writing
    /// nothing. `&self`.
    ///
    /// # Why this exists: a control whose applicability is only knowable by
    /// pressing it
    ///
    /// A merged field-widget adopts losslessly and recovers the field; a bare kid
    /// refuses, and naming it creates a new, empty, typeless field. Without this
    /// the two look alike until pressed.
    ///
    /// # What is worth knowing BEFORE the press rather than after
    ///
    /// Two of [`AdoptOutcome`]'s fields are not confirmations, they are
    /// inputs to the decision:
    ///
    /// - [`AdoptOutcome::name`] — for a widget with its own `/T`, this is a
    ///   name **the operator has never seen**. It is in the file, not on
    ///   screen. A row that reads *"Register as `Address`"* is a decision;
    ///   one that reads *"Register"* is a guess.
    /// - [`AdoptOutcome::field_type`] `== None` — the registration will
    ///   **succeed and the field still will not be fillable**, because `/FT`
    ///   is inheritable (§12.7.3.1) and a top-level field has no ancestor
    ///   left to inherit from. Reporting that afterwards tells an operator
    ///   their successful action did not achieve what they wanted.
    ///
    /// [`AdoptOutcome::acroform_created`] is genuinely after-the-fact — a
    /// consequence rather than a choice — and is returned only because the
    /// struct is shared.
    ///
    /// # It subsumes a refusal predicate
    ///
    /// There is no separate `adopt_refusal(..) -> Option<EditError>` beside
    /// [`Self::fill_refusal`] and `rename_refusal`: `adopt_preview(w, n).err()`
    /// **is** the refusal predicate, and two entry points for one question is
    /// a cost paid forever.
    ///
    /// # Errors
    ///
    /// Exactly `forms_mut().adopt_widget`'s, evaluated identically — the two
    /// share one body (`Self::adopt_plan`) rather than agreeing by
    /// inspection, so a preview that says "this will work" and a call that
    /// then refuses is not a state this code can reach.
    ///
    /// # A CONSEQUENCE WORTH KNOWING BEFORE YOU PLACE A GUARD
    ///
    /// **Every refusal added to `Self::adopt_plan` becomes a BEFORE-THE-PRESS
    /// signal for free**, because this is that function with the writes
    /// dropped. That is not a happy accident; it is the point of sharing one
    /// body. But it means the *placement* of a guard inside this crate decides
    /// **which of a shell's surfaces has to explain it** — a refusal in the
    /// plan arrives in a hover before a click, and the same refusal outside it
    /// arrives in a status bar after one.
    pub fn adopt_preview(
        &self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, <H as FormsHost>::Error> {
        self.session.plan_adopt_preview(widget, name)
    }

    /// The `/P`-aware certification gate for **form fill** (§12.8 VALIDATION
    /// MODEL; decision 009 §10).
    ///
    /// Form fill is DocMDP tier 2 — the tier whose documented purpose
    /// (Table 254 `/P = 2`) is *"filling in forms, … and digital
    /// signatures"*. So fill is **permitted at `/P >= 2`, including `/P`
    /// absent (default 2)**, and **refused by name only at `/P = 1`** (which
    /// forbids every change). This is deliberately **less strict** than the
    /// structural gate `edit::refusals::check_certification`, which stays
    /// conservative (over-refusing a structural edit is still fail-clean-
    /// safe) — fill is the one operation the spec explicitly permits at the
    /// default tier, so hard-refusing it on every `/P 2` document would
    /// break the headline scenario.
    ///
    /// A `/FieldMDP` transform (§12.8.2.4) locks specific field *values*; a
    /// fill on a locked field would break that lock. pdfcer does not yet
    /// resolve *which* fields a `/FieldMDP` locks, so it refuses fill
    /// conservatively whenever any `/FieldMDP` is present — a named
    /// over-refusal, precise per-field resolution a follow-up.
    /// **Would a form fill be refused on this document, and why?**
    ///
    /// `None` when filling is allowed; `Some(err)` carrying the exact refusal
    /// a fill would raise.
    ///
    /// # Why a shell needs to ask BEFORE it offers the control
    ///
    /// Standing rule R83: no affordance without the capability. A form panel
    /// that renders a live, focusable text box over a document whose
    /// certification signature forbids fills is promising something it cannot
    /// deliver — the operator types a value, tabs away, and gets a refusal
    /// instead of an edit. Disabling the row up front with the reason on it is
    /// the honest surface, and that requires knowing the answer before any
    /// mutation is attempted.
    ///
    /// # Why it returns the ERROR, not a `bool`
    ///
    /// The two refusals are different facts with different remedies —
    /// `EditError::CertificationForbidsChange` is about the whole document's
    /// permissions entry, `EditError::FieldLockedBySignature` about a
    /// `/FieldMDP` transform lock — and a `bool` would force the caller to
    /// invent its own wording for a distinction `pdfcer-core` already knows.
    /// That is how a shell's message and the engine's message drift apart.
    ///
    /// This is a **pure query**: it reads the signature census and mutates
    /// nothing, so it is safe to call every frame from a UI.
    ///
    /// # Why it shares the fill preamble
    ///
    /// It reports the same three conditions every fill checks: encryption, the
    /// certification gate and the `/Size`-suppression guard, so a shell that
    /// gates its fill control on it never offers a box that will reject the
    /// input. It calls that preamble rather than transcribing it, so the query
    /// and the guard cannot disagree, and a guard added later is reported here
    /// for free. `embed_fonts` and `unembed_fonts` have the same property: the
    /// verb calls the query.
    #[must_use]
    pub fn fill_refusal(&self) -> Option<<H as FormsHost>::Error> {
        fill_guards(self.session.core()).err().map(Into::into)
    }

    /// Why **flattening** would refuse right now, or `None`.
    ///
    /// [`Self::fill_refusal`]'s and [`Self::deletion_refusal`]'s sibling, and a
    /// **third distinct question**: a shell must not gate its Flatten control
    /// on `deletion_refusal`, which is a guess about this crate's intent.
    ///
    /// # Why it is not `deletion_refusal`
    ///
    /// Deleting a field and flattening one are both structural, so they share
    /// the **strict** certification gate (`Self::check_certification`, not
    /// the `/P`-aware fill gate — §12.8.2.2 Table 257 permits filling a
    /// certified form, not restructuring it). But flatten additionally
    /// **creates page content**, so it carries the `/Size`-suppression guard
    /// that deletion does not.
    ///
    /// They therefore agree on two checks of three, which is the worst kind of
    /// near-miss: it works until it does not, on documents that are not exotic.
    ///
    /// This is a **pure query** — safe to call every frame from a UI.
    #[must_use]
    pub fn flatten_refusal(&self) -> Option<<H as FormsHost>::Error> {
        flatten_guards(self.session.core()).err().map(Into::into)
    }

    /// Why field/widget DELETION would refuse right now, or `None`.
    ///
    /// [`Self::fill_refusal`]'s sibling, and deliberately **not** the same
    /// query — a shell that reused `fill_refusal` to gate a delete control
    /// would offer deletion on a document that refuses it.
    ///
    /// # Why the gates differ, argued from what each operation does
    ///
    /// Filling uses the `/P`-aware gate: a certified document at
    /// `/P >= 2` permits form filling, because that is frequently what such
    /// a document was certified TO allow (§12.8.2.2 Table 257). Deleting a
    /// field is a **structural** change to the form itself, which is
    /// precisely what a certification signature exists to freeze — so
    /// `forms_mut().delete_field` and `forms_mut().delete_widget` take the STRICT
    /// gate through `deletion_preflight`.
    ///
    /// The consequence a caller must not get wrong: **there are documents
    /// where filling is offered and deletion is refused.** They are not
    /// rare — a certified fillable form is the ordinary case.
    ///
    /// A **pure query**: it reads the signature census and the trailer and
    /// mutates nothing, so it is safe to call every frame from a UI.
    #[must_use]
    pub fn deletion_refusal(&self) -> Option<<H as FormsHost>::Error> {
        structural_form_refusal(self.session.core())
    }

    /// Why a **rename** would be refused, or `None` if it would be allowed
    /// (Pass 53.0).
    ///
    /// # This is `deletion_refusal`'s answer today, and it is deliberately
    /// its own function
    ///
    /// `forms_mut().rename_field` guards on encryption then
    /// `Self::check_certification` — the identical pair, in the identical
    /// order, that [`Self::deletion_refusal`] reports. So a shell could call
    /// that one and be correct.
    ///
    /// It should not. `deletion_refusal`'s own doc comment already argues
    /// this shape once, against reusing `fill_refusal` for a delete control:
    /// the two gates *happen* to be computable together and are answers to
    /// different questions, and a call site that asks the wrong question is
    /// correct only until the answers diverge — at which point it is wrong
    /// silently, in a control that stays enabled while its verb refuses.
    ///
    /// A GUI disabling a Rename button through a method named
    /// `deletion_refusal` is that hazard with the name spelled out at the
    /// call site. This costs three lines and makes the coupling explicit:
    /// both delegate to `structural_form_refusal`, so if a future
    /// spec nuance ever separates them, the split happens HERE, once, and
    /// every caller keeps asking its own question.
    #[must_use]
    pub fn rename_refusal(&self) -> Option<<H as FormsHost>::Error> {
        structural_form_refusal(self.session.core())
    }
}
