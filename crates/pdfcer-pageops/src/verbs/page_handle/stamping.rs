//! Page stamping on [`PageOpsMut`]: Bates labels, headers and footers, and
//! printer's marks.

use pdfcer_pagemarks::bates::{BatesOutcome, BatesRemoval, BatesStamp};
use pdfcer_pagemarks::printer_marks::{PrinterMarks, PrinterMarksOutcome};
use pdfcer_pagemarks::running_text::{RunningText, RunningTextOutcome};

use super::{PageHost, PageOpsMut};

impl<H: PageHost> PageOpsMut<'_, H> {
    /// **Add printer's marks** to the selected pages: each page's media and
    /// crop box grow past its trim box by the marks band, its content is
    /// clipped to its bleed box, and the marks are drawn in the band
    /// (ISO 32000-1 §14.11.2).
    ///
    /// The `/TrimBox`, `/BleedBox` and `/ArtBox` are written as they
    /// resolved, so the finished page still trims where it did. A page with
    /// no `/TrimBox` takes its crop box as the trim, reported in
    /// [`PrinterMarksOutcome::trim_assumed`]. The page's own content streams
    /// are byte-identical; a clip stream goes before them and the marks
    /// stream after. One [`CommandKind::AddPrinterMarks`] undo entry.
    ///
    /// # Errors
    ///
    /// Checked before anything is written: the [`Self::stamp_bates`] session
    /// refusals; `EditError::PrinterMarks` for no marks, a bad size, an
    /// unencodable label or an empty selection; `EditError::PageOutOfRange`.
    pub fn add_printer_marks(
        &mut self,
        marks: &PrinterMarks,
    ) -> Result<PrinterMarksOutcome, H::Error> {
        Ok(crate::verbs::add_printer_marks(self.session, marks)?)
    }

    /// **Clear page content**: remove every page's `/Contents` and every
    /// annotation whose `/Subtype` name `keep_annotation` rejects. Returns
    /// how many annotations were removed.
    ///
    /// A page with no `/Contents` is empty (ISO 32000-1 §7.7.3.3 Table 30),
    /// so a shell can print "form fields only" with print-time decoration:
    /// clear with a widgets-only predicate, then `decorate_for_print`, then
    /// render with page content on. The decoration is then the only page
    /// content and the kept annotations the only annotations. `/Resources`
    /// and the page boxes are kept, and a removed annotation is only
    /// unlinked from `/Annots`.
    ///
    /// Meant for a session that is printed and then dropped. One
    /// `CommandKind::ClearPageContent` undo entry; nothing is recorded when
    /// no page changes.
    ///
    /// # Errors
    ///
    /// The [`Self::stamp_running_text`] session refusals (encrypted against
    /// content changes, certified, hidden objects), checked before any
    /// write, and a page-tree read failure.
    pub fn clear_page_content(
        &mut self,
        keep_annotation: impl Fn(&[u8]) -> bool,
    ) -> Result<usize, H::Error> {
        Ok(crate::verbs::clear_page_content(
            self.session,
            keep_annotation,
        )?)
    }

    /// **Stamp a header or footer line** on the selected pages, as page
    /// content marked `/Artifact << /Type /Pagination /Subtype /Header >>`
    /// (or `/Footer`; ISO 32000-1 §14.8.2.2 Table 330).
    ///
    /// `{page}` and `{pages}` in the text are filled per page (1-based page
    /// number, page count). Drawn as [`Self::stamp_bates`] draws a label:
    /// Helvetica, black, upright on the displayed page, the page's own
    /// content streams byte-identical. One [`super::CommandKind::StampRunningText`]
    /// undo entry.
    ///
    /// # Errors
    ///
    /// Checked before anything is written: the [`Self::stamp_bates`] session
    /// refusals; `EditError::RunningText` for empty or unencodable text,
    /// bad geometry, an empty selection, or a filled line wider than the
    /// room its position has on a page (as for [`Self::stamp_bates`]);
    /// `EditError::PageOutOfRange`.
    pub fn stamp_running_text(
        &mut self,
        stamp: &RunningText,
    ) -> Result<RunningTextOutcome, H::Error> {
        Ok(crate::verbs::stamp_running_text(self.session, stamp)?)
    }

    /// **Bates-number pages**: stamp `first`, `first + 1`, … on the selected
    /// pages in document order, as page content.
    ///
    /// Each label is Helvetica (standard 14, not embedded) in black, placed by
    /// [`pdfcer_pagemarks::bates::label_matrix`] so it reads upright at `stamp.position`
    /// on the displayed page whatever its `/Rotate`. It is marked
    /// `/Artifact << /Type /Pagination /Subtype /Bates >>` (ISO 32000-2
    /// §14.8.2.2.2 Table 363), so text extraction and accessibility tools
    /// can tell it from the page's own text.
    ///
    /// The page's existing content is wrapped, not rewritten, whenever it
    /// could leave graphics state in effect ([`page_tree::OverlayAppend`]),
    /// so a transformation the page leaves behind cannot move the label
    /// (§8.4.2); each label stream is its own `q … Q`. Existing content
    /// streams stay byte-identical. The font is added to the page's
    /// `/Resources` under an unused name, materialising inherited resources
    /// onto the page (§7.7.3.4).
    ///
    /// Lands as one [`CommandKind::StampBates`] undo entry. A page already
    /// carrying a Bates label gets a second one; to replace a set, call
    /// [`Self::remove_bates`] first.
    ///
    /// # Errors
    ///
    /// Checked before anything is written, so a refusal leaves the session
    /// unchanged:
    /// - `EditError::DocumentEncrypted`, a certification forbidding page
    ///   changes, or `EditError::ObjectCreationWouldExposeHiddenObjects`;
    /// - `EditError::Bates` for a bad numbering, margin or size, an empty
    ///   page selection, a last number wider than the digit count, or a
    ///   label wider than the room its position has on its page (displayed
    ///   width less `margin`; the whole width when centred);
    /// - `EditError::PageOutOfRange` for a page past the end.
    pub fn stamp_bates(
        &mut self,
        stamp: &BatesStamp,
        first: u64,
    ) -> Result<BatesOutcome, H::Error> {
        Ok(crate::verbs::stamp_bates(self.session, stamp, first)?)
    }

    /// **Remove Bates labels** that [`Self::stamp_bates`] wrote from the
    /// selected pages (`None`: every page).
    ///
    /// A label is recognised only by the exact stream `stamp_bates` writes,
    /// so another producer's Bates numbers, and text that merely looks like
    /// one, are never touched. Every other `/Contents` entry is kept in
    /// order, verbatim, except that an overlay wrapper left with nothing
    /// after it is removed too ([`page_tree::remove_overlays`]). The
    /// label's font resource entry is dropped when no remaining stream on the
    /// page names it. The removed objects become unreferenced; an incremental
    /// save still carries them in the earlier revision.
    ///
    /// Lands as one [`CommandKind::RemoveBates`] undo entry, or none when no
    /// selected page carries a label (the result is then empty).
    ///
    /// # Errors
    ///
    /// Checked before anything is written: `EditError::DocumentEncrypted`,
    /// a certification forbidding page changes, or
    /// `EditError::PageOutOfRange` for a page past the end.
    pub fn remove_bates(&mut self, pages: Option<&[usize]>) -> Result<BatesRemoval, H::Error> {
        Ok(crate::verbs::remove_bates(self.session, pages)?)
    }
}
