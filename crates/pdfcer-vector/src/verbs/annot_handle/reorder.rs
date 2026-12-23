//! Reordering annotations on a page.

use super::*;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
    /// Put a page's annotations — its `/Annots` array — in a new order,
    /// **moving the references and nothing else**, with three disclosed
    /// exceptions the standard's own `shall`s impose.
    ///
    /// `new_order` lists, in the wanted order, the object id of every
    /// indirect entry the page's `/Annots` currently holds, each exactly
    /// once. The verb rewrites the array so those references appear in that
    /// order. No annotation dictionary is read, written, recreated or
    /// re-registered: a widget keeps its id, its `/Parent` chain, its `/AA`
    /// triggers and its place in `/AcroForm /Fields`, because none of those
    /// live in the array being permuted.
    ///
    /// # Why this verb exists — `/Annots` order and the tab order
    ///
    /// ISO 32000-1 §7.7.3.3 Table 30 defines the page's `/Tabs` entry and
    /// §12.5.1 its values; ISO 32000-2 Table 31 adds `/A`, under which the
    /// `/Annots` array order **is** the tab order. When `/Tabs` is absent —
    /// nearly every page in the wild — **neither edition states any tab
    /// order at all** (no default on the row, no fallback sentence; see the
    /// spec corpus `iso32000__ref__annots_array_order.md` `TAB-N1`), and
    /// readers in practice fall back to the array. So "drag this field above
    /// that one in the tab order" is, at the file level, "swap two references
    /// in one array": one permutation, one undo entry, as
    /// [`crate::edit::PageOpsMut::reorder_pages`]. Cut-and-paste or delete-and-re-add would
    /// lose properties and the object id.
    ///
    /// # Why ids and not indices
    ///
    /// [`crate::edit::PageOpsMut::reorder_pages`] takes indices because a page has no other
    /// stable name. Annotations do — and the index a shell holds is almost
    /// never a raw `/Annots` index: [`pdfcer_annot::annot::page_annotations`] skips
    /// null and non-dictionary entries, so its positions and the array's
    /// diverge on exactly the malformed files where a wrong guess costs
    /// most. An id is checked against the array rather than trusted.
    ///
    /// # What is validated, and what is pinned
    ///
    /// `new_order` must be a permutation of the page's **indirect** entries:
    /// same ids, each once — [`EditError::AnnotsNotAPermutation`] otherwise,
    /// naming the missing, unknown and repeated ids. An array that lists one
    /// object twice is refused as [`EditError::AnnotsDuplicateReference`]
    /// rather than silently de-duplicated.
    ///
    /// Entries that are *not* references — a dictionary written directly
    /// into the array, a stray number — have no id to be named by. They stay
    /// at the index they had, and the reference entries are laid into the
    /// remaining slots in the order given. Their count is disclosed as
    /// [`AnnotsReorder::pinned`], because a list that "did not fully take"
    /// must say so rather than be discovered by tabbing.
    ///
    /// # The three `shall`s a permutation can break, and what is done
    ///
    /// None of them lives in the annotation clause, and all three fail
    /// silently — §7.3.10 turns the damage into `null`, never an error.
    ///
    /// 1. **A `/TrapNet` annotation shall be the last element** (§12.5.6.21,
    ///    restated §14.11.6.2 with the reason: the trap network prints after
    ///    everything else). It is **pinned** to its slot and is not part of
    ///    the permutation. A caller may list it — only as the **last** id,
    ///    which is accepted and dropped — or omit it; listing it anywhere
    ///    else is [`EditError::TrapNetMustStayLast`]. Disclosed as
    ///    [`AnnotsReorder::trap_net_pinned`].
    /// 2. **`/AnnotStates` is an index-parallel array to `/Annots`** (Table
    ///    366 / 2.0 Table 403: *"shall be listed in the same order as the
    ///    annotations in the page's `Annots` array"*, the trap network's own
    ///    entry excluded). It lives in the `/TrapNet` dictionary, so honouring
    ///    it means writing that one annotation — the first exception to "no
    ///    annotation dictionary is written", and the one that keeps a
    ///    prepress staleness check comparing the right states. A present
    ///    array of the wrong length is refused as
    ///    [`EditError::AnnotStatesMismatch`]. Disclosed as
    ///    [`AnnotsReorder::annot_states_permuted`].
    /// 3. **A `/GoToE` target dictionary's `/A` may be a zero-based index
    ///    into this page's `/Annots`** (Table 202 / 2.0 Table 205). Every
    ///    such integer in the document whose `/P` names this page is
    ///    **re-indexed** to the annotation's new position — the second
    ///    exception, and a pure re-index: the smallest change under rule 3
    ///    that keeps an attachment link pointing where its author aimed it.
    ///    Counted in [`AnnotsReorder::goto_e_targets_reindexed`].
    ///
    /// # What is NOT done, deliberately
    ///
    /// **`/Tabs` is read, not written.** The page's entry is reported as
    /// [`AnnotsReorder::tabs`], and under `/R`, `/C` or `/S` the caller is
    /// told that array order is not what a reader tabs by — but the entry
    /// itself is left alone. Writing `/Tabs /A` would state the operator's
    /// order in the file, and that is a change to the page dictionary with
    /// standards consequences of its own: `/A` is a PDF 2.0 value, so
    /// writing it into a 1.x file is a version defect (§7.5.2); and PDF/UA-1
    /// (ISO 14289-1 §7.18.3) requires `/S` on every annotated page, so the
    /// same write turns a conforming document into a non-conforming one.
    /// (PDF/UA-2 §8.9.3.3 permits `A`, `W` or `S`; PDF/A says nothing.)
    /// Recording the order is therefore a separate, explicit act with its
    /// own verb, [`crate::edit::PageOpsMut::set_page_tabs`], not a side effect of a drag — which is also what the parity
    /// reference does: Acrobat's manual tab order is an `/Annots` permutation
    /// with no `/Tabs` written.
    ///
    /// Nothing in the structure tree, `/AcroForm /Fields` or `/CO` is
    /// touched: §14.8.2.3.2 makes logical order independent of array order,
    /// `/Fields` carries no ordering semantics, and `/CO` is calculation
    /// order — sorting it would change arithmetic, not tabbing.
    ///
    /// # One command
    ///
    /// However many entries moved, this is one undo entry — `ARCHITECTURE.md`
    /// §11.3's *"reordering 50 pages in one drag"* case, one level down. An
    /// order identical to the current one records nothing and returns
    /// `moved == 0`.
    ///
    /// # The three shapes of `/Annots`
    ///
    /// Same handling as the append path: an **inline** array is rewritten in
    /// the page dictionary; an **indirect** array owned by this page alone is
    /// rewritten in place, page dictionary untouched; an indirect array
    /// **shared** with another page is copied and this page repointed
    /// ([`AnnotsReorder::array_copied`]), so the other page's order is not
    /// changed behind its back. A page with no `/Annots` has nothing to
    /// reorder: an empty `new_order` succeeds with `entries == 0`, anything
    /// else is not a permutation of nothing.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`].
    /// - [`EditError::PageOutOfRange`].
    /// - [`EditError::AnnotsNotAnArray`] — `/Annots` is present but neither
    ///   an array nor a reference to one.
    /// - [`EditError::AnnotsDuplicateReference`].
    /// - [`EditError::AnnotsNotAPermutation`].
    /// - [`EditError::TrapNetMustStayLast`].
    /// - [`EditError::AnnotStatesMismatch`].
    pub fn reorder_annotations(
        &mut self,
        page_index: usize,
        new_order: &[ObjId],
    ) -> Result<AnnotsReorder, H::Error> {
        pdfcer_annot::verbs::reorder_annotations(self.session, page_index, new_order)
            .map_err(H::Error::from)
    }
}
