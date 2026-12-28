//! Consecutive identical paints, skipped once they stop changing the canvas.
//!
//! A paint is a deterministic function of the canvas it lands on. When the
//! same path is painted again under the same state and the canvas comes
//! out unchanged, the canvas is a fixed point of that paint, so every
//! further identical paint is a no-op and is skipped. Nothing is
//! approximated: until the fixed point is observed, every repeat is painted
//! in full. Anti-aliased edges and translucent paints reach it within a few
//! repeats, because each composite rounds to 8 bits.
//!
//! "Same state" is enforced by forgetting the last paint on every operator
//! other than path construction and painting (Tables 59 and 60), and on any
//! paint that also clips. Only plain source-over paints of a solid colour
//! onto a pixmap canvas take part; overprint, blend modes, patterns, groups
//! and recording canvases are always painted.

use tiny_skia::{FillRule, Path, Transform};

use super::Interpreter;
use crate::canvas::Canvas;

/// Repeats a run may check before it stops looking for a fixed point and
/// paints every remaining repeat.
const MAX_CHECKS: u8 = 64;

/// The last paint one interpreter made, and what is known about repeating it.
#[derive(Debug, Default)]
pub(super) struct Repeat {
    last: Option<Key>,
    state: State,
    checks: u8,
    /// The canvas rows saved before a checked repeat.
    saved: Vec<u8>,
}

#[derive(Debug, PartialEq)]
struct Key {
    path: Path,
    ctm: Transform,
    fill: Option<FillRule>,
    stroke: bool,
    /// The pixmap's address and length: a paint is only known to be a no-op
    /// on the canvas it was checked against.
    canvas: (usize, usize),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Painted; the next repeat is checked.
    #[default]
    Armed,
    /// The canvas is a fixed point; repeats are skipped.
    Fixed,
    /// [`MAX_CHECKS`] repeats changed the canvas; repeats are painted.
    GaveUp,
}

/// What [`begin`] decided for one paint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Plan {
    /// Paint normally.
    Paint,
    /// Paint, then compare canvas rows `start..end` (byte offsets) with the
    /// copy saved before it.
    Check(usize, usize),
    /// The paint cannot change the canvas: do not paint it.
    Skip,
}

impl Plan {
    /// Whether the paint is to be left undrawn.
    pub(super) fn skips(&self) -> bool {
        *self == Self::Skip
    }
}

/// Forget the last paint unless `name` is a path-construction or painting
/// operator. Returns `name`, so it can wrap the operator lookup.
pub(super) fn observe<'n>(it: &mut Interpreter<'_>, name: Option<&'n [u8]>) -> Option<&'n [u8]> {
    if !name.is_some_and(is_path_operator) {
        it.repeat.last = None;
    }
    name
}

fn is_path_operator(name: &[u8]) -> bool {
    matches!(
        name,
        b"m" | b"l"
            | b"c"
            | b"v"
            | b"y"
            | b"h"
            | b"re"
            | b"S"
            | b"s"
            | b"f"
            | b"F"
            | b"f*"
            | b"B"
            | b"B*"
            | b"b"
            | b"b*"
            | b"n"
    )
}

/// Decide how to paint `path` under `ctm`. `fill` is the fill rule when the
/// paint fills; `clips` is whether a `W` is pending on it.
pub(super) fn begin(
    it: &mut Interpreter<'_>,
    path: &Path,
    ctm: Transform,
    (fill, stroke): (Option<FillRule>, bool),
    clips: bool,
    canvas: &Canvas<'_>,
) -> Plan {
    let Some(rows) = eligible(it, path, ctm, (fill, stroke), clips, canvas) else {
        it.repeat.last = None;
        return Plan::Paint;
    };
    let Canvas::Paint(pixmap) = canvas else {
        return Plan::Paint;
    };
    let data = pixmap.data();
    let key = Key {
        path: path.clone(),
        ctm,
        fill,
        stroke,
        canvas: (data.as_ptr() as usize, data.len()),
    };
    let r = &mut it.repeat;
    if r.last.as_ref() != Some(&key) {
        *r = Repeat {
            last: Some(key),
            saved: std::mem::take(&mut r.saved),
            ..Repeat::default()
        };
        return Plan::Paint;
    }
    match r.state {
        State::Fixed => Plan::Skip,
        State::GaveUp => Plan::Paint,
        State::Armed => {
            let (start, end) = rows;
            let Some(rows) = data.get(start..end) else {
                return Plan::Paint;
            };
            r.saved.clear();
            r.saved.extend_from_slice(rows);
            Plan::Check(start, end)
        }
    }
}

/// Record what a [`Plan::Check`] paint did. `painted` is false when the
/// paint was left out for another reason, which proves nothing.
pub(super) fn end(it: &mut Interpreter<'_>, plan: &Plan, painted: bool, canvas: &Canvas<'_>) {
    let (Plan::Check(start, end), Canvas::Paint(pixmap)) = (plan, canvas) else {
        return;
    };
    let r = &mut it.repeat;
    if painted && pixmap.data().get(*start..*end) == Some(r.saved.as_slice()) {
        r.state = State::Fixed;
    } else {
        r.checks = r.checks.saturating_add(1);
        if r.checks < MAX_CHECKS {
            return;
        }
        r.state = State::GaveUp;
    }
    r.saved = Vec::new();
}

/// The byte range of the canvas rows the paint can reach, when it takes
/// part at all.
fn eligible(
    it: &Interpreter<'_>,
    path: &Path,
    ctm: Transform,
    (fill, stroke): (Option<FillRule>, bool),
    clips: bool,
    canvas: &Canvas<'_>,
) -> Option<(usize, usize)> {
    let gs = &it.gs.current;
    let Canvas::Paint(pixmap) = canvas else {
        return None;
    };
    let plain = !clips
        && gs.blend_mode == tiny_skia::BlendMode::SourceOver
        && gs.nonseparable.is_none()
        && !gs.overprint_fill
        && !gs.overprint_stroke
        && (fill.is_none() || it.color.paints(false))
        && (!stroke || it.color.paints(true))
        && (fill.is_some() || stroke);
    if !plain {
        return None;
    }
    let bounds = path.bounds().transform(ctm)?;
    // A miter join reaches `miter_limit` half-widths from the path; a cap
    // or a join reaches no further than that or one width.
    let pad = if stroke {
        let width = super::coverage::device_width(gs.line_width, ctm);
        width / 2.0 * gs.miter_limit.max(2.0) + 4.0
    } else {
        4.0
    };
    let height = pixmap.height() as f32;
    let top = (bounds.top() - pad).floor().clamp(0.0, height);
    let bottom = (bounds.bottom() + pad).ceil().clamp(0.0, height);
    (top < bottom).then_some(())?;
    let row = pixmap.width() as usize * 4;
    // Both are within `0..=height` after the clamp.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (top, bottom) = (top as usize, bottom as usize);
    Some((top * row, bottom * row))
}
