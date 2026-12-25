//! Placing one page of another document onto a page of this one, as a Form
//! XObject (§8.10) carrying the source page's content and its own
//! `/Resources`: [`EditSession::place_page_artwork`] as a `/Stamp`
//! annotation's appearance, [`EditSession::place_page_content`] as page
//! content.

use super::{EditError, EditSession, PlacedArtwork};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::view::DocumentView;

pub use pdfcer_import::verbs::place_artwork::PlacedPageContent;

impl EditSession {
    /// Place one page's **artwork** onto a page of this document as a
    /// `/Stamp` annotation whose appearance is that page, imported as a form
    /// XObject.
    ///
    /// # Why an annotation rather than page content
    ///
    /// This is what Acrobat does, and it is what an operator expects a stamp
    /// to be: selectable, movable, deletable, flattenable, and **the page's
    /// own content stream is never touched** (R47). Placing the same artwork
    /// as page content is [`Self::place_page_content`].
    ///
    /// # Why the artwork stays VECTOR
    ///
    /// Rendering the source page and placing a raster through
    /// [`Self::add_image`] was rejected: a bitmap is not what Acrobat writes,
    /// the operator's documents are CAD drawings where a raster does not
    /// survive zooming, and a resolution would have been chosen for them.
    ///
    /// # What is imported, and what is deliberately not
    ///
    /// **Imported:** the source page's content streams (decoded and
    /// concatenated as Table 30 concatenates them) and its resolved
    /// `/Resources`, deep-copied at fresh object numbers through the same
    /// importer `insert_pages` uses. Its `/Group` travels too when it has one
    /// (§8.10.2 Table 96).
    ///
    /// **Not imported:** the source page's ANNOTATIONS and form-field
    /// widgets. They live beside the content, and Adobe's `Dynamic.pdf`
    /// stamps carry AcroForm calculation machinery whose widgets would arrive
    /// as orphans. Both are COUNTED in [`PlacedArtwork`].
    ///
    /// ⚠ **A dynamic stamp therefore places its DESIGN-TIME text.** Its words
    /// come from JavaScript Acrobat runs at placement.
    /// `stamp_file::StampEntry::dynamic` tells a caller which stamps those
    /// are.
    ///
    /// # Resource-name collisions: there are none, by construction
    ///
    /// A form XObject carries **its own** `/Resources` (§8.10.2 Table 96), so
    /// the imported artwork's `/F1` and the target page's `/F1` never meet.
    /// [`PlacedArtwork::resources_renamed`] is always `0`, reported rather
    /// than omitted so "none happened" is distinguishable from "not
    /// reported".
    ///
    /// # Scaling is the annotation appearance algorithm's, and it is disclosed
    ///
    /// The form's `/BBox` is the source page's **crop box** with an identity
    /// `/Matrix`, and §12.5.5's appearance algorithm maps it onto `rect` with
    /// **independent** horizontal and vertical factors, so a non-matching
    /// aspect ratio stretches by definition (Acrobat's drag-placement lands
    /// in the same algorithm). [`PlacedArtwork::scale_x`],
    /// [`PlacedArtwork::scale_y`] and [`PlacedArtwork::distorted`] disclose
    /// it (rule 4).
    ///
    /// # No `/Name`, and the gap that is deliberately still open
    ///
    /// §12.5.6.12's `/Name` is a closed vocabulary of standard stamp names
    /// and imported artwork matches none of them, so none is written (Table
    /// 181 marks it optional). ⚠ Whether Acrobat writes something there for
    /// a CUSTOM stamp is an open GAP (R250): settling it needs a PDF with a
    /// custom stamp placed and saved by Acrobat (Reader can make one).
    ///
    /// # Errors
    ///
    /// - [`EditError::DocumentEncrypted`] and the annotation certification
    ///   gate, exactly as every other annotation-authoring verb.
    /// - [`EditError::PageOutOfRange`] — `page_index` is not a page of THIS
    ///   document.
    /// - [`EditError::SourcePageOutOfRange`] — `source_page` is not a page of
    ///   the source; its own variant because a shell shows the two mistakes
    ///   in different places.
    /// - [`EditError::PageTree`] — the source's page tree will not walk.
    /// - [`EditError::VectorEditContent`] — the source page's content streams
    ///   will not decode.
    pub fn place_page_artwork(
        &mut self,
        source: &DocumentView<'_>,
        source_page: usize,
        page_index: usize,
        rect: Rect,
    ) -> Result<PlacedArtwork, EditError> {
        let p = pdfcer_import::verbs::place_artwork::stamp_page_artwork(
            self,
            source,
            source_page,
            page_index,
            rect,
        )?;
        Ok(PlacedArtwork {
            annot_id: p.annot_id,
            form_id: p.form_id,
            rect: p.rect,
            scale_x: p.scale_x,
            scale_y: p.scale_y,
            distorted: p.distorted,
            objects_imported: p.objects_imported,
            resources_renamed: 0,
            source_annotations_ignored: p.source_annotations_ignored,
            source_widgets_ignored: p.source_widgets_ignored,
            transparency_group_carried: p.transparency_group_carried,
        })
    }

    /// Place one page of `source` into page `page_index`'s **content**: the
    /// same form XObject [`Self::place_page_artwork`] builds, drawn by a new
    /// content stream `q a 0 0 d e f cm /Name Do Q` appended to `/Contents`
    /// (§7.8.2) instead of becoming a stamp's appearance. One undo entry
    /// (`CommandKind::PlacePageContent`). Additive: the page's existing
    /// content streams stay byte-verbatim, and the form's own `/Resources`
    /// keep its names apart from the page's.
    ///
    /// The `cm` maps the source page's crop box onto `rect` with independent
    /// factors, as the stamp's §12.5.5 mapping does, so the result draws the
    /// same and [`PlacedPageContent::distorted`] discloses a stretch.
    /// Annotations and widgets on the source page are counted, not carried.
    ///
    /// # Errors
    ///
    /// - [`EditError::ImageRectDegenerate`] — `rect` has no area.
    /// - [`EditError::DocumentEncrypted`], the certification gate and
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`], as every
    ///   content-authoring verb.
    /// - The source-page errors of [`Self::place_page_artwork`]:
    ///   [`EditError::PageOutOfRange`], [`EditError::SourcePageOutOfRange`],
    ///   [`EditError::PageTree`], [`EditError::VectorEditContent`].
    pub fn place_page_content(
        &mut self,
        source: &DocumentView<'_>,
        source_page: usize,
        page_index: usize,
        rect: Rect,
    ) -> Result<PlacedPageContent, EditError> {
        pdfcer_import::verbs::place_artwork::place_page_content(
            self,
            source,
            source_page,
            page_index,
            rect,
        )
    }
}
