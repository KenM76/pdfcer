//! Interpreter side of `PatternType 1` tiling patterns (ISO 32000-1
//! §8.7.3): run the cell's content stream into a raster, then tile it
//! through the path × clip mask. Geometry and ceilings: `crate::tiling`.

use pdfcer_model::content::ContentChunks;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object, Stream};
use tiny_skia::{FillRule, Mask, Path, Pixmap, Transform};

use super::{Interpreter, clamp_region, run_nested};
use crate::canvas::Canvas;
use crate::device_clip::FitMask;
use crate::display_list::PoisonReason;
use crate::gstate::{GraphicsState, Mat64};
use crate::limits_reached::Limit;
use crate::page_budget::NestedHold;
use crate::tiling::{self, CellPlan, PaintType, PlanRefusal, TilingPattern};

/// The note for a pattern cell drawn coarser to fit the cell cap.
const TILE_CELL_NOTE: &[u8] = b"ContentApproximated(tiling pattern cell drawn below device resolution to fit max_tile_cell_bytes; the whole pattern is drawn)";

/// Device-space bounds `(left, top, right, bottom)`, clamped to the canvas.
type Region = (i32, i32, i32, i32);

/// What one pattern paint covers: the area in user space, how it reaches
/// the device, and which colour half it paints.
pub(super) struct PatternArea<'p> {
    pub path: &'p Path,
    pub rule: FillRule,
    pub ctm: Transform,
    pub stroking: bool,
}

impl Interpreter<'_> {
    /// Paint `area` with the tiling pattern `stream` (Table 75). `id` is the
    /// pattern's object number, for the cycle guard. Returns whether
    /// anything was painted; every refusal is counted in
    /// `patterns_unpainted` with a note.
    pub(super) fn paint_tiling_pattern(
        &mut self,
        id: Option<ObjId>,
        stream: &Stream,
        name: &[u8],
        area: &PatternArea<'_>,
        canvas: &mut Canvas<'_>,
    ) -> bool {
        let pattern = match TilingPattern::parse(self.doc, &stream.dict) {
            Ok(p) => p,
            Err(why) => return self.tiling_refused(name, why),
        };
        if self.oc_hidden() || crate::profile::skip_paint() {
            return false;
        }
        // §8.7.2: pattern space → the parent stream's default space
        // (`/Matrix`) → device (`base_ctm`), whatever the CTM is now.
        let to_device = self.base_ctm64.to_f32().pre_concat(pattern.matrix);
        let plan = match tiling::plan_capped(&pattern, to_device, &self.policy.limits) {
            Ok(p) => p,
            Err(PlanRefusal::Degenerate) => {
                return self.tiling_refused(name, "non-invertible pattern matrix");
            }
            Err(PlanRefusal::TooManyCopies(n)) => {
                let why = format!("{n} /BBox copies per step exceed the ceiling");
                self.diag.limits_reached.mark(Limit::TileCopies);
                return self.tiling_refused(name, &why);
            }
        };
        let Some((mask, region)) = self.pattern_area_mask(area, canvas) else {
            return false;
        };
        if region.0 >= region.2 || region.1 >= region.3 {
            return false;
        }
        let job = TileJob {
            id,
            stream,
            pattern: &pattern,
            stroking: area.stroking,
            name,
            shape_only: false,
        };
        let to_device64 = Mat64::from_f32(pattern.matrix).post_concat(self.base_ctm64);
        if plan.reduced
            && let Some(offsets) = tiling::tiles_over(&pattern, to_device64, region)
        {
            return job.direct(self, to_device64, &offsets, region).is_some_and(
                |(raster, plan)| {
                    let shape = job.shape(self, canvas, |j, it| {
                        j.direct(it, to_device64, &offsets, region).map(|d| d.0)
                    });
                    let cells = (&raster, shape.as_ref());
                    self.composite_tiles(cells, &plan, &mask, region, area.stroking, canvas)
                },
            );
        }
        if plan.reduced {
            self.diag.content_approximated += 1;
            self.diag.cut(Limit::TileCellBytes, TILE_CELL_NOTE);
        }
        let key = job.key(self, &plan);
        let cell = match key.as_ref().and_then(|k| self.budget.tiles.get(k)) {
            Some(cell) => cell,
            None => {
                let Some(cell) = job.cell(self, &plan) else {
                    return false;
                };
                if let Some(key) = key {
                    self.budget.tiles.insert(key, &cell);
                }
                cell
            }
        };
        let shape = job.shape(self, canvas, |j, it| j.cell(it, &plan));
        let cells = (&cell, shape.as_ref());
        self.composite_tiles(cells, &plan, &mask, region, area.stroking, canvas)
    }

    fn tiling_refused(&mut self, name: &[u8], why: &str) -> bool {
        self.diag.color.patterns_unpainted += 1;
        self.diag.color.note(&format!(
            "scn /{}: tiling pattern not painted: {why}",
            String::from_utf8_lossy(name)
        ));
        false
    }

    /// Composite the tiled `cell` over `region`. Inside a knockout group
    /// the cell's opacity-free twin `shape` makes the pattern knock out by
    /// shape (§11.4.6) at the opacity the cell carries (§11.6.7); without
    /// one the cell layers over the group, a counted approximation.
    fn composite_tiles(
        &mut self,
        (cell, shape): (&Pixmap, Option<&Pixmap>),
        plan: &CellPlan,
        mask: &Mask,
        region: Region,
        stroking: bool,
        canvas: &mut Canvas<'_>,
    ) -> bool {
        // §11.6.7: the pattern composites as one group under the current
        // constant alpha.
        let alpha = if stroking {
            self.gs.current.stroke_alpha
        } else {
            self.gs.current.fill_alpha
        };
        let blend = self.gs.current.blend_mode;
        canvas.refuse(PoisonReason::TilingPattern);
        let (w, h) = (canvas.width(), canvas.height());
        let painted = if let (Some(shape), Some(k)) = (shape, canvas.knockout_mut()) {
            knockout_tiles(k, (cell, shape), plan, mask, (region, w, h), alpha, blend)
        } else if let Some(buf) = canvas.cmyk_mut() {
            let (w, h) = (buf.width(), buf.height());
            match Pixmap::new(w, h) {
                Some(mut scratch) => {
                    let ok = tiling::paint_tiled(
                        &mut scratch,
                        cell,
                        plan,
                        mask,
                        region,
                        alpha,
                        tiny_skia::BlendMode::SourceOver,
                    );
                    if ok {
                        let r = clamp_region(region, w, h);
                        buf.composite_srgb(&scratch, r, 1.0, element_blend(&self.gs.current));
                    }
                    ok
                }
                None => false,
            }
        } else if let Some(scratch) = canvas.export_scratch(self.gs.current.clip_ref().id) {
            tiling::paint_tiled(scratch, cell, plan, mask, region, alpha, blend)
        } else if let Some(dest) = canvas.pixmap_mut() {
            tiling::paint_tiled(dest, cell, plan, mask, region, alpha, blend)
        } else {
            false
        };
        if painted {
            self.diag.color.tiling_patterns_painted += 1;
        } else {
            self.diag.color.patterns_unpainted += 1;
        }
        painted
    }

    /// The area a pattern paints: the path's coverage multiplied by the
    /// clip in force (§8.5.4 NOTE 2: a clip only shrinks, so a coverage
    /// multiply is exact), and the device bounds outside which it is zero.
    pub(super) fn pattern_area_mask(
        &self,
        area: &PatternArea<'_>,
        canvas: &Canvas<'_>,
    ) -> Option<(Mask, Region)> {
        let mut mask = Mask::new(canvas.width(), canvas.height())?;
        mask.fill_path_fit(area.path, area.rule, self.edge_aa, area.ctm);
        if let Some(old) = self.gs.current.clip.as_deref() {
            for (n, o) in mask.data_mut().iter_mut().zip(old.data()) {
                *n = ((u16::from(*n) * u16::from(*o)) / 255) as u8;
            }
        }
        let b = area.path.clone().transform(area.ctm)?.bounds();
        #[allow(clippy::cast_precision_loss)]
        let (cl, ct, cr, cb) = self.gs.current.clip_bbox.unwrap_or((
            0.0,
            0.0,
            canvas.width() as f32,
            canvas.height() as f32,
        ));
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let region = (
            b.left().max(cl).floor().max(0.0) as i32,
            b.top().max(ct).floor().max(0.0) as i32,
            b.right().min(cr).ceil().min(canvas.width() as f32) as i32,
            b.bottom().min(cb).ceil().min(canvas.height() as f32) as i32,
        );
        Some((mask, region))
    }

    /// Stroke `path` with the stroking pattern: the stroke's outline
    /// (dashed first, when a dash is set) filled nonzero (§8.5.3.1: a
    /// stroke paints the area its outline encloses).
    pub(super) fn paint_pattern_stroke(
        &mut self,
        path: &Path,
        ctm: Transform,
        canvas: &mut Canvas<'_>,
    ) -> bool {
        if self.color.pattern(true).is_none() {
            return false;
        }
        let Some(outline) = crate::device_clip::stroke_outline(path, &self.stroke_params(), ctm)
        else {
            return false;
        };
        self.paint_with_pattern(&outline, FillRule::Winding, ctm, true, canvas)
    }
}

/// Fill a shading pattern's paint `area` with the shading's `/Background`, if
/// it has one, before the shading paints: the colour "shall be used, before
/// any painting operation involving the shading, to fill those portions of the
/// area to be painted that lie outside the bounds of the shading object" (ISO
/// 32000-1 §8.7.4.3 Table 78). Filling the whole area first is that row's NOTE
/// (paint twice). `sh` never calls this: it ignores `/Background`.
pub(super) fn paint_background(
    gs: &GraphicsState,
    edge_aa: bool,
    shading: &crate::shading::Shading,
    area: &PatternArea<'_>,
    canvas: &mut Canvas<'_>,
) {
    let Some(bg) = shading.background_rgb else {
        return;
    };
    let alpha = if area.stroking {
        gs.stroke_alpha
    } else {
        gs.fill_alpha
    };
    let mut brush = crate::canvas::BrushSpec::solid(bg, alpha, gs.blend_mode);
    brush.anti_alias = edge_aa;
    canvas.fill(area.path, &brush, area.rule, area.ctm, gs.clip_ref());
}

/// One tiling-pattern paint's fixed inputs: the pattern, its object
/// number (cycle guard and memo key), its resource name (notes) and which
/// colour half it paints.
#[derive(Clone, Copy)]
struct TileJob<'j> {
    id: Option<ObjId>,
    stream: &'j Stream,
    pattern: &'j TilingPattern,
    stroking: bool,
    name: &'j [u8],
    /// Run with [`crate::RenderPolicy::shape_only`]; never memoised.
    shape_only: bool,
}

impl TileJob<'_> {
    /// What the folded cell depends on, for the page's memo.
    fn key(&self, it: &Interpreter<'_>, plan: &CellPlan) -> Option<crate::tile_memo::TileKey> {
        let id = self.id.filter(|_| !self.shape_only)?;
        let own = self
            .stream
            .dict
            .get(b"Resources")
            .map(|o| it.doc.resolve(o))
            .and_then(Object::as_dict)
            .is_some();
        let resources: *const () = if own {
            std::ptr::null()
        } else {
            std::ptr::from_ref(it.resources).cast()
        };
        let colour =
            (self.pattern.paint_type == PaintType::Uncoloured).then_some(if self.stroking {
                it.gs.current.stroke_color
            } else {
                it.gs.current.fill_color
            });
        let subtractive = it.blend_space == crate::compositor::BlendSpace::Subtractive;
        Some(crate::tile_memo::TileKey::new(
            id,
            resources,
            plan,
            colour,
            subtractive,
        ))
    }

    /// The shape twin of a cell `draw` renders, when `canvas` is a
    /// knockout group: the same content drawn by `draw` shape-only.
    fn shape(
        &self,
        it: &mut Interpreter<'_>,
        canvas: &mut Canvas<'_>,
        draw: impl FnOnce(&Self, &mut Interpreter<'_>) -> Option<Pixmap>,
    ) -> Option<Pixmap> {
        canvas.knockout_mut()?;
        draw(
            &Self {
                shape_only: true,
                ..*self
            },
            it,
        )
    }

    /// Run the pattern's content stream into its `/BBox` raster and fold
    /// that into one period cell (§8.7.3.1, PM5), at the fine plan's
    /// resolution and then box-filtered when the plan has one.
    fn cell(&self, it: &mut Interpreter<'_>, plan: &CellPlan) -> Option<Pixmap> {
        let _nest = hold_nested_rasters(it, self.name, plan.pixels())?;
        let draw = plan.fine.as_deref().unwrap_or(plan);
        let Some(mut raster) = Pixmap::new(draw.bbox_px.0, draw.bbox_px.1) else {
            it.tiling_refused(self.name, "cell raster could not be allocated");
            return None;
        };
        let ctm = Mat64::from_f32(draw.bbox_ctm);
        let folded = self
            .run(it, ctm, None, &mut raster)
            .then(|| tiling::fold_cell(&raster, draw))
            .flatten()?;
        if plan.fine.is_none() {
            return Some(folded);
        }
        tiling::downsample(&folded, plan.cell.0, plan.cell.1)
    }

    /// Draw the `/BBox` copies at `offsets` straight into a raster over
    /// `region`, each clipped to its `/BBox` (§8.7.3.1), and return it as a
    /// one-copy plan whose shader places it back on the device. Used when
    /// the cell at device resolution passes [`tiling::MAX_CELL_PIXELS`]:
    /// only the visible copies are drawn, at full resolution.
    fn direct(
        &self,
        it: &mut Interpreter<'_>,
        to_device: Mat64,
        offsets: &[(f64, f64)],
        region: Region,
    ) -> Option<(Pixmap, CellPlan)> {
        #[allow(clippy::cast_sign_loss)]
        let (w, h) = ((region.2 - region.0) as u32, (region.3 - region.1) as u32);
        let _nest = hold_nested_rasters(it, self.name, 2 * u64::from(w) * u64::from(h))?;
        let Some(mut raster) = Pixmap::new(w, h) else {
            it.tiling_refused(self.name, "cell raster could not be allocated");
            return None;
        };
        let (l, t) = (f64::from(region.0), f64::from(region.1));
        let to_raster = to_device.post_concat(Mat64::from_row(1.0, 0.0, 0.0, 1.0, -l, -t));
        let [x0, y0, x1, y1] = self.pattern.bbox;
        let bbox =
            tiny_skia::Rect::from_ltrb(x0, y0, x1, y1).map(tiny_skia::PathBuilder::from_rect);
        for &(dx, dy) in offsets {
            let ctm = Mat64::from_row(1.0, 0.0, 0.0, 1.0, dx, dy).post_concat(to_raster);
            let clip = bbox
                .as_ref()
                .and_then(|b| clip_to(b, ctm.to_f32(), (w, h), it.edge_aa));
            if !self.run(it, ctm, clip, &mut raster) {
                return None;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let shader = Transform::from_translate(region.0 as f32, region.1 as f32);
        let plan = CellPlan {
            cell: (w, h),
            bbox_px: (w, h),
            copies: (1, 1),
            bbox_ctm: Transform::identity(),
            shader,
            reduced: false,
            fine: None,
        };
        Some((raster, plan))
    }

    /// Run the pattern's content stream into `raster` from a default
    /// graphics state over `ctm` and `clip`, behind the shared depth budget
    /// and cycle set (ARCHITECTURE.md §10.1). An uncoloured pattern starts
    /// in the `scn` colour with its own colour operators ignored (Table 75
    /// `PaintType 2`). `false` when refused or the content would not decode.
    fn run(
        &self,
        it: &mut Interpreter<'_>,
        ctm: Mat64,
        clip: Option<(Mask, (f32, f32, f32, f32))>,
        raster: &mut Pixmap,
    ) -> bool {
        if !it.budget.nesting_room() {
            it.diag.xobject_depth_overflows += 1;
            return it.tiling_refused(self.name, "nested past the thread's stack");
        }
        if self.id.is_some_and(|id| it.active.contains(&id)) {
            return it.tiling_refused(self.name, "the pattern paints itself");
        }
        let doc = it.doc;
        let content = doc.stream_raw(self.stream).and_then(|raw| {
            let mut chunks =
                ContentChunks::from_graph(doc, &self.stream.dict, raw).keep_damaged_prefix();
            chunks.prime().ok().map(|()| chunks)
        });
        let Some(content) = content else {
            return it.tiling_refused(self.name, "content stream would not decode");
        };
        // Table 75 requires `/Resources`; a pattern without one borrows the
        // resources it was named from rather than painting nothing.
        let resources = self
            .stream
            .dict
            .get(b"Resources")
            .map(|o| doc.resolve(o))
            .and_then(Object::as_dict)
            .unwrap_or(it.resources);
        let mut initial = GraphicsState::default_with_ctm64(ctm);
        if let Some((mask, bbox)) = clip {
            initial.clip = Some(std::sync::Arc::new(mask));
            initial.clip_bbox = Some(bbox);
        }
        let colour_source = (self.pattern.paint_type == PaintType::Uncoloured).then(|| {
            let colour = if self.stroking {
                it.gs.current.stroke_color
            } else {
                it.gs.current.fill_color
            };
            initial.fill_color = colour;
            initial.stroke_color = colour;
            crate::type3::GlyphColorSource::ShapeOnly
        });
        let mut active = it.active.clone();
        active.extend(self.id);
        let nested = run_nested(
            doc,
            content.into(),
            resources,
            it.page_resources,
            it.fonts,
            initial,
            &mut Canvas::paint(raster),
            it.depth + 1,
            active,
            it.cancel,
            it.budget,
            crate::RenderPolicy {
                shape_only: self.shape_only || it.policy.shape_only,
                ..it.policy
            },
            false,
            it.blend_space,
            colour_source,
            crate::color::ColorState::new(),
        );
        it.diag.merge(nested);
        true
    }
}

/// Hold `pixels` of RGBA rasters (four bytes each) for a pattern's cell
/// while its content runs, against the render's memory budget
/// ([`crate::RenderOptions::decode_limits`]) shared by every nested stream
/// open at once: a chain of nested patterns is bounded by the memory it
/// pins, not by a count. `None`, refused and noted, when there is no room.
fn hold_nested_rasters<'a>(
    it: &mut Interpreter<'a>,
    name: &[u8],
    pixels: u64,
) -> Option<NestedHold<'a>> {
    let budget = it.budget;
    let memory = it.policy.decode_limits.memory_budget;
    let hold = budget.hold_nested(pixels.saturating_mul(4), memory);
    if hold.is_none() {
        it.tiling_refused(name, "tiling patterns nested past the memory budget");
    }
    hold
}

/// Tile `cell` and its `shape` twin over `region` of a `w × h` knockout
/// group and composite them as one element at opacity `alpha`.
fn knockout_tiles(
    k: &mut crate::canvas::KnockoutTarget,
    (cell, shape): (&Pixmap, &Pixmap),
    plan: &CellPlan,
    mask: &Mask,
    (region, w, h): (Region, u32, u32),
    alpha: f32,
    blend: tiny_skia::BlendMode,
) -> bool {
    let (Some(mut colour), Some(mut cover)) = (Pixmap::new(w, h), Pixmap::new(w, h)) else {
        return false;
    };
    let over = tiny_skia::BlendMode::SourceOver;
    let ok = tiling::paint_tiled(&mut colour, cell, plan, mask, region, 1.0, over)
        && tiling::paint_tiled(&mut cover, shape, plan, mask, region, 1.0, over);
    if ok {
        let blend = crate::compositor::blend_from_tiny_skia(blend)
            .unwrap_or(crate::compositor::Blend::Normal);
        k.element_with_shape(clamp_region(region, w, h), (&colour, &cover), alpha, blend);
    }
    ok
}

/// The current `/BM` of `g` as the compositor's blend, for a paint bridged
/// into a subtractive group buffer (§11.3.5: the blend mode applies to
/// every painted element, whatever the route).
pub(super) fn element_blend(g: &crate::gstate::GraphicsState) -> crate::compositor::Blend {
    g.nonseparable.map_or_else(
        || {
            crate::compositor::blend_from_tiny_skia(g.blend_mode)
                .unwrap_or(crate::compositor::Blend::Normal)
        },
        crate::compositor::Blend::NonSeparable,
    )
}

/// The `/BBox` clip of one directly drawn copy: its coverage on a `size`
/// raster through `ctm`, and the device bounds of that coverage.
fn clip_to(
    bbox: &Path,
    ctm: Transform,
    size: (u32, u32),
    aa: bool,
) -> Option<(Mask, (f32, f32, f32, f32))> {
    let mut mask = Mask::new(size.0, size.1)?;
    mask.fill_path_fit(bbox, FillRule::Winding, aa, ctm);
    let b = bbox.clone().transform(ctm)?.bounds();
    #[allow(clippy::cast_precision_loss)]
    let (w, h) = (size.0 as f32, size.1 as f32);
    let bounds = (
        b.left().clamp(0.0, w),
        b.top().clamp(0.0, h),
        b.right().clamp(0.0, w),
        b.bottom().clamp(0.0, h),
    );
    Some((mask, bounds))
}
