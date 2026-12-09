//! Inserting, merging and deleting pages.

use super::PageOpsMut;
use crate::edit::*;

impl PageOpsMut<'_> {
    /// Merge an entire document into this one **as one undoable command**,
    /// carrying the document-level structures [`Self::insert_pages`]
    /// deliberately leaves behind.
    ///
    /// # Why a WHOLE-document merge is strictly easier than a page subset
    ///
    /// `insert_pages` must prune fields whose `/Kids` straddle inserted and
    /// uninserted pages ([`InsertOutcome::fields_split`]). Merging every page
    /// removes the boundary, so the whole field tree is carried by the same path.
    ///
    /// # What is carried, and the ordering that makes it work
    ///
    /// Pages first, then the field tree. That order is load-bearing: the
    /// field dictionaries are imported through the **same mapping table**
    /// the pages used ([`PageSplice::mapping`]), so a field's `/Kids`
    /// resolve to the widgets already copied rather than to fresh
    /// duplicates. Importing fields first — or with a second mapping —
    /// silently doubles every widget, and the result renders correctly,
    /// which is how it would survive review.
    ///
    /// Each merged widget then gets its `/Parent` written to point at the
    /// imported field. The copy drops `/Parent` on the way in (see
    /// `import_dict`, and the reasoning there), so this verb re-establishes
    /// it deliberately rather than relying on the copy to preserve a
    /// reference whose target it could not see.
    ///
    /// # Field-name collisions are RENAMED, not merged
    ///
    /// §12.7.3.1 makes a field's fully qualified name its **identity**, so
    /// two top-level fields called `Address` are not two fields — they are
    /// one field with two widgets, and filling either fills both. On a merge
    /// that is almost never what the operator meant: two documents that each
    /// have an `Address` field have two different addresses.
    ///
    /// So a colliding arrival is renamed, counted in
    /// [`MergeOutcome::fields_renamed`]. [`EditSession::adopt_widget`] refuses a
    /// collision instead: adopting one widget is a decision the operator can be
    /// asked about now; a hundred-field merge is not.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`] — merging is a structural
    ///   change, which `/DocMDP` `P=1` forbids.
    /// - [`EditError::PageTree`] — either page tree is unwalkable.
    /// - [`EditError::ObjectNumbersExhausted`].
    /// - The encryption guard.
    pub fn merge_document(
        &mut self,
        source: &DocumentView<'_>,
        position: crate::pageops::InsertPosition,
    ) -> Result<MergeOutcome, EditError> {
        let this = &mut *self.session;
        let out = this.merge_document_guarded(source, position);
        this.page_import = None;
        out
    }

    /// Insert pages from **another document** into this session, as
    /// **one** undoable operation.
    ///
    /// `pageops::insert` builds a **new document**; this verb edits the open
    /// session, so insertion keeps the undo history like the other page verbs.
    ///
    /// # What it does
    ///
    /// Copies every object reachable from each selected source page into
    /// this document — content streams, resources, fonts, XObjects — at
    /// **fresh object numbers**, remapping every reference as it goes,
    /// then splices the new pages into the page tree at `position`.
    /// Returns how many pages arrived.
    ///
    /// # TWO VERBS ARE CALLED "INSERT PAGES" AND THEY BEHAVE DIFFERENTLY
    ///
    /// This is the one thing to read before choosing between them, and the
    /// names do not help.
    ///
    /// | | `EditSession::insert_pages` (this) | `pageops::insert` |
    /// |---|---|---|
    /// | saves | **incrementally**, into an open session | a **new document** |
    /// | undo | one entry, session history intact | n/a |
    /// | `/AcroForm` | carried for fields whose widgets all arrive; split fields orphaned | **merged** |
    /// | outlines, named dests | not merged, unless [`Self::insert_pages_with_options`] asks | merged |
    /// | page labels, `/OCProperties` | not merged | merged |
    /// | `pdfcer insert-pages` | — | **this is the one the CLI calls** |
    ///
    /// **Neither is the "better" one.** They are the incremental/full-rewrite
    /// trade (`ARCHITECTURE.md` §5) with a merge attached to the rewrite
    /// half: a document-level merge rewrites objects an incremental save
    /// exists in order not to touch. Choose by whether you need the session
    /// preserved or the structures merged; you cannot have both today.
    ///
    /// No CLI subcommand by design: a one-shot invocation has no open session to
    /// insert into; `pdfcer insert-pages` is the merging route.
    ///
    /// # Form fields: what arrives fillable and what arrives inert
    ///
    /// A widget annotation is **page-level** (the page's `/Annots`); a field
    /// definition is **document-level** (`/AcroForm /Fields`). The page copy
    /// brings every widget; the field tree is then carried for every field
    /// whose widgets **all** arrived ([`InsertOutcome::fields_carried`]),
    /// with pruned copies of its ancestors so inherited keys resolve
    /// (§12.7.3.2), renaming a top-level name already taken here
    /// ([`InsertOutcome::fields_renamed`]).
    ///
    /// A field whose widgets are **split** across inserted and non-inserted
    /// pages is not carried ([`InsertOutcome::fields_split`]): its arrived
    /// widgets are **boxes that draw like form fields and that nothing can
    /// fill**, counted in [`InsertOutcome::orphaned_widgets`]. A caller must
    /// not paraphrase that as "form fields did not come across" — an
    /// operator told that looks for missing fields instead of at the inert
    /// ones in front of them.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`] — inserting a page is a
    ///   structural change, which `/DocMDP` `P=1` forbids.
    /// - [`EditError::PageOutOfRange`] — a `source_pages` index past the
    ///   source's last page. Reported against the **source**, because that
    ///   is the document the index addresses.
    /// - [`EditError::PageTree`] — either page tree is unwalkable.
    /// - [`EditError::ObjectNumbersExhausted`] — the copy needs more
    ///   object numbers than remain.
    pub fn insert_pages(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
    ) -> Result<InsertOutcome, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.page_ops_mut().insert_pages_with_options(
            source,
            source_pages,
            position,
            &crate::pageops::InsertOptions::default(),
        )
    }

    /// [`Self::insert_pages`] with an explicit page-label policy
    /// ([`crate::pageops::InsertedPageLabels`]). The target's `/PageLabels`
    /// tree is rewritten in the same command, so one undo reverts both.
    ///
    /// # Errors
    ///
    /// As [`Self::insert_pages`].
    pub fn insert_pages_with(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
        labels: crate::pageops::InsertedPageLabels,
    ) -> Result<InsertOutcome, EditError> {
        let this = &mut *self.session;
        let opts = crate::pageops::InsertOptions::default().with_labels(labels);
        this.page_ops_mut()
            .insert_pages_with_options(source, source_pages, position, &opts)
    }

    /// [`Self::insert_pages`] with every carry policy
    /// ([`crate::pageops::InsertOptions`]): page labels, the source's
    /// bookmarks aimed at the inserted pages
    /// ([`crate::pageops::InsertedOutline`]) and its named destinations
    /// naming them. Everything is written in the same command, so one undo
    /// reverts the pages, the labels, the bookmarks and the destinations.
    ///
    /// # Errors
    ///
    /// As [`Self::insert_pages`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{document::Document, edit::EditSession};
    /// use pdfcer_core::pageops::{InsertOptions, InsertPosition, InsertedOutline};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let src = Document::load(std::path::Path::new("appendix.pdf"))?;
    /// let mut session = EditSession::new(Document::load(std::path::Path::new("report.pdf"))?);
    /// let opts = InsertOptions::default()
    ///     .with_outline(InsertedOutline::UnderParent("Appendix".into()))
    ///     .with_named_destinations(true);
    /// let out = session.page_ops_mut().insert_pages_with_options(&src.view(), &[0, 1], InsertPosition::End, &opts)?;
    /// println!("{} bookmarks, {} destinations", out.outline_items_carried, out.dests_carried);
    /// # Ok(())
    /// # }
    /// ```
    pub fn insert_pages_with_options(
        &mut self,
        source: &DocumentView<'_>,
        source_pages: &[usize],
        position: crate::pageops::InsertPosition,
        opts: &crate::pageops::InsertOptions,
    ) -> Result<InsertOutcome, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        let out = this.insert_pages_guarded(source, source_pages, position, opts);
        this.page_import = None;
        out
    }

    /// Remove pages from the document.
    ///
    /// `indices` are 0-based positions in the **current** page order;
    /// duplicates and any ordering are accepted and normalized, because
    /// "delete the pages I selected" is the operation and a selection has
    /// no inherent order.
    ///
    /// ## What deletion is, and what it is not
    ///
    /// It is a **page-tree splice**: the page leaves its parent's
    /// `/Kids`, every ancestor's `/Count` drops, a node left empty is
    /// removed too, and every object the removed pages owned exclusively
    /// is freed (§7.5.4 type-0 entries, with the generation discipline
    /// [`crate::writer`] documents). Objects shared with a surviving page
    /// are untouched — the sweep is a reachability computation against
    /// the document *as it will be*, not a guess.
    ///
    /// It is **not redaction**. Under the default incremental save the
    /// removed page's bytes remain in the file by construction (§7.5.6
    /// appends; it does not erase), and `ARCHITECTURE.md` §5.7 records
    /// that a full rewrite is not sufficient either when the content sits
    /// in an object stream. Front ends must say so.
    ///
    /// ## `/PageLabels` is rewritten
    ///
    /// Acrobat leaves the label tree keyed to the old page indices, so a
    /// section after the deletion starts on the wrong page. pdfcer rewrites
    /// it in the same command under [`DeletedPageLabels::Renumber`]: each
    /// section keeps its first page and numbers on through what remains.
    /// [`EditSession::delete_pages_with_labels`] takes the alternative.
    ///
    /// ## Preseparated page sets are repaired, not just reported
    ///
    /// §14.11.4 lets one logical page be several page objects — one per
    /// printing plate — tied together by a `/SeparationInfo` dictionary
    /// whose `/Pages` arrays Table 364 requires to be **identical** across
    /// every member. Deleting one plate therefore falsifies every
    /// surviving plate's array. pdfcer rewrites them, and says which
    /// colorants left; see [`DeleteOutcome::separations`] for why this one
    /// class of broken reference is repaired when bookmarks are not.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`] — an enforced
    ///   certification signature (§12.8.4).
    /// - [`EditError::WouldRemoveEveryPage`] — §7.7.3.3 requires at least
    ///   one page.
    /// - [`EditError::PageOutOfRange`], [`EditError::PageTree`].
    pub fn delete_pages(&mut self, indices: &[usize]) -> Result<DeleteOutcome, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.page_ops_mut()
            .delete_pages_with(indices, SeparationPolicy::default())
    }

    /// [`EditSession::delete_pages`], with an explicit answer for
    /// preseparated page sets (§14.11.4).
    ///
    /// Exists so the policy is reachable before there is a settings store
    /// to reach it from: `delete_pages` delegates here with
    /// [`SeparationPolicy::Repair`], the documented default, and when
    /// operator settings land this is the entry point they drive. The
    /// split also keeps the common call site free of a parameter that is
    /// irrelevant to every document that is not preseparated.
    ///
    /// # Errors
    ///
    /// As [`EditSession::delete_pages`], plus
    /// [`EditError::SeparationSplit`] under
    /// [`SeparationPolicy::Refuse`] only.
    pub fn delete_pages_with(
        &mut self,
        indices: &[usize],
        separations: SeparationPolicy,
    ) -> Result<DeleteOutcome, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.page_ops_mut().delete_pages_with_labels(
            indices,
            separations,
            DeletedPageLabels::default(),
        )
    }

    /// [`EditSession::delete_pages_with`], with an explicit answer for the
    /// labels the remaining pages show ([`DeletedPageLabels`]). The
    /// `/PageLabels` tree (§12.4.2) is rewritten in the same command, so
    /// one undo restores it with the pages; a document without a tree is
    /// left without one.
    ///
    /// # Errors
    ///
    /// As [`EditSession::delete_pages_with`].
    pub fn delete_pages_with_labels(
        &mut self,
        indices: &[usize],
        separations: SeparationPolicy,
        labels: DeletedPageLabels,
    ) -> Result<DeleteOutcome, EditError> {
        Ok(pdfcer_pageops::verbs::delete_pages_with_labels(
            self.session,
            indices,
            separations,
            labels,
            |s| s.signing().signature_impact_of_save(SaveMode::Incremental),
        )?)
    }
}
