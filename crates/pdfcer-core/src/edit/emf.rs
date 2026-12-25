//! Placing an imported EMF ([`pdfcer_import::emf_import`]) as vector content:
//! [`EditSession::add_emf`] into the page content, [`EditSession::add_emf_stamp`]
//! as a `/Stamp` annotation's appearance.

use super::AnnotationsMut;
use super::{EditError, EditSession, MarkupOptions};
use pdfcer_import::emf_import::ImportedEmf;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

pub use pdfcer_import::verbs::place_emf::PlacedEmf;

impl EditSession {
    /// Draw `emf` on page `page_index`, stretched to fill `rect`, as a Form
    /// XObject (ISO 32000-1 §8.10) invoked from a new content stream
    /// appended to the page (§7.8.2). One undo entry (`CommandKind::AddEmf`).
    ///
    /// The picture stays vector: paths, clips and text (in a standard-14
    /// substitute face, §9.6.2.2); bitmaps become image XObjects. What could
    /// not be carried is listed in [`PlacedEmf::notes`]; the caller
    /// discloses it. A caller wanting the aspect kept passes a `rect` of the
    /// [`ImportedEmf::natural_size_pt`] proportions.
    ///
    /// # Errors
    ///
    /// As [`Self::add_image`]: [`EditError::ImageRectDegenerate`],
    /// [`EditError::DocumentEncrypted`], the strict certification gate,
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    /// [`EditError::PageOutOfRange`], [`EditError::ObjectNumbersExhausted`].
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_model::document::Document;
    /// # use pdfcer_model::page_tree::Rect;
    /// # fn demo(doc: Document, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    /// let emf = pdfcer_import::emf_import::import(bytes)?;
    /// let (w, h) = emf.natural_size_pt();
    /// let mut session = EditSession::new(doc);
    /// let rect = Rect { llx: 72.0, lly: 72.0, urx: 72.0 + w, ury: 72.0 + h };
    /// let placed = session.add_emf(0, rect, &emf)?;
    /// println!("{}", placed.summary());
    /// # Ok(())
    /// # }
    /// ```
    pub fn add_emf(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
    ) -> Result<PlacedEmf, EditError> {
        pdfcer_import::verbs::place_emf::add_emf(self, page_index, rect, emf)
    }

    /// [`Self::add_emf`], placing the drawing on `layer` (`Pass 509.0`).
    ///
    /// The drawing's content stream is wrapped in one `/OC /name BDC … EMC`
    /// section (ISO 32000-1 §8.11.3.2), binding `name` in the page's
    /// `/Properties` when the page has no name for the group yet. `layer:
    /// None` is exactly [`Self::add_emf`]. With a layer, the add is ONE undo
    /// entry, labelled as the add.
    ///
    /// # Errors
    ///
    /// Those of [`Self::add_emf`], and [`EditError::LayerNotFound`] before
    /// any write when `layer` is not registered in `/OCProperties /OCGs`.
    pub fn add_emf_on_layer(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
        layer: Option<ObjId>,
    ) -> Result<PlacedEmf, EditError> {
        self.on_layer_if(page_index, layer, |s| s.add_emf(page_index, rect, emf))
    }

    fn stamp_emf(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
        options: &MarkupOptions,
    ) -> Result<PlacedEmf, EditError> {
        pdfcer_import::verbs::place_emf::stamp_emf(self, page_index, rect, emf, |annot| {
            super::insert_markup_entries(annot, options);
        })
    }
}

impl AnnotationsMut<'_> {
    /// Place `emf` as a `/Stamp` annotation (§12.5.6.12) whose `/AP /N` is
    /// the picture's Form XObject, stretched to `rect` by the §12.5.5
    /// appearance algorithm. One undo entry (`CommandKind::AddAnnotation`).
    ///
    /// `options` supplies `/CA`, the note (`/Contents`, `/T`, `/M`) and the
    /// layer, as on every markup verb.
    ///
    /// # Errors
    ///
    /// The [`MarkupOptions`] refusals; then as [`EditSession::add_emf`], except that
    /// the gate is the annotation one (`/P` 2 certification permits it).
    pub fn add_emf_stamp(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
        options: &MarkupOptions,
    ) -> Result<PlacedEmf, EditError> {
        options.validate()?;
        self.inner
            .session
            .on_layer_if(page_index, options.layer, |s| {
                s.stamp_emf(page_index, rect, emf, options)
            })
    }
}
