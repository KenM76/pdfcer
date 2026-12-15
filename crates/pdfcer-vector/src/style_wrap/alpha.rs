//! Reuse of the engine's own opacity wrapper when `set_object_stroke_style`
//! fades an image or form again (request X125).
//!
//! The first fade wraps the object `q /pdfcerGS<n> gs <obj> Q`. A later one
//! finds that wrapper from the content alone and either points its `gs` at the
//! new state or takes the `gs` out, so opacity changes never nest. A `gs`
//! replaces the alphas it names rather than combining with them, and `Q`
//! restores the state the matching `q` saved (ISO 32000-2 §8.4.2, §8.4.5), so
//! what the object is painted with is decided by the last `gs` before it
//! inside the wrapper and, without one, by the state outside.
#![allow(clippy::arithmetic_side_effects)] // moved from core unchanged (decision 230): baselined debt

use crate::{
    DocumentFonts, FontResolver, ImageObject, ImageSource, PlannedEdit, StrokeStyle,
    VectorEditError, VectorObject,
};
use pdfcer_model::content::{ContentStream, ContentTokenKind};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

use super::merge::{self, Merge, StyleOp, is_op};

/// Alphas closer than this are equal: the writer spells a real in decimal.
const SAME: f64 = 1e-6;

/// The constant alphas in force, `None` where a `gs` could not be read.
#[derive(Debug, Clone, Copy)]
struct Alphas {
    fill: Option<f64>,
    stroke: Option<f64>,
}

const OPAQUE: Alphas = Alphas {
    fill: Some(1.0),
    stroke: Some(1.0),
};

/// The engine's wrapper around one object: a `gs` naming one of its own
/// states right before the object and a `Q` right after it.
#[derive(Debug, Clone, Copy)]
pub struct OwnWrapper {
    /// Token index of the `/pdfcerGS<n>` operand.
    name: usize,
    /// Token index of the opening `q` when it directly precedes the `gs`;
    /// `None` when the wrapper also holds operators of its own.
    bare_q: Option<usize>,
    /// Token index of the closing `Q`.
    close: usize,
    /// Whether the wrapper's state sets `/ca` and `/CA`.
    sets: (bool, bool),
}

/// What one object's style change writes.
#[derive(Debug, Clone)]
pub enum AlphaAction {
    /// Wrap the object in a new `q … Q`.
    Wrap,
    /// Point the wrapper's `gs` at the new state.
    Rename(OwnWrapper),
    /// Take the wrapper's `gs` out (with its `q` and `Q` when it holds
    /// nothing else): the state outside already has the target alphas.
    Unwrap(OwnWrapper),
    /// Add the new operators inside the wrapper the object already has.
    Merge(Merge),
}

impl AlphaAction {
    /// Whether the action names the new `/ExtGState`.
    pub const fn needs_state(&self) -> bool {
        !matches!(self, Self::Unwrap(_))
    }
}

/// Which alphas an object reads: an image `/ca` only (§11.6.4.4), a form both.
const fn reads(source: ImageSource) -> (bool, bool) {
    match source {
        ImageSource::Form => (true, true),
        ImageSource::Inline | ImageSource::XObject => (true, false),
    }
}

fn same(a: Option<f64>, b: Option<f64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if (a - b).abs() <= SAME)
}

/// Whether `style` leaves `img` as it is: every alpha it sets that the object
/// reads already has that value, read from the content in force at the object
/// (the engine's own `gs` included).
pub fn alpha_unchanged(img: &ImageObject, style: &StrokeStyle) -> bool {
    let (fill, stroke) = reads(img.source);
    let now_fill = img.fill_alpha_known.then_some(img.fill_alpha);
    let now_stroke = img.stroke_alpha_known.then_some(img.stroke_alpha);
    let kept =
        |read: bool, set: Option<f64>, now: Option<f64>| !read || set.is_none() || same(set, now);
    kept(fill, style.fill_alpha, now_fill) && kept(stroke, style.stroke_alpha, now_stroke)
}

/// The action for each of `objs`. `resources` is the page's resource
/// dictionary, read through `view`. A path in a bare wrapper merges into it;
/// an image or form reuses the engine's opacity wrapper.
pub fn classify(
    view: &DocumentView<'_>,
    resources: &Dict,
    stream: &ContentStream,
    objs: &[&VectorObject],
    style: &StrokeStyle,
) -> Vec<AlphaAction> {
    let found: Vec<Option<OwnWrapper>> = objs
        .iter()
        .map(|o| match o {
            VectorObject::Image(img) if style.sets_alpha() => {
                own_wrapper(view, resources, stream, img)
            }
            _ => None,
        })
        .collect();
    let mut at: Vec<usize> = found.iter().flatten().map(|w| w.name).collect();
    at.sort_unstable();
    at.dedup();
    let outer = alphas_before(stream, &DocumentFonts::new(view, resources), &at);
    objs.iter()
        .zip(found)
        .map(|(o, w)| match (o, w) {
            (VectorObject::Image(img), Some(w)) => {
                let out = at
                    .binary_search(&w.name)
                    .ok()
                    .and_then(|i| outer.get(i).copied());
                out.map_or(AlphaAction::Wrap, |out| {
                    decide(img, style, w, out)
                        .unwrap_or_else(|| AlphaAction::Merge(Merge::insert(img.bytes.start)))
                })
            }
            (VectorObject::Path(_), None) => path_action(view, resources, stream, o, style),
            _ => AlphaAction::Wrap,
        })
        .collect()
}

/// A path in a bare wrapper merges into it, dropping the `w` and `d` the
/// style sets and any engine state whose alphas the style all sets.
fn path_action(
    view: &DocumentView<'_>,
    resources: &Dict,
    stream: &ContentStream,
    obj: &VectorObject,
    style: &StrokeStyle,
) -> AlphaAction {
    let Some(groups) = merge::bare_wrapper(stream, obj) else {
        return AlphaAction::Wrap;
    };
    AlphaAction::Merge(merge::merge(stream, obj, &groups, |g| match g.op {
        StyleOp::Width => style.width.is_some(),
        StyleOp::Dash => style.dash.is_some(),
        StyleOp::State => g.name.as_deref().is_some_and(|n| {
            style.sets_alpha() && engine_state_replaced(view, resources, n, style)
        }),
    }))
}

/// Whether `/name` is an engine state that `style`'s new state replaces whole.
fn engine_state_replaced(
    view: &DocumentView<'_>,
    resources: &Dict,
    name: &[u8],
    style: &StrokeStyle,
) -> bool {
    name.starts_with(super::style::GS_PREFIX.as_bytes())
        && own_alphas(view, resources, name).is_some_and(|(fill, stroke)| {
            (!fill || style.fill_alpha.is_some()) && (!stroke || style.stroke_alpha.is_some())
        })
}

/// The engine `gs` names `actions` take out of the content.
pub fn superseded(stream: &ContentStream, actions: &[AlphaAction]) -> Vec<Vec<u8>> {
    let name = |i: usize| match stream.tokens.get(i).map(|t| &t.kind) {
        Some(ContentTokenKind::Operand(Object::Name(n))) => Some(n.as_bytes().to_vec()),
        _ => None,
    };
    let mut out: Vec<Vec<u8>> = actions
        .iter()
        .flat_map(|a| match a {
            AlphaAction::Rename(w) | AlphaAction::Unwrap(w) => name(w.name).into_iter().collect(),
            AlphaAction::Merge(m) => m.dropped.clone(),
            AlphaAction::Wrap => Vec::new(),
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Unwrap when the state outside already holds every target; rename when a
/// new state without an alpha the old one set leaves that alpha as it is;
/// otherwise `None`: the new state goes in after the old one.
fn decide(
    img: &ImageObject,
    style: &StrokeStyle,
    w: OwnWrapper,
    outer: Alphas,
) -> Option<AlphaAction> {
    let (read_fill, read_stroke) = reads(img.source);
    let channels = [
        (
            read_fill,
            style.fill_alpha,
            img.fill_alpha_known.then_some(img.fill_alpha),
            outer.fill,
            w.sets.0,
        ),
        (
            read_stroke,
            style.stroke_alpha,
            img.stroke_alpha_known.then_some(img.stroke_alpha),
            outer.stroke,
            w.sets.1,
        ),
    ];
    if channels
        .iter()
        .all(|&(read, set, now, out, _)| !read || same(out, set.or(now)))
    {
        return Some(AlphaAction::Unwrap(w));
    }
    if channels
        .iter()
        .all(|&(read, set, now, out, old)| !read || set.is_some() || !old || same(out, now))
    {
        return Some(AlphaAction::Rename(w));
    }
    None
}

/// The engine's wrapper around `img`, when there is one: `… /pdfcerGS<n> gs
/// <obj> Q` inside a `q`, the state holding nothing but `/Type`, `/ca` and
/// `/CA`.
fn own_wrapper(
    view: &DocumentView<'_>,
    resources: &Dict,
    stream: &ContentStream,
    img: &ImageObject,
) -> Option<OwnWrapper> {
    let gs = img.tokens.start.checked_sub(1)?;
    let name = gs.checked_sub(1)?;
    if !is_op(stream, gs, b"gs") || !is_op(stream, img.tokens.end, b"Q") {
        return None;
    }
    let ContentTokenKind::Operand(Object::Name(n)) = &stream.tokens.get(name)?.kind else {
        return None;
    };
    if !n.as_bytes().starts_with(super::style::GS_PREFIX.as_bytes()) {
        return None;
    }
    let before = name.checked_sub(1);
    let operand_before = before
        .and_then(|b| stream.tokens.get(b))
        .is_some_and(|t| matches!(t.kind, ContentTokenKind::Operand(_)));
    if operand_before {
        return None;
    }
    let bare_q = before.filter(|&b| is_op(stream, b, b"q"));
    if bare_q.is_none() && !opened_before(stream, name) {
        return None;
    }
    Some(OwnWrapper {
        name,
        bare_q,
        close: img.tokens.end,
        sets: own_alphas(view, resources, n.as_bytes())?,
    })
}

/// Whether an unclosed `q` precedes token `at`, so the `Q` after the object
/// restores a state saved before the wrapper's `gs`.
fn opened_before(stream: &ContentStream, at: usize) -> bool {
    let mut depth = 0usize;
    for i in (0..at).rev() {
        if is_op(stream, i, b"Q") {
            depth += 1;
        } else if is_op(stream, i, b"q") {
            if depth == 0 {
                return true;
            }
            depth -= 1;
        }
    }
    false
}

/// Which of `/ca`, `/CA` the state `/ExtGState /name` sets, or `None` when it
/// is missing or sets anything else (then it is not one the engine wrote).
fn own_alphas(view: &DocumentView<'_>, resources: &Dict, name: &[u8]) -> Option<(bool, bool)> {
    let dict = resources
        .get(b"ExtGState")
        .map(|o| view.resolve(o))
        .and_then(Object::as_dict)?
        .get(name)
        .map(|o| view.resolve(o))
        .and_then(Object::as_dict)?;
    let mut sets = (false, false);
    for (key, value) in dict.iter() {
        let number = view.resolve(value).as_number().is_some();
        match key.as_bytes() {
            b"Type" => {}
            b"ca" if number => sets.0 = true,
            b"CA" if number => sets.1 = true,
            _ => return None,
        }
    }
    Some(sets)
}

/// The alphas in force just before each token index in `at` (sorted), walking
/// the page from its opaque initial state through `q`, `Q` and `gs`.
fn alphas_before(stream: &ContentStream, fonts: &DocumentFonts<'_>, at: &[usize]) -> Vec<Alphas> {
    let mut out = Vec::with_capacity(at.len());
    let mut state = OPAQUE;
    let mut stack: Vec<Alphas> = Vec::new();
    let mut targets = at.iter().copied().peekable();
    for (i, tok) in stream.tokens.iter().enumerate() {
        while targets.next_if_eq(&i).is_some() {
            out.push(state);
        }
        if targets.peek().is_none() {
            break;
        }
        if !matches!(tok.kind, ContentTokenKind::Operator) {
            continue;
        }
        match tok.span.slice(&stream.buf) {
            Some(b"q") => stack.push(state),
            Some(b"Q") => state = stack.pop().unwrap_or(state),
            Some(b"gs") => apply_gs(stream, fonts, i, &mut state),
            _ => {}
        }
    }
    out
}

/// What the `gs` at token `i` does to the alphas, as the decomposer reads it.
fn apply_gs(stream: &ContentStream, fonts: &DocumentFonts<'_>, i: usize, state: &mut Alphas) {
    let name = i
        .checked_sub(1)
        .and_then(|p| stream.tokens.get(p))
        .and_then(|t| match &t.kind {
            ContentTokenKind::Operand(Object::Name(n)) => Some(n.as_bytes()),
            _ => None,
        });
    let Some(params) = name.and_then(|n| fonts.ext_gstate(n)) else {
        *state = Alphas {
            fill: None,
            stroke: None,
        };
        return;
    };
    if params.fill_alpha_unreadable {
        state.fill = None;
    } else if let Some(a) = params.fill_alpha {
        state.fill = Some(a.clamp(0.0, 1.0));
    }
    if params.stroke_alpha_unreadable {
        state.stroke = None;
    } else if let Some(a) = params.stroke_alpha {
        state.stroke = Some(a.clamp(0.0, 1.0));
    }
}

/// The page content with each of `objs` changed by `actions[k]`: wrapped in
/// `prefixes[k]` … `Q`, or its wrapper's `gs` renamed to `gs_name` or taken
/// out. Nested and duplicate targets as [`crate::edit::plan_wrap_each`].
pub fn plan(
    stream: &ContentStream,
    objs: &[&VectorObject],
    actions: &[AlphaAction],
    prefixes: &[Vec<u8>],
    gs_name: Option<&[u8]>,
) -> Result<PlannedEdit, VectorEditError> {
    let span = |i: usize| stream.tokens.get(i).map(|t| t.span);
    let mut edits: Vec<(usize, usize, Vec<u8>)> = Vec::with_capacity(objs.len());
    for (k, &obj) in objs.iter().enumerate() {
        let b = obj.bytes();
        let original = stream.buf.get(b.start..b.end()).unwrap_or_default();
        let wrap = AlphaAction::Wrap;
        let edit = match actions.get(k).unwrap_or(&wrap) {
            AlphaAction::Merge(m) => {
                let prefix = prefixes.get(k).map_or(&[][..], Vec::as_slice);
                (m.start, b.start, m.body(&stream.buf, prefix))
            }
            AlphaAction::Rename(w) => match (span(w.name), gs_name) {
                (Some(s), Some(name)) => (s.start, s.end(), [b"/", name].concat()),
                _ => continue,
            },
            AlphaAction::Unwrap(w) => match (w.bare_q.and_then(span), span(w.close)) {
                (Some(q), Some(close)) => (q.start, close.end(), original.to_vec()),
                _ => match span(w.name) {
                    Some(s) => (s.start, b.start, Vec::new()),
                    None => continue,
                },
            },
            AlphaAction::Wrap => {
                let mut body = prefixes.get(k).cloned().unwrap_or_default();
                body.extend_from_slice(original);
                body.extend_from_slice(b" Q");
                (b.start, b.end(), body)
            }
        };
        edits.push(edit);
    }
    edits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut kept: Vec<(usize, usize, Vec<u8>)> = Vec::with_capacity(edits.len());
    for (start, end, body) in edits {
        match kept.last() {
            Some(&(_, prev_end, _)) if end <= prev_end => {}
            Some(&(_, prev_end, _)) if start < prev_end => {
                return Err(VectorEditError::OverlappingObjectSpans { start, end });
            }
            _ => kept.push((start, end, body)),
        }
    }
    Ok(PlannedEdit {
        operators_touched: kept.len(),
        content: crate::edit::splice(&stream.buf, &mut kept),
        disclosures: Vec::new(),
    })
}
