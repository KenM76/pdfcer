//! A page's annotation tab order, and copying pages to a clip.

use super::{PageOps, PageOpsMut};
use crate::edit::*;

impl<'a> PageOps<'a> {
    /// The order in which a reader visits this page's annotations
    /// (ISO 32000-1 §12.5.1; ISO 32000-2 §12.5.1 for `/A` and `/W`).
    ///
    /// Read-only. Nothing is written, nothing is staged, no command is
    /// recorded. See [`TabSequence`] for what comes back and
    /// [`TabOrderBasis`] for which of the six `/Tabs` states produced it.
    ///
    /// # What the standard defines, and what it leaves to pdfcer
    ///
    /// **Defined, and followed here:** `/A` visits every annotation in
    /// `/Annots` order; `/W` visits widgets in `/Annots` order first; `/R`
    /// visits *"rows running horizontally across the page"*, starting with
    /// *"the first annotation in the topmost row"*; `/C` visits *"columns
    /// running vertically up and down the page"*, starting with *"the one at
    /// the top of the first column"*; the direction within a row and the
    /// sequence of columns are determined by `/Direction` in the viewer
    /// preferences dictionary (§12.2), whose **`Default value: L2R`** is
    /// printed in Table 150 (1.7) / Table 147 (2.0) — so left-to-right is
    /// the standard's own default and not pdfcer choosing one; and those
    /// descriptions *"assume the page is being viewed in the orientation
    /// specified by the `Rotate` entry"*, while §12.5.3 says `/Rect`
    /// *"continues to describe the annotation's relationship with the
    /// unscaled, unrotated user space"* — which together are why the
    /// geometry is rotated before it is grouped.
    ///
    /// **Left open, and therefore pdfcer's own rule** — §12.5.1 names no
    /// corner, no grouping test, no tolerance and no tie-break, so what
    /// follows is a choice, disclosed in [`TabSequence::notes`] and not
    /// presented as a reading:
    ///
    /// 1. **The sort key is the rectangle's leading corner in the displayed
    ///    orientation** — its top edge for the down axis, its left edge for
    ///    the across axis (its *right* edge under `/R2L`), the upper-left corner
    ///    in the ordinary case: the only reference point either edition designates
    ///    for an annotation's position (§12.5.3, scoped there to `NoZoom`/`NoRotate`).
    /// 2. **Two annotations share a row when their top edges are within
    ///    [`EditSession::tab_row_tolerance`] of the row's FIRST member** — not of
    ///    each other. See `group_and_order` for why anchored rather
    ///    than chained.
    /// 3. **Ties break on the other axis, then on `/Annots` index.**
    ///
    /// # `/Rect` is normalised first
    ///
    /// §7.9.5 lets a producer write the corners in either order, so every
    /// rectangle goes through [`page_tree::Rect::from_corners`] before
    /// anything is compared. A `/Rect` of `[500 700 100 600]` sorts where it
    /// is drawn, not where its first coordinate pair says.
    ///
    /// # Every annotation a reader visits, not only the widgets
    ///
    /// §12.5.1 defines the order over the page's annotations and **does not
    /// exclude the non-widgets**, so neither does this: a `/Link` and a
    /// `/Text` note take their places in the rows alongside the form fields.
    /// A caller that wants only the tabbable fields filters a list it has;
    /// it cannot un-filter one it does not. Filtering before ordering would
    /// also change the answer under `/R` and `/C`, because which annotations
    /// fall into which row depends on which annotations are being grouped.
    ///
    /// Four kinds are nonetheless **left out of [`TabSequence::order`] and
    /// reported in [`TabSequence::excluded`]** — `Hidden`, `NoView` without
    /// `ToggleNoView`, `/TrapNet` and `/Popup`. That is not a filter over
    /// the tab order; it is the tab order. §12.5.3 says a `Hidden`
    /// annotation shall not *"interact with the user"*, and tabbing to one
    /// is interacting with it. [`TabExclusion`] carries each rule's source
    /// and its strength, because two of the four are read off a clause and
    /// two are pdfcer's reading. They take no part in forming rows either.
    ///
    /// **A caller building focus navigation owes one more step this verb
    /// cannot take for it:** the widgets of one radio group are several
    /// annotations and **one** tab stop — Acrobat moves between them with
    /// the arrow keys and past the whole group with Tab. That is a grouping
    /// of *fields*, not of annotations; [`forms::Field::widgets`] is what
    /// collapses it.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an index past the end of the page
    /// tree, and [`EditError::AnnotsNotAnArray`] for an `/Annots` that
    /// resolves to something other than an array. A malformed *entry* inside
    /// a well-formed array is never an error — it is counted in
    /// [`TabSequence::pinned`], or sorted last and disclosed, but the call
    /// still answers.
    pub fn page_tab_sequence(&self, page_index: usize) -> Result<TabSequence, EditError> {
        let s = self.session;
        Ok(pdfcer_pageops::verbs::page_tab_sequence(
            &s.core,
            page_index,
            s.tab_row_tolerance,
            s.widget_tab_tail,
        )?)
    }

    /// **Copy whole pages onto the clipboard** (`Pass 171.0`).
    ///
    /// # The clip IS a PDF, deliberately
    ///
    /// [`PageClip`](crate::pageops::PageClip) holds a real, openable PDF, not a
    /// private format: [`crate::pageops::extract`] builds it, [`PageOpsMut::insert_pages`]
    /// pastes it with all its disclosures, and a shell can hand it to any program.
    /// The cost is size (it carries a catalog and a page tree).
    ///
    /// # What travels, and what does not
    ///
    /// Everything the pages reach: content, resources, fonts, images,
    /// annotations, and the `/AcroForm` fields whose widgets are **entirely**
    /// on the copied pages. A field straddling a copied and an uncopied page
    /// is dropped and counted, because half a field is not a field.
    ///
    /// The **document-level** structures do not: the outline, named
    /// destinations, page labels, `/OCProperties`. `paste_pages` reports what
    /// that cost on arrival rather than here, because it is the destination
    /// that determines the damage.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an index the document does not have,
    /// and whatever `pageops::extract` raises — an object ceiling, a
    /// preseparated page set under a policy that refuses it.
    pub fn copy_pages(self, indices: &[usize]) -> Result<crate::pageops::PageClip, EditError> {
        let this = self.session;
        let count = this.page_slots()?.len();
        if let Some(&bad) = indices.iter().find(|i| **i >= count) {
            return Err(EditError::PageOutOfRange { index: bad, count });
        }
        let view = this.view();
        let (bytes, report) = crate::pageops::extract(&view, indices).map_err(EditError::PageOp)?;
        Ok(crate::pageops::PageClip::new(
            bytes,
            indices.len(),
            report.form_fields_dropped,
        ))
    }
}

impl PageOpsMut<'_> {
    /// Write (or remove) a page's `/Tabs` entry — the tab order the file
    /// states (ISO 32000-1 §7.7.3.3 Table 30; ISO 32000-2 Table 31 adds `A`
    /// and `W`). [`PageTabs::Absent`] removes the entry. Returns what the
    /// page stated before; an unchanged value records nothing.
    ///
    /// This is the explicit act [`EditSession::reorder_annotations`] deliberately
    /// does not perform: a reorder never writes `/Tabs`.
    ///
    /// # Refusals
    ///
    /// - `A`/`W` in a document below PDF 2.0: syntax the file's version does
    ///   not define.
    /// - A document declaring PDF/UA (XMP `pdfuaid:part`): part 1 permits
    ///   only `S`, part 2 `A`, `W` or `S` (ISO 14289-1 §7.18.3, ISO 14289-2
    ///   §8.9.3.3). `R`/`C` are refused on any page; removing the entry is
    ///   refused only on a page that has annotations, which is where the
    ///   rule applies. Detection is a byte scan of the metadata packet, as
    ///   for PDF/A; an undecodable packet counts as no claim.
    ///
    /// `/W` is legal but its tail is contested inside ISO 32000-2 (Table 31
    /// vs §12.5.1); [`PageTabs::array_order_governs`] reports `Widgets` for
    /// it so a caller can disclose that. `/Tabs` is not inheritable
    /// (§7.7.3.3), so only the page's own dictionary is written.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`].
    /// - [`EditError::PageOutOfRange`].
    /// - [`EditError::NotADictionary`] — the page object is not a dictionary.
    /// - [`EditError::TabsNeedPdf20`], [`EditError::TabsBreakPdfUa`],
    ///   [`EditError::TabsValueUndefined`].
    pub fn set_page_tabs(
        &mut self,
        page_index: usize,
        tabs: PageTabs,
    ) -> Result<PageTabs, EditError> {
        Ok(pdfcer_pageops::verbs::set_page_tabs(
            self.session,
            page_index,
            tabs,
            |s| pdfcer_preflight::claim::declared_pdfua_part(&s.view()),
        )?)
    }
}
