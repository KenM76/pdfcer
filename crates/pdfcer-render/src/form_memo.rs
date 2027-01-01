//! Isolated transparency-group forms already rendered during one render,
//! so a form reached again under the same state is drawn from that
//! rendering (ARCHITECTURE.md §10.1).
//!
//! A form that paints several copies of the next form is `k^n` content runs
//! without this; with it, one run per form and scale.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use pdfcer_model::object::ObjId;
use tiny_skia::Pixmap;

use crate::gstate::{GraphicsState, Mat64};

/// Nested content streams a render runs before forms are drawn from the
/// memo. Pages below it never reach the memo, so they are drawn directly.
pub(crate) const MEMO_AFTER_NESTED_PAINTS: usize = 256;

/// Scale buckets per octave: a rendering is reused only for a use whose
/// device scale is within a quarter octave of its own.
const BUCKETS_PER_OCTAVE: f64 = 4.0;

/// What a form's rendering depends on: the stream, the resources it falls
/// back to (by address), the graphics state it inherits apart from the
/// transform, clip and the compositing parameters a group resets (§11.6.6),
/// and the scale bucket.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FormKey {
    form: ObjId,
    resources: usize,
    state: Vec<u32>,
    intent: pdfcer_color::color::RenderingIntent,
    overprint_mode: i64,
    bucket: i64,
    color: Option<crate::color::ColorKey>,
}

impl FormKey {
    /// The key for `form` under `state`, or `None` where the state cannot
    /// be compared (a font is selected) or has no usable scale.
    pub(crate) fn new(form: ObjId, resources: *const (), state: &GraphicsState) -> Option<Self> {
        if state.text.font.is_some() {
            return None;
        }
        let m = state.ctm64;
        let scale = (m.sx * m.sy - m.ky * m.kx).abs().sqrt();
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let bucket = (scale.log2() * BUCKETS_PER_OCTAVE).floor() as i64;
        Some(Self {
            form,
            resources: resources as usize,
            state: inherited(state),
            intent: state.rendering_intent,
            overprint_mode: state.overprint_mode,
            bucket,
            color: None,
        })
    }

    /// The key with the inherited colour state folded in.
    pub(crate) fn with_color(mut self, color: crate::color::ColorKey) -> Self {
        self.color = Some(color);
        self
    }
}

/// The inherited parameters a form's content can observe, bit for bit.
fn inherited(s: &GraphicsState) -> Vec<u32> {
    let t = &s.text;
    let mut v = vec![
        s.stroke_color.r.to_bits(),
        s.stroke_color.g.to_bits(),
        s.stroke_color.b.to_bits(),
        s.fill_color.r.to_bits(),
        s.fill_color.g.to_bits(),
        s.fill_color.b.to_bits(),
        s.line_width.to_bits(),
        s.line_cap as u32,
        s.line_join as u32,
        s.miter_limit.to_bits(),
        u32::from(s.overprint_stroke),
        u32::from(s.overprint_fill),
        s.use_black_pt_comp.map_or(2, u32::from),
        t.char_spacing.to_bits(),
        t.word_spacing.to_bits(),
        t.horizontal_scale.to_bits(),
        t.leading.to_bits(),
        t.font_size.to_bits(),
        u32::from(t.render_mode),
        t.rise.to_bits(),
        s.dash.1.to_bits(),
    ];
    v.extend(s.dash.0.iter().map(|d| d.to_bits()));
    v
}

/// One form's rendering and the transform that drew it.
#[derive(Debug, Clone)]
pub(crate) struct FormCell {
    /// The group's result, premultiplied, on a transparent start.
    pub(crate) pixels: Rc<Pixmap>,
    /// Form space to `pixels`.
    pub(crate) to_cell: Mat64,
}

/// The forms rendered so far in one render, up to a byte ceiling.
#[derive(Debug, Default)]
pub(crate) struct FormMemo {
    cells: RefCell<HashMap<FormKey, FormCell>>,
    bytes: Cell<usize>,
}

impl FormMemo {
    /// The rendering kept under `key`.
    pub(crate) fn get(&self, key: &FormKey) -> Option<FormCell> {
        self.cells.borrow().get(key).cloned()
    }

    /// Bytes left under `ceiling`.
    pub(crate) fn room(&self, ceiling: usize) -> usize {
        ceiling.saturating_sub(self.bytes.get())
    }

    /// Keep `cell` unless that would pass `ceiling` bytes in all.
    pub(crate) fn insert(&self, key: FormKey, cell: &FormCell, ceiling: usize) {
        let bytes = self.bytes.get().saturating_add(cell.pixels.data().len());
        if bytes > ceiling {
            return;
        }
        self.bytes.set(bytes);
        self.cells.borrow_mut().insert(key, cell.clone());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn state(scale: f64) -> GraphicsState {
        GraphicsState::default_with_ctm64(Mat64::from_row(scale, 0.0, 0.0, scale, 3.0, 4.0))
    }

    fn key(n: u32, s: &GraphicsState) -> FormKey {
        FormKey::new(ObjId::new(n, 0), std::ptr::null(), s).unwrap()
    }

    #[test]
    fn the_key_ignores_position_and_follows_scale_and_inherited_state() {
        let a = state(1.0);
        let mut moved = state(1.0);
        moved.set_ctm64(Mat64::from_row(0.0, 1.0, -1.0, 0.0, 90.0, 7.0));
        assert_eq!(key(1, &a), key(1, &moved));
        assert_ne!(key(1, &a), key(1, &state(0.5)));
        assert_ne!(key(1, &a), key(2, &a));
        let mut wide = state(1.0);
        wide.line_width = 2.0;
        assert_ne!(key(1, &a), key(1, &wide));
    }

    #[test]
    fn the_memo_stops_taking_cells_at_its_ceiling() {
        let memo = FormMemo::default();
        let cell = FormCell {
            pixels: Rc::new(Pixmap::new(4, 4).unwrap()),
            to_cell: Mat64::IDENTITY,
        };
        let s = state(1.0);
        memo.insert(key(1, &s), &cell, 64);
        memo.insert(key(2, &s), &cell, 64);
        assert!(memo.get(&key(1, &s)).is_some());
        assert!(memo.get(&key(2, &s)).is_none());
    }
}
