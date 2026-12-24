//! Certification checks and the fill/flatten/delete/rename refusal guards.

use super::*;

impl EditSession {
    /// Refuse a structural change that an **enforced** certification
    /// signature forbids (§12.8.4 Table 258).
    ///
    /// The distinction this enforces, from `iso32000__s__12.8.md`'s
    /// VALIDATION MODEL: a DocMDP transform in a signature's
    /// `/Reference` is **detection** — pdfcer performs the edit and
    /// reports the invalidation. The catalog's `/Perms → /DocMDP` entry
    /// upgrades it to **prevention**: *"consumer applications shall
    /// enforce the permissions specified by the `P` attribute"*. For an
    /// editor, enforcing means declining, and Table 254's permitted lists
    /// are closed at every `P` value with nothing pdfcer can do inside
    /// them.
    ///
    /// ## What is deliberately **not** gated here, and why
    ///
    /// Document `/Info` metadata edits (Pass 3.1). Table 254's `P=1`
    /// forbids *any* change, so a strict reading gates those too — but
    /// that would silently narrow a contract Pass 3.1 already shipped,
    /// on a reading rather than on a measurement, and the RAG's
    /// permitted-change vocabulary is phrased in document-content terms
    /// that `/Info` sits awkwardly against. Recorded as an owed decision
    /// rather than made in passing.
    pub(super) fn check_certification(&self) -> Result<SignatureCensus, EditError> {
        let found = census(&self.graph());
        match found.structural_refusal() {
            Some(permission) => Err(EditError::CertificationForbidsChange { permission }),
            None => Ok(found),
        }
    }

    /// The certification gate for **annotation** changes — permissive at
    /// `/P 3`, where [`Self::check_certification`] is not.
    ///
    /// §12.8.2.2 Table 254: `P = 3` *"Permitted changes shall be the same
    /// as for 2, as well as **annotation creation, deletion, and
    /// modification**"*. `P = 1` forbids every change; `P = 2` permits form
    /// filling, template instantiation and signing, and annotations are not
    /// on that list.
    ///
    /// Table 254 also makes `/P` **Optional with default 2**
    /// ([`crate::signature`] applies that default), so a certified document
    /// that never states a permission lands here as `P = 2` and is refused —
    /// absence is permissive relative to `P = 1`, not relative to `P = 3`.
    pub(super) fn check_certification_for_annotation(&self) -> Result<(), EditError> {
        match census(&self.graph()).annotation_refusal() {
            Some(permission) => Err(EditError::CertificationForbidsChange { permission }),
            None => Ok(()),
        }
    }

    /// The `/P`-aware certification gate for **form fill** (§12.8 VALIDATION
    /// MODEL; decision 009 §10).
    ///
    /// Form fill is DocMDP tier 2 — the tier whose documented purpose
    /// (Table 254 `/P = 2`) is *"filling in forms, … and digital
    /// signatures"*. So fill is **permitted at `/P >= 2`, including `/P`
    /// absent (default 2)**, and **refused by name only at `/P = 1`** (which
    /// forbids every change). This is deliberately **less strict** than the
    /// structural gate [`EditSession::check_certification`], which stays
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
    /// [`EditError::CertificationForbidsChange`] is about the whole document's
    /// permissions entry, [`EditError::FieldLockedBySignature`] about a
    /// `/FieldMDP` transform lock — and a `bool` would force the caller to
    /// invent its own wording for a distinction `pdfcer-core` already knows.
    /// That is how a shell's message and the engine's message drift apart.
    ///
    /// This is a **pure query**: it reads the signature census and mutates
    /// nothing, so it is safe to call every frame from a UI.
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// if let Some(err) = session.fill_refusal() {
    ///     // Disable the control and show `err`, rather than offering a box
    ///     // that will reject whatever is typed into it.
    ///     eprintln!("form filling is not available: {err}");
    /// }
    /// # }
    /// ```
    /// # Why this delegates to [`Self::fill_guards`] rather than repeating it
    ///
    /// Until 2026-08-13 this asked only `check_certification_for_fill()`, while
    /// `fill_guards` — the preamble every fill actually runs — asked **three**
    /// questions: encryption, that certification gate, and the
    /// `/Size`-suppression guard. So on an **encrypted** document, or one with
    /// suppressed objects, this returned `None` and the fill then failed with
    /// `DocumentEncrypted` or `ObjectCreationWouldExposeHiddenObjects`.
    ///
    /// That is precisely the outcome the doc example above exists to prevent: a
    /// shell following it to the letter still shipped the box that rejects
    /// whatever is typed into it, on two of the three refusal paths — and the
    /// two most likely to occur. Reported from outside by the `pdfcer-gui`
    /// session, which hit it building a Forms panel and had to re-derive the
    /// missing conditions locally, duplicating a guard list it could not see.
    ///
    /// **The pair drifted because they were two independent transcriptions of
    /// one list.** Delegating does not merely fix today's gap; it makes the
    /// query and the guard **incapable** of disagreeing, so a future guard
    /// added to `fill_guards` is reported here for free. `embed_fonts` and
    /// `unembed_fonts` already had this property the other way round — the verb
    /// calls the query — which is why they never drifted.
    #[must_use]
    pub fn fill_refusal(&self) -> Option<EditError> {
        self.fill_guards().err()
    }

    /// Why **flattening** would refuse right now, or `None`.
    ///
    /// [`Self::fill_refusal`]'s and [`Self::deletion_refusal`]'s sibling, and a
    /// **third distinct question** — added 2026-08-13 because a shell had no
    /// way to ask it and was gating its Flatten control on `deletion_refusal`
    /// under a local alias, which is a guess about this crate's intent encoded
    /// in someone else's source.
    ///
    /// # Why it is not `deletion_refusal`
    ///
    /// Deleting a field and flattening one are both structural, so they share
    /// the **strict** certification gate ([`Self::check_certification`], not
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
    pub fn flatten_refusal(&self) -> Option<EditError> {
        self.flatten_guards().err()
    }

    /// The shared preamble for [`Self::flatten_fields`]: encryption, the
    /// **strict** certification gate, and the `/Size`-suppression guard.
    ///
    /// Extracted from `flatten_fields`'s body so [`Self::flatten_refusal`] can
    /// be the same expression rather than a second transcription of it — the
    /// defect that made `fill_refusal` wrong for two of its three paths.
    pub(super) fn flatten_guards(&self) -> Result<(), EditError> {
        Ok(pdfcer_forms::verbs::flatten::flatten_guards(&self.core)?)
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
    /// [`forms_mut().delete_field`](crate::edit::EditSession::forms_mut) and [`forms_mut().delete_widget`](crate::edit::EditSession::forms_mut) take the STRICT
    /// gate through `deletion_preflight`.
    ///
    /// The consequence a caller must not get wrong: **there are documents
    /// where filling is offered and deletion is refused.** They are not
    /// rare — a certified fillable form is the ordinary case.
    ///
    /// A **pure query**: it reads the signature census and the trailer and
    /// mutates nothing, so it is safe to call every frame from a UI.
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// # fn demo(doc: Document) {
    /// let session = EditSession::new(doc);
    /// if let Some(err) = session.deletion_refusal() {
    ///     // Disable the delete control and show `err` (R83), rather than
    ///     // offering a button whose every press returns this same error.
    ///     eprintln!("field deletion is not available: {err}");
    /// }
    /// # }
    /// ```
    #[must_use]
    pub fn deletion_refusal(&self) -> Option<EditError> {
        self.structural_form_refusal()
    }

    /// Why a **rename** would be refused, or `None` if it would be allowed
    /// (Pass 53.0).
    ///
    /// # This is `deletion_refusal`'s answer today, and it is deliberately
    /// its own function
    ///
    /// [`forms_mut().rename_field`](crate::edit::EditSession::forms_mut) guards on encryption then
    /// [`Self::check_certification`] — the identical pair, in the identical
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
    /// both delegate to [`Self::structural_form_refusal`], so if a future
    /// spec nuance ever separates them, the split happens HERE, once, and
    /// every caller keeps asking its own question.
    #[must_use]
    pub fn rename_refusal(&self) -> Option<EditError> {
        self.structural_form_refusal()
    }

    /// The gate every STRUCTURAL change to the form shares: encryption, then
    /// the strict certification check.
    ///
    /// "Structural" is the operative word and the reason this is not also
    /// the fill gate. A certification signature with `/P 2` permits filling
    /// and forbids changing the form's shape (Table 254), so on the ordinary
    /// real-world certified form filling is offered while deletion and
    /// renaming are refused — see [`Self::check_certification_for_fill`],
    /// which is a genuinely different computation and not a variant of this
    /// one.
    fn structural_form_refusal(&self) -> Option<EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Some(EditError::DocumentEncrypted);
        }
        self.check_certification().err()
    }

    fn fill_guards(&self) -> Result<(), EditError> {
        Ok(fv::fill_guards(&self.core)?)
    }
}
