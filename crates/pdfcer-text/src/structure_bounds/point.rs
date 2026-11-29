//! [`StructureTree::element_at`]: the structure element whose content
//! paints at a page point.

use std::collections::HashMap;

use pdfcer_model::content::ContentStream;
use pdfcer_model::page_tree;
use pdfcer_model::view::DocumentView;

use super::hit::{Owner, Probe, rect_distance};
use super::walk::{self, SeqKey};
use crate::structure_tree::{StructKid, StructureTree};
use crate::text_extract::{ContentStreamRef, ExtractError};

/// The element [`StructureTree::element_at`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ElementHit {
    /// Index into [`StructureTree::elements`]: the element whose own kid is
    /// the content item (an ancestor owns it too).
    pub element: usize,
    /// `true` when the element's content is under the point; `false` when
    /// it is the nearest content within the tolerance.
    pub exact: bool,
    /// Distance from the point to that content, in default user-space
    /// units (0 when exact).
    pub distance: f64,
}

/// What [`StructureTree::element_at`] found at a point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct PointQuery {
    /// The owning element; `None` when nothing tagged paints at (or, with
    /// no exact paint, near) the point.
    pub hit: Option<ElementHit>,
    /// The topmost paint at the point (or the nearest, with no exact
    /// paint) belongs to no element: untagged content, an artifact, or a
    /// marked-content sequence the tree does not reference. `hit` is then
    /// `None`.
    pub untagged: bool,
    /// The page walk stopped at its operation budget or could not read the
    /// page's content: paint after that point was not seen.
    pub incomplete: bool,
}

impl StructureTree {
    /// The element whose content paints at (`x`, `y`) on `page` (0-based),
    /// in default user space. `view` must be the view the tree was read
    /// from.
    ///
    /// The topmost paint wins: content is painted in order and later paint
    /// covers earlier (ISO 32000-1 §8.2), and an `/OBJR` annotation's
    /// `/Rect` covers the page content (§12.5). With no paint under the
    /// point, the nearest within `tolerance` user-space units is returned
    /// with [`ElementHit::exact`] `false`.
    ///
    /// Coverage is geometric: a fill by its winding rule, a stroke within
    /// half its width of the path (joins, caps and dashes not modelled), an
    /// image its transformed unit square, `sh` its clip, text its glyph
    /// cells. Clips are approximated by their bounding rectangles. A
    /// sequence's glyphs take their place in the paint order at each of
    /// that sequence's text-showing operators; untagged text does not cover
    /// other paint.
    ///
    /// # Errors
    ///
    /// [`ExtractError::PageTree`] when the page tree cannot be walked.
    /// A page out of range gives an empty [`PointQuery`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// use pdfcer_model::document::Document;
    /// use pdfcer_text::structure_tree::read_structure_tree;
    /// use pdfcer_text::text_extract::ExtractOptions;
    ///
    /// let doc = Document::from_bytes(std::fs::read("tagged.pdf")?)?;
    /// let tree = read_structure_tree(&doc.view(), &ExtractOptions::default())?;
    /// let q = tree.element_at(&doc.view(), 0, 72.0, 700.0, 4.0)?;
    /// if let Some(hit) = q.hit {
    ///     let near = if hit.exact { "" } else { " (nearest)" };
    ///     println!("{}{near}", tree.elements[hit.element].resolved_type);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn element_at(
        &self,
        view: &DocumentView<'_>,
        page: usize,
        x: f64,
        y: f64,
        tolerance: f64,
    ) -> Result<PointQuery, ExtractError> {
        let pages = page_tree::pages_in(view)?;
        let Some(pg) = pages.get(page) else {
            return Ok(PointQuery::default());
        };
        if let Some(hit) = self.annotation_at(page, x, y, 0.0) {
            return Ok(PointQuery {
                hit: Some(hit),
                ..PointQuery::default()
            });
        }
        let probe = Probe::new(x, y, tolerance, self.glyph_cells(page));
        let (probe, incomplete) = match ContentStream::from_page(view, pg) {
            Ok(content) => {
                let (bounds, probe) = walk::probe_page(view, pg, &content, probe);
                (probe, bounds.budget_exhausted)
            }
            Err(_) => (probe, true),
        };
        let (owner, exact, distance) = match (probe.top, probe.near) {
            (Some(o), _) => (o, true, 0.0),
            (None, Some((d, o))) => (o, false, d),
            (None, None) => {
                let hit = self.annotation_at(page, x, y, tolerance);
                return Ok(PointQuery {
                    hit,
                    incomplete,
                    ..PointQuery::default()
                });
            }
        };
        let hit = self.element_owning(page, owner).map(|element| ElementHit {
            element,
            exact,
            distance,
        });
        Ok(PointQuery {
            hit,
            untagged: hit.is_none(),
            incomplete,
        })
    }

    /// Glyph cells on `page` per marked-content sequence.
    fn glyph_cells(&self, page: usize) -> HashMap<SeqKey, Vec<page_tree::Rect>> {
        let mut out: HashMap<SeqKey, Vec<page_tree::Rect>> = HashMap::new();
        let runs = self
            .text
            .pages
            .iter()
            .filter(|p| p.page_index == page)
            .flat_map(|p| p.runs.iter());
        for run in runs {
            let Some(mcid) = run.mcid else {
                continue;
            };
            let key = (run.mcid_stream.unwrap_or(ContentStreamRef::Page), mcid);
            out.entry(key)
                .or_default()
                .extend(run.glyphs.iter().map(|g| g.cell()));
        }
        out
    }

    /// The element with an `/OBJR` kid on `page` whose `/Rect` is within
    /// `reach` of the point; the closest, later elements winning a tie.
    fn annotation_at(&self, page: usize, x: f64, y: f64, reach: f64) -> Option<ElementHit> {
        let mut best: Option<ElementHit> = None;
        for (element, e) in self.elements.iter().enumerate() {
            for kid in &e.kids {
                let StructKid::Object {
                    page_index: Some(p),
                    rect: Some(r),
                    ..
                } = kid
                else {
                    continue;
                };
                let d = rect_distance(*r, (x, y));
                if *p == page && d <= reach && best.is_none_or(|b| d <= b.distance) {
                    best = Some(ElementHit {
                        element,
                        exact: d <= 0.0,
                        distance: d,
                    });
                }
            }
        }
        best
    }

    /// The element whose own kid is the content `owner` names.
    fn element_owning(&self, page: usize, owner: Owner) -> Option<usize> {
        self.elements.iter().position(|e| {
            e.kids.iter().any(|kid| match (kid, owner) {
                (
                    StructKid::MarkedContent {
                        page_index: Some(p),
                        stream,
                        mcid,
                        ..
                    },
                    Owner::Seq((s, m)),
                ) => *p == page && *stream == s && *mcid == m,
                (
                    StructKid::Object {
                        page_index: Some(p),
                        object,
                        ..
                    },
                    Owner::Object(id),
                ) => *p == page && *object == id,
                _ => false,
            })
        })
    }
}
