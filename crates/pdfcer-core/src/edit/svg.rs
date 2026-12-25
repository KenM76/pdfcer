//! Placing an imported SVG ([`pdfcer_import::svg_import`]) as vector content:
//! [`EditSession::add_svg`] into the page content, [`EditSession::add_svg_stamp`]
//! as a `/Stamp` annotation's appearance.

use super::AnnotationsMut;
use super::{EditError, EditSession, MarkupOptions};
use pdfcer_import::svg_import::ImportedSvg;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

pub use pdfcer_import::verbs::place_svg::PlacedSvg;

impl EditSession {
    /// Draw `svg` on page `page_index`, stretched to fill `rect`, as a
    /// Form XObject (ISO 32000-1 §8.10) invoked from a new content stream
    /// appended to the page (§7.8.2). One undo entry (`CommandKind::AddSvg`).
    ///
    /// The drawing stays vector: paths, gradients (shading patterns,
    /// §8.7.4.5), patterns (tiling patterns, §8.7.3), clips, masks and
    /// opacity (transparency groups and soft masks, §11.6). Embedded raster
    /// images become image XObjects. What could not be carried — text,
    /// filters, external images — is listed in [`PlacedSvg::notes`]; the
    /// caller discloses it.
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
    /// # fn demo(doc: Document) -> Result<(), Box<dyn std::error::Error>> {
    /// let svg = pdfcer_import::svg_import::import(
    ///     br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
    ///         <rect width="20" height="10" fill="red"/></svg>"#,
    /// )?;
    /// let mut session = EditSession::new(doc);
    /// let rect = Rect { llx: 72.0, lly: 72.0, urx: 272.0, ury: 172.0 };
    /// let placed = session.add_svg(0, rect, &svg)?;
    /// assert!(!placed.distorted);
    /// # Ok(())
    /// # }
    /// ```
    pub fn add_svg(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
    ) -> Result<PlacedSvg, EditError> {
        pdfcer_import::verbs::place_svg::add_svg(self, page_index, rect, svg)
    }

    /// [`Self::add_svg`], placing the drawing on `layer` (`Pass 509.0`).
    ///
    /// The drawing's content stream is wrapped in one `/OC /name BDC … EMC`
    /// section (ISO 32000-1 §8.11.3.2), binding `name` in the page's
    /// `/Properties` when the page has no name for the group yet. `layer:
    /// None` is exactly [`Self::add_svg`]. With a layer, the add is ONE undo
    /// entry, labelled as the add.
    ///
    /// # Errors
    ///
    /// Those of [`Self::add_svg`], and [`EditError::LayerNotFound`] before
    /// any write when `layer` is not registered in `/OCProperties /OCGs`.
    pub fn add_svg_on_layer(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
        layer: Option<ObjId>,
    ) -> Result<PlacedSvg, EditError> {
        self.on_layer_if(page_index, layer, |s| s.add_svg(page_index, rect, svg))
    }

    fn stamp_svg(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
        options: &MarkupOptions,
    ) -> Result<PlacedSvg, EditError> {
        pdfcer_import::verbs::place_svg::stamp_svg(self, page_index, rect, svg, |annot| {
            super::insert_markup_entries(annot, options);
        })
    }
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
    /// The [`MarkupOptions`] refusals; then as [`EditSession::add_svg`], except that
    /// the gate is the annotation one (`/P` 2 certification permits it).
    pub fn add_svg_stamp(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
        options: &MarkupOptions,
    ) -> Result<PlacedSvg, EditError> {
        options.validate()?;
        self.inner
            .session
            .on_layer_if(page_index, options.layer, |s| {
                s.stamp_svg(page_index, rect, svg, options)
            })
    }
}
