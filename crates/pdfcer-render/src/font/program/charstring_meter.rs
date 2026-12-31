//! A ceiling on the charstring work one glyph may cost
//! (ARCHITECTURE.md §10.1).
//!
//! Type 2 and Type 1 charstrings have no loops, but a subroutine may call
//! another many times, so nine levels of thirty calls is `30^9` subroutine
//! runs within the nesting limit of 10 (TN5177 Appendix B; the evaluator
//! enforces it). Work is counted as charstring bytes entered: the glyph's
//! own, plus every subroutine body each time it is called.
//!
//! * **CFF** is metered exactly: the glyph is evaluated through a context
//!   that charges each `callsubr` / `callgsubr` and fails past the ceiling.
//! * **Type 1** keeps its charstrings private to `read-fonts`, so its
//!   subroutines are bounded statically: each one's expansion through the
//!   subroutines it calls with a literal number. A font with one past the
//!   ceiling draws every glyph as a `.notdef` box. A subroutine number
//!   computed at run time (hint replacement's `callothersubr pop callsubr`)
//!   is not followed.

use std::cell::Cell;

mod fold;

use skrifa::GlyphId;

use super::{FontProgram, ProgramError};
use crate::interpret::Diagnostics;
use skrifa::outline::pen::OutlinePen;
use skrifa::raw::ps::cff::index::Index;
use skrifa::raw::ps::cff::{CffFontRef, Subfont};
use skrifa::raw::ps::cs::{self, CharstringContext, CharstringKind, NopFilterSink, TransformSink};
use skrifa::raw::ps::error::Error;
use skrifa::raw::ps::type1::Type1Font;
use skrifa::raw::types::Fixed;

/// Charstring bytes one glyph may enter, counting each subroutine body
/// once per call.
pub(crate) const MAX_GLYPH_CHARSTRING_BYTES: usize = 1 << 20;

/// `program`'s outline of `gid`. An [`ProgramError::OverBudget`] glyph is
/// drawn as a hollow `.notdef` box instead, counted in
/// `content_approximated`: the font's own `.notdef` may be blank or over
/// budget too, and a gap would hide that a glyph is there. An empty outline
/// is legitimate (a space); another draw failure is already reflected in
/// what is on the page, and `glyphs_notdef` covers selection failures.
pub(crate) fn outline(
    program: &FontProgram<'_>,
    gid: u32,
    diag: &mut Diagnostics,
) -> Option<tiny_skia::Path> {
    match program.outline(gid) {
        Ok(path) => path,
        Err(ProgramError::OverBudget(_)) => {
            diag.content_approximated += 1;
            diag.note(
                b"ContentApproximated(glyph charstring past MAX_GLYPH_CHARSTRING_BYTES, drawn as .notdef)",
            );
            notdef_box(program.upem())
        }
        Err(_) => None,
    }
}

/// A hollow box in font units (y up), half an em wide and 0.7 em tall.
fn notdef_box(upem: f32) -> Option<tiny_skia::Path> {
    let em = |v: f32| v * upem;
    let mut pb = tiny_skia::PathBuilder::new();
    pb.push_rect(tiny_skia::Rect::from_ltrb(
        em(0.05),
        0.0,
        em(0.55),
        em(0.7),
    )?);
    // The inner rectangle runs the other way, so a nonzero fill leaves it open.
    let (l, b, r, t) = (em(0.1), em(0.05), em(0.5), em(0.65));
    pb.move_to(l, b);
    pb.line_to(l, t);
    pb.line_to(r, t);
    pb.line_to(r, b);
    pb.close();
    pb.finish()
}

/// Why a metered draw failed.
#[derive(Debug)]
pub(crate) enum MeteredError {
    /// The glyph passed [`MAX_GLYPH_CHARSTRING_BYTES`].
    Budget,
    /// The charstring did not evaluate.
    Font(Error),
}

/// A context that charges every charstring it hands out.
struct Metered<'c, C> {
    inner: &'c C,
    spent: Cell<usize>,
}

impl<C> Metered<'_, C> {
    fn charge<'b>(&self, data: Result<&'b [u8], Error>) -> Result<&'b [u8], Error> {
        let data = data?;
        let spent = self.spent.get().saturating_add(data.len().max(1));
        self.spent.set(spent);
        if spent > MAX_GLYPH_CHARSTRING_BYTES {
            // Any error ends the evaluation; `spent` says which it was.
            return Err(Error::CharstringNestingDepthLimitExceeded);
        }
        Ok(data)
    }

    fn over(&self) -> bool {
        self.spent.get() > MAX_GLYPH_CHARSTRING_BYTES
    }
}

impl<C: CharstringContext> CharstringContext for Metered<'_, C> {
    fn kind(&self) -> CharstringKind {
        self.inner.kind()
    }

    fn seac_components(&self, base: i32, accent: i32) -> Result<[&[u8]; 2], Error> {
        let [b, a] = self.inner.seac_components(base, accent)?;
        Ok([self.charge(Ok(b))?, self.charge(Ok(a))?])
    }

    fn global_subr(&self, index: i32) -> Result<&[u8], Error> {
        self.charge(self.inner.global_subr(index))
    }

    fn subr(&self, index: i32) -> Result<&[u8], Error> {
        self.charge(self.inner.subr(index))
    }

    fn weight_vector(&self) -> &[Fixed] {
        self.inner.weight_vector()
    }
}

/// [`CffFontRef::draw`] (unscaled, default coordinates) under
/// [`MAX_GLYPH_CHARSTRING_BYTES`]. A glyph using an operator `read-fonts`
/// lacks is drawn from [`fold::flatten`]. A CFF2 font, whose blend state
/// `read-fonts` keeps private, is drawn unmetered.
pub(crate) fn draw_cff(
    cff: &CffFontRef<'_>,
    subfont: &Subfont,
    gid: GlyphId,
    pen: &mut impl OutlinePen,
) -> Result<Option<f32>, MeteredError> {
    if cff.version() != 1 {
        return cff
            .draw(subfont, gid, &[], None, pen)
            .map_err(MeteredError::Font);
    }
    let fail = MeteredError::Font;
    let subrs = match usize::try_from(subfont.subrs_offset()) {
        Ok(0) => Index::Empty,
        Ok(at) => Index::new(
            cff.data()
                .get(at..)
                .ok_or(Error::MissingSubroutines)
                .map_err(fail)?,
            false,
        )
        .map_err(fail)?,
        Err(_) => return Err(fail(Error::MissingSubroutines)),
    };
    let charstrings = cff.charstrings();
    let charstring = charstrings
        .get(usize::try_from(gid.to_u32()).unwrap_or(usize::MAX))
        .map_err(fail)?;
    let inner = (cff.data(), charstrings, cff.global_subrs(), &subrs);
    let ctx = Metered {
        inner: &inner,
        spent: Cell::new(charstring.len()),
    };
    if ctx.over() {
        return Err(MeteredError::Budget);
    }
    let transform = cff.transform(subfont, None);
    // `read-fonts` skips an operator it lacks, clearing the stack, so a
    // glyph that uses one is drawn from its folded form instead.
    let flat = fold::flatten(charstring, cff.global_subrs(), &subrs)
        .ok()
        .flatten();
    let mut nop = NopFilterSink::new(pen);
    let mut sink = TransformSink::new(&mut nop, transform);
    let width = match cs::evaluate(&ctx, None, flat.as_deref().unwrap_or(charstring), &mut sink) {
        Ok(w) => w,
        Err(_) if ctx.over() => return Err(MeteredError::Budget),
        Err(e) => return Err(fail(e)),
    };
    let width = width.map(|w| w + subfont.nominal_width());
    let width = width.or(subfont.default_width());
    Ok(width.map(|w| transform.transform_h_metric(w).to_f32().max(0.0)))
}

/// Whether every Type 1 subroutine's static expansion stays within
/// [`MAX_GLYPH_CHARSTRING_BYTES`].
pub(crate) fn type1_subrs_bounded(font: &Type1Font) -> bool {
    let subrs = type1_subrs(font);
    let mut memo = vec![None; subrs.len()];
    (0..subrs.len()).all(|i| expansion(&subrs, i, &mut memo) <= MAX_GLYPH_CHARSTRING_BYTES)
}

/// The font's subroutines by number; a gap is an empty body.
fn type1_subrs(font: &Type1Font) -> Vec<&[u8]> {
    /// Consecutive missing numbers taken as the end of a sparse array.
    const GAP: usize = 1024;
    let mut subrs = Vec::new();
    let mut missing = 0;
    for i in 0..=u16::MAX {
        match font.subr(i32::from(i)) {
            Ok(body) => {
                subrs.resize(usize::from(i), &[][..]);
                subrs.push(body);
                missing = 0;
            }
            Err(_) => {
                missing += 1;
                if missing == GAP {
                    break;
                }
            }
        }
    }
    subrs
}

/// Subroutine `i`'s body length plus the expansion of each subroutine it
/// calls by literal number, saturating. Nesting is not limited here: a
/// chain deeper than the evaluator's limit fails on its first descent, so
/// it is never legitimate and over-counting it refuses nothing real. The
/// walk is iterative, since a font may chain thousands of subroutines; a
/// subroutine on the open path counts as free, which bounds a cycle.
fn expansion(subrs: &[&[u8]], root: usize, memo: &mut [Option<usize>]) -> usize {
    let callees = |i: usize| -> Vec<usize> {
        let body = subrs.get(i).copied().unwrap_or_default();
        literal_calls(body)
            .into_iter()
            .filter_map(|c| usize::try_from(c).ok().filter(|&c| c < subrs.len()))
            .collect()
    };
    let mut stack = vec![(root, callees(root), 0usize)];
    if let Some(slot) = memo.get_mut(root) {
        if let Some(cost) = *slot {
            return cost;
        }
        *slot = Some(0);
    }
    while let Some((i, calls, next)) = stack.last_mut() {
        if let Some(&callee) = calls.get(*next) {
            *next += 1;
            if let Some(slot) = memo.get_mut(callee)
                && slot.is_none()
            {
                *slot = Some(0);
                let calls = callees(callee);
                stack.push((callee, calls, 0));
            }
            continue;
        }
        let (i, calls) = (*i, std::mem::take(calls));
        let own = subrs.get(i).map_or(0, |b| b.len());
        let cost = calls.iter().fold(own, |sum, &c| {
            sum.saturating_add(memo.get(c).copied().flatten().unwrap_or(0))
        });
        if let Some(slot) = memo.get_mut(i) {
            *slot = Some(cost);
        }
        stack.pop();
    }
    memo.get(root).copied().flatten().unwrap_or(0)
}

/// The numbers pushed immediately before each `callsubr` (Type 1
/// operator 10) in a decrypted Type 1 charstring (T1 Format §6.2).
fn literal_calls(data: &[u8]) -> Vec<i32> {
    let mut calls = Vec::new();
    let mut last = None;
    let mut at = 0;
    while let Some(&b) = data.get(at) {
        let byte = |k: usize| data.get(at + k).copied().map_or(0, i32::from);
        let (value, len) = match b {
            32..=246 => (Some(i32::from(b) - 139), 1),
            247..=250 => (Some((i32::from(b) - 247) * 256 + byte(1) + 108), 2),
            251..=254 => (Some(-(i32::from(b) - 251) * 256 - byte(1) - 108), 2),
            255 => {
                let v = data
                    .get(at + 1..at + 5)
                    .and_then(|s| <[u8; 4]>::try_from(s).ok())
                    .map(i32::from_be_bytes);
                (v, 5)
            }
            12 => (None, 2),
            _ => (None, 1),
        };
        if b == 10
            && let Some(n) = last
        {
            calls.push(n);
        }
        last = value;
        at += len;
    }
    calls
}

#[cfg(test)]
// Test code: a failed expectation should panic with its message.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    #[test]
    fn literal_calls_reads_the_number_before_each_callsubr() {
        // `5 callsubr 300 callsubr return` with 300 in the two-byte form.
        let data = [144, 10, 247, 192, 10, 11];
        assert_eq!(literal_calls(&data), [5, 300]);
    }

    #[test]
    fn a_fanning_chain_expands_past_the_ceiling() {
        // Each subroutine calls the next ten times: 10^9 bodies at the end.
        let body: Vec<u8> = (0..10).flat_map(|_| [0, 10]).chain([11]).collect();
        let mut subrs: Vec<Vec<u8>> = (0..10)
            .map(|i| {
                let mut b = body.clone();
                for pair in b.chunks_mut(2).take(10) {
                    pair[0] = u8::try_from(139 + i + 1).unwrap();
                }
                b
            })
            .collect();
        subrs.push(vec![11]);
        let refs: Vec<&[u8]> = subrs.iter().map(Vec::as_slice).collect();
        let mut memo = vec![None; refs.len()];
        assert!(expansion(&refs, 0, &mut memo) > MAX_GLYPH_CHARSTRING_BYTES);
        let mut memo = vec![None; refs.len()];
        assert!(expansion(&refs, 8, &mut memo) < 1000);
    }
}
