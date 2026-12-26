//! Placing an imported EMF ([`pdfcer_import::emf_import`]) as vector content:
//! [`EditSession::add_emf`] into the page content, [`EditSession::add_emf_stamp`]
//! as a `/Stamp` annotation's appearance.

use super::AnnotationsMut;
use super::{EditError, EditSession, MarkupOptions};
use pdfcer_import::emf_import::ImportedEmf;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

pub use pdfcer_import::verbs::place_emf::PlacedEmf;

/// Place-an-import verbs: EMF, SVG and page artwork.
pub type ImportMut<'a> = pdfcer_import::verbs::handle::ImportMut<'a, EditSession>;

impl EditSession {
    /// The EMF, SVG and page-artwork placing verbs.
    pub const fn import_mut(&mut self) -> ImportMut<'_> {
        ImportMut::new(self)
    }

    /// Moved: [`ImportMut::add_image`](crate::edit::ImportMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.import_mut().add_image(..); forwarder: gui"
    )]
    pub fn add_image(
        &mut self,
        spec: &pdfcer_import::image_author::NewImage<'_>,
    ) -> Result<pdfcer_import::image_author::ImageAuthorOutcome, EditError> {
        self.import_mut().add_image(spec)
    }

    /// Moved: [`ImportMut::add_emf`](crate::edit::ImportMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.import_mut().add_emf(..); forwarder: gui"
    )]
    pub fn add_emf(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
    ) -> Result<PlacedEmf, EditError> {
        self.import_mut().add_emf(page_index, rect, emf)
    }

    /// Moved: [`ImportMut::add_emf_on_layer`](crate::edit::ImportMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.import_mut().add_emf_on_layer(..); forwarder: gui"
    )]
    pub fn add_emf_on_layer(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
        layer: Option<ObjId>,
    ) -> Result<PlacedEmf, EditError> {
        self.import_mut()
            .add_emf_on_layer(page_index, rect, emf, layer)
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
