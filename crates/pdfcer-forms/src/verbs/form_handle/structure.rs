//! Renaming, pasting, adopting and flattening fields on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};
use crate::verbs::paste_field::paste_field_with;

impl<H: FormsHost> FormsMut<'_, H> {
    /// The guards and lookup both deletion entry points share.
    ///
    /// Shared so the two cannot drift about which documents refuse deletion —
    /// a certification gate honoured by one verb and not the other is worse
    /// than neither having it, because it reads as protection.
    /// Rename a field, changing its partial name `/T` (decision 020's F6).
    ///
    /// # One write, a subtree of consequence
    ///
    /// §12.7.3.2 constructs the fully-qualified name by walking DOWN from the
    /// `/AcroForm /Fields` roots and appending each node's `/T`. A rename
    /// therefore writes **exactly one dictionary** — the target's — and every
    /// descendant's FQN re-derives from the new prefix with no object of
    /// theirs touched.
    ///
    /// This is why [`FieldRename::descendants_renamed`] is returned rather
    /// than discarded: a one-field request can rename six fields, and an
    /// operator not told so has silently broken every FDF and JavaScript
    /// reference that named them (rule 4). **Button actions naming them are
    /// repaired here** — [`FieldRename::action_targets_retargeted`] — which
    /// is why this sentence no longer says "submit mapping".
    ///
    /// `new_partial` is a **partial** name, not an FQN — the one path segment
    /// this node contributes. Renaming `Address.City` to `Town` yields
    /// `Address.Town`; the field does not move in the tree, and this verb
    /// deliberately cannot re-parent it.
    ///
    /// # Errors
    ///
    /// [`crate::forms_author::FormAuthorError::DottedPartialName`] when
    /// `new_partial` contains a period — §12.7.3.2 reserves it as the path
    /// separator, so a `/T` holding one has no unambiguous FQN, and there is
    /// no escape;
    /// [`crate::forms_author::FormAuthorError::EmptyName`] for an empty one;
    /// [`crate::forms_author::FormAuthorError::RenameCollision`] when
    /// something already bears the destination name — refused, never merged,
    /// for the reason on that variant;
    /// `EditError::FieldNotFound` when nothing bears `fqn`; plus the
    /// encryption and **strict** certification guards, because a rename is a
    /// structural change to the form and that is precisely what a
    /// certification signature freezes.
    pub fn rename_field(&mut self, fqn: &str, new_partial: &str) -> Result<FieldRename, H::Error> {
        crate::verbs::rename_field(self.session, fqn, new_partial).map_err(Into::into)
    }

    /// Flatten form fields: burn each field's appearance into its page's
    /// content and remove the fields from `/AcroForm` and `/Annots`
    /// (Pass 7.1, R48). **Destructive** — the fields stop being interactive.
    ///
    /// `names = Some(&[…])` flattens exactly the named fields; `None`
    /// flattens every field. This is the project's **first modification of a
    /// page's rendered content**: for each flattened widget, its existing
    /// `/AP` `/N` appearance (an existing form XObject) is added to the
    /// page's `/Resources` `/XObject` and invoked by a `q <cm> /Name Do Q`
    /// overlay authored **as a new content stream appended to the page's
    /// `/Contents` array** (§7.8.2). The page's *original* content streams
    /// stay **byte-verbatim** — only a new stream is added and the page dict
    /// re-pointed — so the R46 content-identity gate is unperturbed (no
    /// existing stream is re-emitted; this is a deliberately more
    /// minimal-diff design than an in-place stream rewrite). The §12.5.5
    /// placement `cm` maps the appearance's `/BBox` (via its `/Matrix`) onto
    /// the widget's `/Rect`.
    ///
    /// The flattened field and widget dictionaries are **deleted** (§7.5.4):
    /// under a **full rewrite** they are omitted entirely (the field data is
    /// physically gone); under the default **incremental** save the prior
    /// revision still holds them, so the pre-flatten value is recoverable in
    /// the earlier revision — the R35 sibling. This is the R48
    /// destructive-disclosure the caller must surface: incremental flatten is
    /// reversible-by-revision until a full rewrite removes it.
    ///
    /// Flatten is **structural** (it removes fields), so it uses the strict
    /// certification gate (`pdfcer_core::edit::refusals::check_certification`): a certified
    /// document refuses flatten by name, unlike the `/P >= 2` fill gate.
    ///
    /// # Errors
    ///
    /// - `EditError::NoInteractiveForm` — the document has no `/AcroForm`.
    /// - `EditError::FieldNotFound` — a named field is absent.
    /// - `EditError::CertificationForbidsChange` — a certified document.
    /// - `EditError::DocumentEncrypted`,
    ///   `EditError::ObjectCreationWouldExposeHiddenObjects`,
    ///   `EditError::ObjectNumbersExhausted`, `EditError::PageTree`.
    pub fn flatten_fields(&mut self, names: Option<&[&str]>) -> Result<FlattenOutcome, H::Error> {
        Ok(crate::verbs::flatten::flatten_fields(self.session, names)?)
    }

    /// Register an **existing** widget annotation as a form field in
    /// `/AcroForm` (§12.7.3), creating `/AcroForm` if the document has none.
    /// One undo entry.
    ///
    /// The repair for a widget `insert_pages` reports through
    /// [`InsertOutcome::orphaned_widgets`] (its field was split across pages,
    /// or was never listed in the source's `/AcroForm`): the widget is already
    /// on the page, already the right size, already carrying its own appearance
    /// stream — everything except an owner. This gives it one **without
    /// re-authoring any geometry**, which is the whole point.
    /// `add_text_field` and its siblings all *author* a new widget and
    /// cannot be used for this.
    ///
    /// # Why this works at all: the merged field-widget
    ///
    /// §12.7.3.1 permits a field and its single widget to be **one
    /// dictionary** rather than a field with a `/Kids` array, and producers
    /// overwhelmingly take that option — measured at 11 of 13 widgets in
    /// `examples/orphan_probe.rs`'s real AcroForm. Such a widget already
    /// carries `/FT`, `/T`, `/V` and `/DA`; the only thing missing is an
    /// entry in `/AcroForm` `/Fields`. So adoption is genuinely lossless for
    /// it, and this verb writes **no new geometry, appearance or value** —
    /// only the registration, and `/T` when you rename.
    ///
    /// # The other kind of orphan cannot be adopted, and is refused
    ///
    /// A widget that is a **kid** of a field — how a radio group is
    /// represented, one field with several widgets — carries *no* field
    /// keys. Its only link to its name, type and value is `/Parent`, and
    /// `insert_pages` copies that only for a field it carries (see
    /// `import_dict`). An orphaned kid arrives with nothing to adopt, and this verb returns
    /// `EditError::WidgetHasNoFieldIdentity` rather than inventing a name.
    ///
    /// That refusal is the point rather than a limitation. Guessing here
    /// would mean choosing a name the source did not use, and for a radio
    /// group it would additionally mean turning one mutually-exclusive field
    /// into several independent ones — a form that looks right and behaves
    /// wrong. Use [`InsertOutcome::orphaned_widgets_unrecoverable`] to warn
    /// about these **before** the operator starts adopting the others.
    ///
    /// # Naming
    ///
    /// `name: None` keeps the widget's own `/T`. `Some(n)` sets it, which is
    /// how you resolve a collision.
    ///
    /// A collision is **refused, not silently merged**, and that is the
    /// non-obvious hazard this verb guards. §12.7.3.1 makes the *fully
    /// qualified name* the field's identity: two top-level fields both named
    /// `Address` are not two fields, they are **one field with two widgets**,
    /// so typing in either fills both. A viewer shows no error; the operator
    /// discovers it by typing. `pageops::assemble` meets the same problem on
    /// merge and answers it by renaming, counted in `form_fields_renamed` —
    /// here the caller renames instead, because a shell adopting one widget
    /// at a time can ask, and an auto-generated `Address_2` is a name nobody
    /// chose.
    ///
    /// # Errors
    ///
    /// - `EditError::WidgetHasNoFieldIdentity` — no `/T` to adopt, and no
    ///   `name` supplied to give it one.
    /// - `EditError::NotAWidget` — `widget` is not a `/Subtype /Widget`
    ///   annotation, or is not in this document.
    /// - `EditError::WidgetAlreadyOwned` — it is already reachable from
    ///   `/AcroForm` `/Fields`, so adopting it again would list it twice.
    /// - `EditError::FieldNameTaken` — the resulting name already names a
    ///   field in this document.
    /// - `EditError::FieldNameEmpty` — an empty `name`.
    /// - The encryption and certification guards.
    pub fn adopt_widget(
        &mut self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, H::Error> {
        let (outcome, objects) = self.session.plan_adopt_widget(widget, name)?;
        commit(
            &mut *self.session,
            Command {
                kind: CommandKind::AdoptWidget,
                objects,
                removals: Vec::new(),
                trailer: None,
            },
        );
        Ok(outcome)
    }

    /// **Paste a copied form field onto a page** (`Pass 167.0`).
    ///
    /// `rect` is where the operator drew. `policy` is which of the two chords
    /// they pressed — see [`FieldPastePolicy`](crate::formclip::FieldPastePolicy)
    /// for why the two never fall back to each other.
    ///
    /// ONE undoable command, however many objects arrive: the field, its
    /// widgets, their appearance streams, the page's `/Annots` patch, the
    /// `/AcroForm` registration, any `/DR` font the clip carried, the `/CO`
    /// calculation-order entry and the `/SigFlags` bit all undo together.
    ///
    /// # What the disclosures cover, and why they are strings
    ///
    /// Field *creation* returns a fixed struct of booleans because the set of
    /// things it can surprise you with is closed. A paste's is not: what a
    /// clip carries depends on the document it came from. So this returns
    /// sentences, the same shape
    /// [`PasteOutcome::disclosures`](crate::edit::PasteOutcome) uses, and it
    /// says out loud every one of: a dropped value, dropped actions, a
    /// carried calculation, a renamed font resource, an ignored rectangle
    /// size, a tab-order position, a dropped structure-tree link, a reused
    /// accessibility name, and a signature value that could not travel.
    ///
    /// This is rule 4 in its narrowed 2026-08-13 form: the pasted field
    /// renders exactly as a saved-and-reopened one will, with no provisional
    /// marking anywhere on the page — and the disclosure lives off-canvas,
    /// here, where a shell can put it in a status line.
    ///
    /// # Errors
    ///
    /// `EditError::FieldClipUntyped` for a clip whose source field had no
    /// resolvable `/FT`; `EditError::FieldNameTaken` for a `NewField` paste
    /// onto a name in use; `EditError::FieldNotFound` for an
    /// `AdditionalWidget` paste naming a field this document does not have;
    /// `EditError::RadioExportValueTaken` when a radio widget pasted into a
    /// group with `/Opt` would duplicate a member's on-state (without `/Opt`
    /// the new member takes a fresh one, reported in
    /// [`FieldPasteOutcome::radio_on_state`](crate::formclip::FieldPasteOutcome::radio_on_state));
    /// plus everything
    /// `field_authoring_preflight` refuses — an undecided accessibility name,
    /// a degenerate rectangle, encryption, certification, XFA, a page out of
    /// range, and a cross-type name collision.
    pub fn paste_field(
        &mut self,
        clip: &crate::formclip::FieldClip,
        page_index: usize,
        rect: page_tree::Rect,
        policy: &crate::formclip::FieldPastePolicy,
    ) -> Result<crate::formclip::FieldPasteOutcome, H::Error> {
        Ok(paste_field_with(
            self.session,
            clip,
            page_index,
            rect,
            policy,
            &mut BTreeMap::new(),
            None,
        )?)
    }
}
