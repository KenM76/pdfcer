//! Placing an imported SVG ([`pdfcer_import::svg_import`]) as vector content:
//! [`ImportMut::add_svg`](crate::edit::ImportMut::add_svg) into the page content, [`EditSession::add_svg_stamp`]
//! as a `/Stamp` annotation's appearance.

use super::AnnotationsMut;
use super::{EditError, EditSession, MarkupOptions};
use pdfcer_import::svg_import::ImportedSvg;
use pdfcer_model::page_tree::Rect;

pub use pdfcer_import::PlacedSvg;

fn stamp_svg(
    session: &mut EditSession,
    page_index: usize,
    rect: Rect,
    svg: &ImportedSvg,
    options: &MarkupOptions,
) -> Result<PlacedSvg, EditError> {
    pdfcer_import::verbs::place_svg::stamp_svg(session, page_index, rect, svg, |annot| {
        super::insert_markup_entries(annot, options);
    })
}

impl AnnotationsMut<'_> {
    /// Place `svg` as a `/Stamp` annotation (§12.5.6.12) whose `/AP /N` is
    /// the drawing's Form XObject, stretched to `rect` by the §12.5.5
    /// appearance algorithm. No `/Name`: the face matches no standard stamp.
    /// One undo entry (`CommandKind::AddAnnotation`).
    ///
    /// `options` supplies `/CA`, the note (`/Contents`, `/T`, `/M`) and the
    /// layer, as on every markup verb.
    ///
    /// # Errors
    ///
    /// The [`MarkupOptions`] refusals; then as [`ImportMut::add_svg`](crate::edit::ImportMut::add_svg), except that
    /// the gate is the annotation one (`/P` 2 certification permits it).
    pub fn add_svg_stamp(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
        options: &MarkupOptions,
    ) -> Result<PlacedSvg, EditError> {
        options.validate()?;
        crate::edit::content_mark::on_layer_if(self.inner.session, page_index, options.layer, |s| {
            stamp_svg(s, page_index, rect, svg, options)
        })
    }
}
