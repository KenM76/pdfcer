//! The import feature handle: place an imported EMF or SVG, or a page of
//! another document, as page content or a stamp.

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;
use pdfcer_model::view::DocumentView;

use super::place::PlaceHost;
use super::place_artwork::{self, PlacedPageContent, StampedPage};
use super::place_emf::{self, PlacedEmf};
#[cfg(feature = "svg")]
use super::place_svg::{self, PlacedSvg};
use crate::emf_import::ImportedEmf;
#[cfg(feature = "svg")]
use crate::svg_import::ImportedSvg;

/// Mutating import verbs over a session.
pub struct ImportMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> ImportMut<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: PlaceHost> ImportMut<'_, H> {
    /// Place page `source_page` of `source` on page `page_index` as a `/Stamp`
    /// annotation whose appearance is the imported page, scaled into `rect`.
    /// The scale, the distortion and what the source page left behind are
    /// disclosed on [`StampedPage`]; nothing is silent.
    ///
    /// # Errors
    ///
    /// `EditError::DocumentEncrypted` and the annotation certification gate;
    /// `EditError::PageOutOfRange`, `EditError::SourcePageOutOfRange`,
    /// `EditError::PageTree` and `EditError::VectorEditContent` as for
    /// [`Self::place_page_content`].
    pub fn place_page_artwork(
        &mut self,
        source: &DocumentView<'_>,
        source_page: usize,
        page_index: usize,
        rect: Rect,
    ) -> Result<StampedPage, H::Error> {
        place_artwork::stamp_page_artwork(self.session, source, source_page, page_index, rect)
    }

    /// Draw `emf` on page `page_index`, stretched to fill `rect`, as a Form
    /// XObject (ISO 32000-1 §8.10) invoked from a new content stream
    /// appended to the page (§7.8.2). One undo entry (`CommandKind::AddEmf`).
    ///
    /// The picture stays vector: paths, clips and text (in a standard-14
    /// substitute face, §9.6.2.2); bitmaps become image XObjects. What could
    /// not be carried is listed in `PlacedEmf::notes`; the caller
    /// discloses it. A caller wanting the aspect kept passes a `rect` of the
    /// `ImportedEmf::natural_size_pt` proportions.
    ///
    /// # Errors
    ///
    /// As `Self::add_image`: `EditError::ImageRectDegenerate`,
    /// `EditError::DocumentEncrypted`, the strict certification gate,
    /// `EditError::ObjectCreationWouldExposeHiddenObjects`,
    /// `EditError::PageOutOfRange`, `EditError::ObjectNumbersExhausted`.
    pub fn add_emf(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
    ) -> Result<PlacedEmf, H::Error> {
        place_emf::add_emf(self.session, page_index, rect, emf)
    }

    /// `Self::add_emf`, placing the drawing on `layer` (`Pass 509.0`).
    ///
    /// The drawing's content stream is wrapped in one `/OC /name BDC … EMC`
    /// section (ISO 32000-1 §8.11.3.2), binding `name` in the page's
    /// `/Properties` when the page has no name for the group yet. `layer:
    /// None` is exactly `Self::add_emf`. With a layer, the add is ONE undo
    /// entry, labelled as the add.
    ///
    /// # Errors
    ///
    /// Those of `Self::add_emf`, and `EditError::LayerNotFound` before
    /// any write when `layer` is not registered in `/OCProperties /OCGs`.
    pub fn add_emf_on_layer(
        &mut self,
        page_index: usize,
        rect: Rect,
        emf: &ImportedEmf,
        layer: Option<ObjId>,
    ) -> Result<PlacedEmf, H::Error> {
        self.session.on_layer_if(page_index, layer, |s| {
            place_emf::add_emf(s, page_index, rect, emf)
        })
    }

    /// Place one page of `source` into page `page_index`'s **content**: the
    /// same form XObject `Self::place_page_artwork` builds, drawn by a new
    /// content stream `q a 0 0 d e f cm /Name Do Q` appended to `/Contents`
    /// (§7.8.2) instead of becoming a stamp's appearance. One undo entry
    /// (`CommandKind::PlacePageContent`). Additive: the page's existing
    /// content streams stay byte-verbatim, and the form's own `/Resources`
    /// keep its names apart from the page's.
    ///
    /// The `cm` maps the source page's crop box onto `rect` with independent
    /// factors, as the stamp's §12.5.5 mapping does, so the result draws the
    /// same and `PlacedPageContent::distorted` discloses a stretch.
    /// Annotations and widgets on the source page are counted, not carried.
    ///
    /// # Errors
    ///
    /// - `EditError::ImageRectDegenerate` — `rect` has no area.
    /// - `EditError::DocumentEncrypted`, the certification gate and
    ///   `EditError::ObjectCreationWouldExposeHiddenObjects`, as every
    ///   content-authoring verb.
    /// - The source-page errors of `Self::place_page_artwork`:
    ///   `EditError::PageOutOfRange`, `EditError::SourcePageOutOfRange`,
    ///   `EditError::PageTree`, `EditError::VectorEditContent`.
    pub fn place_page_content(
        &mut self,
        source: &DocumentView<'_>,
        source_page: usize,
        page_index: usize,
        rect: Rect,
    ) -> Result<PlacedPageContent, H::Error> {
        place_artwork::place_page_content(self.session, source, source_page, page_index, rect)
    }
}

#[cfg(feature = "svg")]
impl<H: PlaceHost> ImportMut<'_, H> {
    /// Draw `svg` on page `page_index`, stretched to fill `rect`, as a
    /// Form XObject (ISO 32000-1 §8.10) invoked from a new content stream
    /// appended to the page (§7.8.2). One undo entry (`CommandKind::AddSvg`).
    ///
    /// The drawing stays vector: paths, gradients (shading patterns,
    /// §8.7.4.5), patterns (tiling patterns, §8.7.3), clips, masks and
    /// opacity (transparency groups and soft masks, §11.6). Embedded raster
    /// images become image XObjects. What could not be carried — text,
    /// filters, external images — is listed in `PlacedSvg::notes`; the
    /// caller discloses it.
    ///
    /// # Errors
    ///
    /// As `Self::add_image`: `EditError::ImageRectDegenerate`,
    /// `EditError::DocumentEncrypted`, the strict certification gate,
    /// `EditError::ObjectCreationWouldExposeHiddenObjects`,
    /// `EditError::PageOutOfRange`, `EditError::ObjectNumbersExhausted`.
    pub fn add_svg(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
    ) -> Result<PlacedSvg, H::Error> {
        place_svg::add_svg(self.session, page_index, rect, svg)
    }

    /// `Self::add_svg`, placing the drawing on `layer` (`Pass 509.0`).
    ///
    /// The drawing's content stream is wrapped in one `/OC /name BDC … EMC`
    /// section (ISO 32000-1 §8.11.3.2), binding `name` in the page's
    /// `/Properties` when the page has no name for the group yet. `layer:
    /// None` is exactly `Self::add_svg`. With a layer, the add is ONE undo
    /// entry, labelled as the add.
    ///
    /// # Errors
    ///
    /// Those of `Self::add_svg`, and `EditError::LayerNotFound` before
    /// any write when `layer` is not registered in `/OCProperties /OCGs`.
    pub fn add_svg_on_layer(
        &mut self,
        page_index: usize,
        rect: Rect,
        svg: &ImportedSvg,
        layer: Option<ObjId>,
    ) -> Result<PlacedSvg, H::Error> {
        self.session.on_layer_if(page_index, layer, |s| {
            place_svg::add_svg(s, page_index, rect, svg)
        })
    }
}
