//! The `gs /SMask` soft mask (ISO 32000-1 §11.6.5): the mask group run
//! into a page-sized buffer and reduced to per-pixel coverage, and on an
//! export recording also recorded as a [`MaskSource`].

use std::sync::Arc;

use pdfcer_function::function::PdfFunction;
use pdfcer_ink::fused::FusedMulAdd;
use pdfcer_model::content::ContentChunks;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use tiny_skia::{FillRule, Mask, Pixmap};

use super::{Diagnostics, Interpreter, matrix_entry64, rect_entry, run_nested};
use crate::canvas::Canvas;
use crate::color::ColorSpace;
use crate::compositor::BlendSpace;
use crate::display_list::Op;
use crate::exact_over;
use crate::gstate::{GraphicsState, Rgb};
use crate::mask_memo::MaskKey;
use crate::mask_source::MaskSource;
use crate::page_budget::{PageBudget, Refusal};
use crate::pixel_runs::{RUN, flat};

/// A built soft mask, and on an export recording what it was built from.
pub(super) type BuiltMask = crate::mask_memo::Built;

/// The mask group's `/Group /CS`, resolved once for its blending space and
/// its `/BC`.
enum GroupCs {
    /// No `/CS` entry (Required for a mask group, Table 147).
    Missing,
    /// A `/CS` the colour-space loader could not resolve.
    Unloadable,
    /// The resolved space.
    Loaded(Arc<ColorSpace>),
}

impl GroupCs {
    /// The blending space; additive when there is no usable `/CS`.
    fn blend_space(&self) -> BlendSpace {
        match self {
            Self::Loaded(sp) => BlendSpace::of(sp),
            Self::Missing | Self::Unloadable => BlendSpace::Additive,
        }
    }
}

/// The mask group's stream, read once for both runs of it.
struct MaskGroup<'g> {
    id: Option<ObjId>,
    dict: &'g Dict,
    raw: &'g [u8],
    resources: &'g Dict,
    space: BlendSpace,
}

/// Paints an image XObject, lifting the graphics-state soft mask for
/// the duration when the image carries its own `/SMask`: that entry
/// "shall override the current soft mask in the graphics state"
/// (ISO 32000-1 §11.6.5.3, Table 89).
///
/// A clip set while the mask was in force cannot be separated from it,
/// so there the image stays under both and a note says so.
pub(super) fn draw_xobject_image(
    it: &mut Interpreter<'_>,
    dict: &Dict,
    raw: &[u8],
    canvas: &mut Canvas<'_>,
    id: Option<ObjId>,
) {
    let own = dict
        .get(b"SMask")
        .is_some_and(|o| matches!(it.doc.resolve(o), Object::Stream(_)));
    let gs = &mut it.gs.current;
    let mut masked = None;
    if own && gs.soft_mask.is_some() {
        match (&gs.clip_before_smask, gs.clips_since_smask) {
            (Some(before), 0) => masked = Some(std::mem::replace(&mut gs.clip, before.clone())),
            _ => it.diag.note(
                b"image /SMask under a gs /SMask with an intervening clip; \
                  both masks applied",
            ),
        }
    }
    super::image_blend::draw(
        it,
        dict,
        raw,
        canvas,
        (crate::image::ImageOrigin::XObject, id),
    );
    if let Some(clip) = masked {
        it.gs.current.clip = clip;
    }
}

impl Interpreter<'_> {
    /// Build the soft mask a `gs` `/SMask` dictionary describes, or
    /// [`None`] if it cannot be built.
    ///
    /// * **§11.5.3** — a `/Luminosity` mask composites its group `/G`
    ///   over a fully opaque backdrop of `/BC`, `C = (1 − α_g)·BC +
    ///   α_g·C_g`, then takes `0.30 R + 0.59 G + 0.11 B` of it (NOTE 3:
    ///   device weights, no gamma). The group itself is isolated (Table
    ///   147 makes its `/CS` Required), so `/BC` is the backdrop of the
    ///   group, never of the objects inside it.
    /// * **Table 144** — `/BC` defaults to black *as a colour*: all-zero
    ///   components are black in RGB and Gray but white in `DeviceCMYK`.
    ///   `/TR` is applied last, once, to the one scalar; a function that
    ///   is not one-in one-out is counted
    ///   ([`Diagnostics::soft_mask_transfer_ignored`]) and the mask used
    ///   untransformed.
    /// * **§11.6.5.2** — outside the `/BBox` the value is `TR(lum(BC))`
    ///   or `TR(0)`: the group paints nothing there, so the composite
    ///   gives it without a case of its own. The mask's space is
    ///   `/Matrix` × the CTM when `gs` runs, which building it here, in
    ///   the `gs` handler, makes true by construction.
    pub(super) fn build_soft_mask(
        &mut self,
        sm: &Dict,
        canvas: &mut Canvas<'_>,
    ) -> Option<BuiltMask> {
        let doc = self.doc;
        let luminosity = match doc.resolve(sm.get(b"S")?) {
            Object::Name(n) if n.as_bytes() == b"Luminosity" => true,
            Object::Name(n) if n.as_bytes() == b"Alpha" => false,
            _ => return None,
        };
        let id = sm.get(b"G")?.as_reference();
        if recursion_refused(self.budget.nesting_room(), &self.active, &mut self.diag, id) {
            return None;
        }
        let transfer = self.mask_transfer(sm);
        let Object::Stream(stream) = doc.resolve(sm.get(b"G")?) else {
            return None;
        };
        let g_dict = stream.dict.clone();
        let raw = doc.stream_raw(stream)?;
        let mut content = ContentChunks::from_graph(doc, &g_dict, raw).keep_damaged_prefix();
        content.prime().ok()?;
        let resources = self.mask_resources(&g_dict);
        let cs = self.mask_group_cs(&g_dict, resources);
        let backdrop = luminosity.then(|| self.soft_mask_backdrop(&cs, sm));
        let inherited = std::ptr::eq(resources, self.inherited_resources());
        let key = mask_key(
            id,
            sm,
            inherited.then_some(resources),
            self.gs.current.ctm64,
            canvas,
        );
        if let Some(built) = key.as_ref().and_then(|k| self.budget.masks.get(k)) {
            return Some(built);
        }
        let group = MaskGroup {
            id,
            dict: &g_dict,
            raw,
            resources,
            space: cs.blend_space(),
        };
        if buffer_refused(self.budget, &mut self.diag, canvas) {
            return None;
        }
        let mut buf = Pixmap::new(canvas.width(), canvas.height())?;
        // The `/BBox` clip is built on the buffer's own canvas: on a
        // recording canvas it would become a clip definition the buffer's
        // paint never consults.
        if let Some(inner) = self.mask_group_state(&g_dict, &mut Canvas::paint(&mut buf)) {
            let nested = self.run_mask_group(&group, content, inner, &mut Canvas::paint(&mut buf));
            self.diag.merge(nested);
        }
        composite_over_backdrop(&mut buf, backdrop);
        let table = transfer.as_deref().map(|f| self.diag.transfer_table(f));
        let mask = mask_from_buffer(&buf, luminosity, table.as_ref())?;
        let source = self.record_mask_group(&group, canvas).map(|ops| {
            Arc::new(MaskSource {
                ops,
                luminosity,
                backdrop: backdrop.map_or([0.0; 3], |c| [c.red(), c.green(), c.blue()]),
                transfer,
                subtractive: group.space == BlendSpace::Subtractive,
            })
        });
        let built = (mask, source);
        if let Some(key) = key {
            self.budget.masks.insert(key, &built);
        }
        Some(built)
    }

    /// `/TR` as a one-in one-out function; `None` for `/Identity`, an
    /// absent entry, or (counted) anything else.
    fn mask_transfer(&mut self, sm: &Dict) -> Option<Arc<PdfFunction>> {
        let doc = self.doc;
        let obj = sm.get(b"TR")?;
        match doc.resolve(obj) {
            Object::Null => return None,
            Object::Name(n) if n.as_bytes() == b"Identity" => return None,
            _ => {}
        }
        let f = PdfFunction::load(doc, obj)
            .ok()
            .filter(|f| f.inputs() == 1 && f.outputs() == 1);
        if f.is_none() {
            self.diag.soft_mask_transfer_ignored += 1;
            self.diag
                .note(b"gs /SMask /TR: not a one-in one-out function; mask used untransformed");
        }
        f.map(|f| Arc::new(f.with_max_ps_steps(self.policy.limits.ps_steps())))
    }

    /// The group's own `/Resources`, else the resources the `gs` ran
    /// under.
    fn mask_resources<'g>(&self, g_dict: &'g Dict) -> &'g Dict
    where
        Self: 'g,
    {
        match g_dict
            .get(b"Resources")
            .map(|o| self.doc.resolve(o))
            .and_then(Object::as_dict)
            .filter(|d| !d.is_empty())
        {
            Some(own) => own,
            None => self.inherited_resources(),
        }
    }

    /// The group's own `/Group /CS` (Table 147: Required, the group being
    /// rootless), through the loader the paint path uses.
    fn mask_group_cs(&mut self, g_dict: &Dict, resources: &Dict) -> GroupCs {
        let doc = self.doc;
        let Some(cs) = g_dict
            .get(b"Group")
            .map(|o| doc.resolve(o))
            .and_then(Object::as_dict)
            .and_then(|g| g.get(b"CS"))
        else {
            return GroupCs::Missing;
        };
        crate::color::resolve_object(doc, doc.resolve(cs), resources, 0, &mut self.diag.color)
            .map_or(GroupCs::Unloadable, GroupCs::Loaded)
    }

    /// The group's initial state: §11.6.6's defaults (Normal, alpha 1,
    /// no mask, so the mask is not applied to its own construction), the
    /// CTM at `gs` time, then `/Matrix`, then the `/BBox` clip in that
    /// space (§8.10.2 (b)). `None` for a degenerate `/BBox`, which paints
    /// nothing.
    fn mask_group_state(
        &mut self,
        g_dict: &Dict,
        canvas: &mut Canvas<'_>,
    ) -> Option<GraphicsState> {
        let doc = self.doc;
        // At deep zoom the group inherits the `f64` CTM (§11.6.5.2's group
        // is painted in the current user space) and its /BBox clip is laid
        // relative to the pixmap origin.
        let ctm64 = self.gs.current.ctm64;
        let mut inner = if ctm64.needs_precise_paths() {
            GraphicsState::default_with_ctm64(ctm64)
        } else {
            GraphicsState::default_with_ctm(self.gs.current.ctm)
        };
        if let Some(m) = matrix_entry64(doc, g_dict) {
            inner.set_ctm64(m.post_concat(inner.ctm64));
        }
        if let Some(rect) = rect_entry(doc, g_dict, b"BBox") {
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                return None;
            }
            let (path, form_ctm) = crate::deep_zoom::rect_path(rect, inner.ctm64, inner.ctm)?;
            super::clip_under_mask::intersect(
                &mut inner,
                &path,
                FillRule::Winding,
                form_ctm,
                canvas,
                &mut self.clip_cache,
                self.edge_aa,
            );
        }
        Some(inner)
    }

    /// Run the mask group's content onto `canvas` from `inner`.
    fn run_mask_group(
        &mut self,
        g: &MaskGroup<'_>,
        content: ContentChunks<'_>,
        inner: GraphicsState,
        canvas: &mut Canvas<'_>,
    ) -> Diagnostics {
        run_nested(
            self.doc,
            content.into(),
            g.resources,
            self.page_resources,
            self.fonts,
            inner,
            canvas,
            self.depth + 1,
            // A real copy of the recursion guard, holding the group too, so
            // a form or mask group reached through its own soft mask is
            // caught.
            self.active.iter().copied().chain(g.id).collect(),
            self.cancel,
            self.budget,
            self.policy,
            false,
            g.space,
            None,
            crate::color::ColorState::new(),
        )
    }

    /// On an export recording, the mask group recorded as ops beside the
    /// page, its diagnostics discarded (the paint run counted them).
    fn record_mask_group(&mut self, g: &MaskGroup<'_>, canvas: &mut Canvas<'_>) -> Option<Vec<Op>> {
        if !canvas.records_export() {
            return None;
        }
        let Some(inner) = self.mask_group_state(g.dict, canvas) else {
            return Some(Vec::new());
        };
        let mut content = ContentChunks::from_graph(self.doc, g.dict, g.raw).keep_damaged_prefix();
        content.prime().ok()?;
        canvas.record_aside(|c| {
            let _ = self.run_mask_group(g, content, inner, c);
        })
    }

    /// The opaque backdrop colour a `/Luminosity` mask composites over:
    /// `/BC` in the group's colour space (§11.6.5.2, Table 144), black when
    /// absent or unreadable.
    ///
    /// A device, `CalGray`, `CalRGB` or `ICCBased` `/CS` converts `/BC`
    /// exactly as an `sc` in that space paints: the profile's display route,
    /// else [`ColorSpace::to_rgb`]. The mask group runs from a fresh
    /// graphics state (§11.6.5.2), so the ICC intent is the initial
    /// `RelativeColorimetric` (§8.6.5.8), not the page's `ri`. `DeviceCMYK`
    /// keeps the `cmyk_intent` table every `k` uses.
    ///
    /// A missing, unloadable or non-blending `/CS` (§11.3.4 forbids `Lab`,
    /// `Indexed`, `Separation`, `DeviceN` and `Pattern`) falls back to
    /// reading `/BC` by component count, with a diagnostic naming which.
    fn soft_mask_backdrop(&mut self, cs: &GroupCs, sm: &Dict) -> tiny_skia::Color {
        let doc = self.doc;
        let black = tiny_skia::Color::BLACK;
        let Some(arr) = sm
            .get(b"BC")
            .map(|o| doc.resolve(o))
            .and_then(Object::as_array)
        else {
            return black;
        };
        #[allow(clippy::cast_possible_truncation)] // Colour components.
        let comps: Vec<f32> = arr
            .iter()
            .filter_map(|o| doc.resolve(o).as_number())
            .map(|v| v as f32)
            .collect();
        if comps.is_empty() {
            return black;
        }
        let rgb = match cs {
            GroupCs::Loaded(space) if is_blending_space(space) => {
                self.backdrop_in_space(space, &comps)
            }
            other => {
                self.diag.tolerated += 1;
                self.diag.note(fallback_note(other));
                self.backdrop_by_count(&comps)
            }
        };
        let Some(Rgb { r, g, b }) = rgb else {
            return black;
        };
        tiny_skia::Color::from_rgba(r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), 1.0)
            .unwrap_or(black)
    }

    /// `/BC` converted through the group's own space, as an `sc` there
    /// paints; `None` (black, diagnosed) when its length is not the space's
    /// component count (Table 144: "n numbers").
    fn backdrop_in_space(&mut self, space: &ColorSpace, comps: &[f32]) -> Option<Rgb> {
        if comps.len() != space.components() {
            self.diag.tolerated += 1;
            self.diag
                .note(b"gs /SMask /BC length does not match the group /CS - assuming black");
            return None;
        }
        let conv = crate::icc::Conversion::new(
            pdfcer_color::color::RenderingIntent::RelativeColorimetric,
            self.policy.black_point_compensation,
        )
        .preserving_cmyk(self.policy.preserve_calibrated_cmyk);
        self.display_managed_rgb_of(space, comps, conv)
            .or_else(|| space.to_rgb(comps, self.policy.cmyk_intent, &mut self.diag.color))
    }

    /// The fallback with no usable `/CS`: one component is gray, three RGB,
    /// four CMYK (so `[0 0 0 1]` is black and `[0 0 0 0]` white).
    fn backdrop_by_count(&mut self, comps: &[f32]) -> Option<Rgb> {
        let rgb = match *comps {
            [v] => Rgb::from_gray(v),
            [r, g, b] => Rgb::from_rgb(r, g, b),
            [c, m, y, k] => Rgb::from_cmyk(self.policy.cmyk_intent, c, m, y, k),
            _ => {
                self.diag.tolerated += 1;
                self.diag
                    .note(b"gs /SMask /BC with unhandled component count - assuming black");
                return None;
            }
        };
        Some(rgb)
    }
}

/// The diagnostic for a `/BC` read by component count.
fn fallback_note(cs: &GroupCs) -> &'static [u8] {
    match cs {
        GroupCs::Missing => b"gs /SMask /BC without group /CS (Required, Table 147)",
        GroupCs::Unloadable => b"gs /SMask /BC: group /CS unloadable - read by component count",
        GroupCs::Loaded(_) => {
            b"gs /SMask /BC: group /CS is not a blending space (11.3.4) - read by component count"
        }
    }
}

/// §11.3.4: a blending colour space is a device, `CalGray`, `CalRGB` or
/// `ICCBased` space; `Lab`, `Indexed`, `Separation`, `DeviceN` and
/// `Pattern` "shall not be used".
fn is_blending_space(space: &ColorSpace) -> bool {
    !matches!(
        space,
        ColorSpace::Lab { .. }
            | ColorSpace::Indexed { .. }
            | ColorSpace::Separation { .. }
            | ColorSpace::DeviceN { .. }
            | ColorSpace::Pattern { .. }
    )
}

/// §11.5.3's outer composite, `C = (1 − α_g)·BC + α_g·C_g`: the group's
/// buffer drawn `SourceOver` onto one filled with `/BC`. An alpha mask has
/// no backdrop colour, so `None` leaves the buffer alone.
fn composite_over_backdrop(buf: &mut Pixmap, backdrop: Option<tiny_skia::Color>) {
    let Some(colour) = backdrop else { return };
    let base = colour.premultiply().to_color_u8();
    let base = [base.red(), base.green(), base.blue(), base.alpha()];
    for block in exact_over::pixels_mut(buf).chunks_mut(RUN) {
        // A mask group seldom reaches most of the page.
        if block.iter().fold(0, |any, px| any | px[3]) == 0 {
            block.fill(base);
            continue;
        }
        for px in block {
            *px = match px[3] {
                0 => base,
                u8::MAX => *px,
                _ => exact_over::over(base, exact_over::unit(*px)),
            };
        }
    }
}

/// A composited mask-group buffer as per-pixel coverage: luminosity of the
/// un-premultiplied colour, or alpha, then `/TR` through `table`.
fn mask_from_buffer(buf: &Pixmap, luminosity: bool, table: Option<&[u8; 256]>) -> Option<Mask> {
    let mut mask = Mask::new(buf.width(), buf.height())?;
    let data = mask.data_mut();
    // A mask is mostly runs of one colour, so the previous pixel's answer is
    // kept; the first pixel is always computed.
    let mut last = None;
    for (at, out) in data.chunks_mut(RUN).enumerate() {
        let span = at * RUN..at * RUN + out.len();
        if let (Some((seen, value)), Some(px)) = (last, flat(buf, &span))
            && seen == px
        {
            out.fill(value);
            continue;
        }
        let Some(pixels) = buf.pixels().get(span) else {
            continue;
        };
        for (out, px) in out.iter_mut().zip(pixels) {
            if let Some((seen, value)) = last
                && seen == *px
            {
                *out = value;
                continue;
            }
            let a = f32::from(px.alpha()) / 255.0;
            let v = if !luminosity {
                a
            } else if a <= 0.0 {
                0.0
            } else {
                let c = |v: u8| f32::from(v) / 255.0 / a;
                0.30_f32.fused(
                    c(px.red()),
                    0.59_f32.fused(c(px.green()), 0.11 * c(px.blue())),
                )
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped first.
            let q = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            *out = table.map_or(q, |t| t.get(usize::from(q)).copied().unwrap_or(q));
            last = Some((*px, *out));
        }
    }
    Some(mask)
}

/// Whether the mask group `id` is refused for nesting: past
/// the thread's stack (`room` false), or already running (a mask whose group sets that
/// same mask), counted as a form overflow is.
fn recursion_refused(
    room: bool,
    active: &[ObjId],
    diag: &mut Diagnostics,
    id: Option<ObjId>,
) -> bool {
    let note: &[u8] = if !room {
        b"gs /SMask (mask group nesting past the thread's stack)"
    } else if id.is_some_and(|id| active.contains(&id)) {
        b"gs /SMask (mask group sets its own mask - cycle)"
    } else {
        return false;
    };
    diag.xobject_depth_overflows += 1;
    diag.note(note);
    true
}

/// Charge the mask buffer's pixels to the page's coverage ceiling, so mask
/// builds that each paint little still cost what they allocate and
/// composite. `true` (counted) once the ceiling is spent.
fn buffer_refused(budget: &PageBudget, diag: &mut Diagnostics, canvas: &Canvas<'_>) -> bool {
    let pixels = u64::from(canvas.width()) * u64::from(canvas.height());
    if budget.cover(pixels, pixels) {
        return false;
    }
    diag.content_truncated += 1;
    diag.refused(Refusal::Coverage);
    true
}

/// The memo key for a build of the mask group `id`; `inherited` is the
/// resources the `gs` ran under, when the group uses them.
fn mask_key(
    id: Option<ObjId>,
    sm: &Dict,
    inherited: Option<&Dict>,
    ctm: crate::gstate::Mat64,
    canvas: &Canvas<'_>,
) -> Option<MaskKey> {
    let entries = format!("{:?}|{:?}|{:?}", sm.get(b"S"), sm.get(b"BC"), sm.get(b"TR"));
    Some(MaskKey::new(
        id?,
        entries,
        inherited.map_or(std::ptr::null(), |r| std::ptr::from_ref(r).cast()),
        ctm,
        (canvas.width(), canvas.height()),
        canvas.records_export(),
    ))
}

#[cfg(test)]
#[path = "soft_mask_tests.rs"]
mod soft_mask_tests;
