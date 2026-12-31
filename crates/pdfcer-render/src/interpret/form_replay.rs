//! Drawing an isolated transparency-group form from the render's
//! [`crate::form_memo::FormMemo`].
//!
//! ISO 32000-2 §11.4.5 and §11.6.6: an isolated group's contents start from
//! a transparent backdrop with blend mode `Normal`, alpha 1 and no soft
//! mask, so its result depends only on the form and the state it inherits.
//! That result is rendered once under the first use's transform and
//! resampled for the others, which is disclosed as an approximation.

use std::rc::Rc;
use std::sync::Arc;

use pdfcer_model::content::ContentChunks;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object, Stream};
use pdfcer_model::view::DocumentView;
use tiny_skia::{BlendMode, FillRule, FilterQuality, Mask, PathBuilder, Pixmap, PixmapPaint};

use super::{Interpreter, intersect_clip, rect_entry, run_nested};
use crate::canvas::Canvas;
use crate::compositor::BlendSpace;
use crate::form_memo::{FormCell, FormKey, MEMO_AFTER_NESTED_PAINTS};
use crate::gstate::{GraphicsState, Mat64};

const NOTE: &[u8] =
    b"ContentApproximated(repeated transparency group drawn from one rendering of it)";

/// The memo's ceiling, in canvas areas and in bytes.
const MEMO_CANVASES: usize = 16;
const MEMO_BYTES: usize = 256 << 20;

/// A form's `/Group` dictionary and whether it is a transparency group
/// (Table 147).
pub(super) fn group_of<'x>(doc: &'x DocumentView<'_>, form: &'x Dict) -> (Option<&'x Dict>, bool) {
    let group = form
        .get(b"Group")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict);
    let transparency = group.is_some_and(|g| {
        g.get(b"S")
            .map(|o| doc.resolve(o))
            .and_then(Object::as_name)
            .is_some_and(|n| n.as_bytes() == b"Transparency")
    });
    (group, transparency)
}

/// One `Do` of a transparency-group form.
pub(super) struct FormUse<'x> {
    pub(super) id: Option<ObjId>,
    pub(super) stream: &'x Stream,
    pub(super) raw: &'x [u8],
    pub(super) resources: &'x Dict,
    /// The state the group's contents start from.
    pub(super) state: &'x GraphicsState,
    /// The forms being run, this one included.
    pub(super) active: &'x [ObjId],
    pub(super) space: BlendSpace,
    /// Isolated, not knockout, visible, in an additive blending space.
    pub(super) eligible: bool,
}

/// A form's kept rendering, placed for one use.
pub(super) struct Replay {
    cell: FormCell,
    transform: tiny_skia::Transform,
    clip: Option<Arc<Mask>>,
}

impl Replay {
    /// Draw the rendering into a group buffer. `false`, drawing nothing,
    /// when `sub` is not a plain pixel canvas.
    pub(super) fn draw(&self, sub: &mut Canvas<'_>) -> bool {
        let Canvas::Paint(p) = sub else {
            return false;
        };
        let t = self.transform;
        let whole = |v: f32| (v - v.round()).abs() < f32::EPSILON;
        let quality = if t.is_translate() && whole(t.tx) && whole(t.ty) {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bilinear
        };
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::SourceOver,
            quality,
        };
        let cell: &Pixmap = &self.cell.pixels;
        p.draw_pixmap(0, 0, cell.as_ref(), &paint, t, self.clip.as_deref());
        true
    }
}

/// The rendering to draw `form` from, rendering it first if the memo has
/// none. `None` when the form is to be run directly: the render has not
/// run [`MEMO_AFTER_NESTED_PAINTS`] nested streams yet, the use is not
/// eligible, or its rendering would not fit the memo.
///
/// `clip` is the clip in force outside the form's `/BBox`.
pub(super) fn plan(
    interp: &mut Interpreter<'_>,
    form: &FormUse<'_>,
    clip: Option<Arc<Mask>>,
    canvas: &Canvas<'_>,
) -> Option<Replay> {
    if !form.eligible
        || interp.trace.is_some()
        || !matches!(canvas, Canvas::Paint(_))
        || interp.budget.nested_paints() < MEMO_AFTER_NESTED_PAINTS
    {
        return None;
    }
    let resources = std::ptr::from_ref(form.resources).cast();
    let key = FormKey::new(form.id?, resources, form.state)?;
    let canvas_bytes = (canvas.width() as usize).saturating_mul(canvas.height() as usize * 4);
    let ceiling = canvas_bytes.saturating_mul(MEMO_CANVASES).min(MEMO_BYTES);
    let cell = match interp.budget.forms.get(&key) {
        Some(cell) => cell,
        None => {
            let room = interp.budget.forms.room(ceiling);
            let cell = render(interp, form, room)?;
            interp.budget.forms.insert(key, &cell, ceiling);
            cell
        }
    };
    let transform = invert(cell.to_cell)?.post_concat(form.state.ctm64).to_f32();
    interp.diag.content_approximated += 1;
    interp.diag.note(NOTE);
    Some(Replay {
        cell,
        transform,
        clip,
    })
}

/// Run the form once into a buffer of its device `/BBox`, when that fits
/// `room` bytes.
fn render(interp: &mut Interpreter<'_>, form: &FormUse<'_>, room: usize) -> Option<FormCell> {
    let bbox = rect_entry(interp.doc, &form.stream.dict, b"BBox")?;
    let (ox, oy, w, h) = device_box(form.state.ctm64, bbox);
    #[allow(clippy::cast_precision_loss)]
    if !(w >= 1.0 && h >= 1.0 && w * h * 4.0 <= room as f64) {
        return None;
    }
    let to_cell = form
        .state
        .ctm64
        .post_concat(Mat64::from_row(1.0, 0.0, 0.0, 1.0, -ox, -oy));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut pixels = Pixmap::new(w as u32, h as u32)?;
    let mut state = form.state.clone();
    state.set_ctm64(to_cell);
    state.clip = None;
    state.clip_bbox = None;
    state.clip_id = None;
    let mut target = Canvas::Paint(&mut pixels);
    let (path, ctm) = (PathBuilder::from_rect(bbox), state.ctm);
    let mut clips = crate::clip_cache::ClipCache::new();
    let aa = interp.edge_aa;
    intersect_clip(
        &mut state,
        &path,
        FillRule::Winding,
        ctm,
        &mut target,
        &mut clips,
        aa,
    );
    let content =
        ContentChunks::from_graph(interp.doc, &form.stream.dict, form.raw).keep_damaged_prefix();
    let nested = run_nested(
        interp.doc,
        content.into(),
        form.resources,
        interp.page_resources,
        interp.fonts,
        state,
        &mut target,
        interp.depth + 1,
        form.active.to_vec(),
        interp.cancel,
        interp.budget,
        interp.policy,
        false,
        form.space,
        None,
    );
    interp.diag.merge(nested);
    Some(FormCell {
        pixels: Rc::new(pixels),
        to_cell,
    })
}

/// The whole-pixel box of `bbox` under `m`: left, top, width, height.
fn device_box(m: Mat64, bbox: tiny_skia::Rect) -> (f64, f64, f64, f64) {
    let (l, t) = (f64::from(bbox.left()), f64::from(bbox.top()));
    let (r, b) = (f64::from(bbox.right()), f64::from(bbox.bottom()));
    let corners = [m.map(l, t), m.map(r, t), m.map(r, b), m.map(l, b)];
    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in corners {
        (x0, y0) = (x0.min(x), y0.min(y));
        (x1, y1) = (x1.max(x), y1.max(y));
    }
    let (ox, oy) = (x0.floor(), y0.floor());
    (ox, oy, (x1 - ox).ceil(), (y1 - oy).ceil())
}

/// The inverse of `m`, or `None` when it is singular.
fn invert(m: Mat64) -> Option<Mat64> {
    let det = m.sx * m.sy - m.ky * m.kx;
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let (sx, ky, kx, sy) = (m.sy / det, -m.ky / det, -m.kx / det, m.sx / det);
    Some(Mat64::from_row(
        sx,
        ky,
        kx,
        sy,
        -(m.tx * sx + m.ty * kx),
        -(m.tx * ky + m.ty * sy),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transform_composed_with_its_inverse_is_the_identity() {
        let m = Mat64::from_row(0.4, 0.3, -0.3, 0.4, 120.0, -7.5);
        let i = invert(m).map(|inv| m.post_concat(inv));
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(i.is_some_and(|i| near(i.sx, 1.0)
            && near(i.sy, 1.0)
            && near(i.kx, 0.0)
            && near(i.ky, 0.0)
            && near(i.tx, 0.0)
            && near(i.ty, 0.0)));
        assert!(invert(Mat64::from_row(1.0, 2.0, 2.0, 4.0, 0.0, 0.0)).is_none());
    }
}
