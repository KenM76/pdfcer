//! A ce dimensions caption laid out as one or more stacked lines (`Pass 797.0`).
//!
//! A newline in the caption (LF, or CRLF) starts a new line. Lines stack at
//! the label size with a pitch of [`LINE_PITCH`] x the size, each centred on
//! the widest. Everything here is in the text's own frame: `u` runs along the
//! baseline, `p` is perpendicular to it, and the origin is the left end of the
//! BOTTOM line's baseline, which is where a single-line caption has always
//! started — so a one-line caption lays out exactly as it did before.

use crate::vector::Point;
use crate::writer::content::{ContentBuilder, Paint};

use super::author::BoundsAcc;

/// Baseline-to-baseline distance, as a multiple of the label size: normal
/// leading for a sans-serif caption.
pub(super) const LINE_PITCH: f64 = 1.2;

/// How far below the baseline the box reaches, as a multiple of the size
/// (Helvetica's descender, rounded).
const DESCENT: f64 = 0.3;

/// A caption split into lines, with each line's estimated width.
pub(super) struct LabelBlock<'a> {
    lines: Vec<(&'a str, f64)>,
    size: f64,
    /// The widest line's estimated width.
    pub(super) width: f64,
}

impl<'a> LabelBlock<'a> {
    pub(super) fn new(label: &'a str, size: f64) -> Self {
        let lines: Vec<(&str, f64)> = label
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .map(|l| (l, estimate_text_width(l, size)))
            .collect();
        let width = lines.iter().map(|l| l.1).fold(0.0, f64::max);
        Self { lines, size, width }
    }

    /// The height the lines above the bottom one add: `(n - 1) x pitch`.
    /// Zero for a single-line caption.
    pub(super) fn extra(&self) -> f64 {
        (self.lines.len() - 1) as f64 * self.size * LINE_PITCH
    }
}

/// The text's own frame in page space.
#[derive(Clone, Copy)]
pub(super) struct TextFrame {
    /// The left end of the bottom line's baseline.
    pub(super) origin: Point,
    /// Unit vector along the baseline.
    pub(super) u: (f64, f64),
    /// Unit vector perpendicular to it (towards the cap line).
    pub(super) p: (f64, f64),
}

impl TextFrame {
    fn at(self, du: f64, dv: f64) -> Point {
        let (o, (ux, uy), (px, py)) = (self.origin, self.u, self.p);
        Point::new(o.x + ux * du + px * dv, o.y + uy * du + py * dv)
    }
}

/// Paint the caption: the BASIC box when `boxed`, then the text, one line at
/// a time. Grows `bounds` to cover both and returns the caption's quad (the
/// four corners of its box, from the bottom line's descender to the top
/// line's cap line) and the number of characters WinAnsi could not encode.
pub(super) fn emit(
    b: &mut ContentBuilder,
    bounds: &mut BoundsAcc,
    block: &LabelBlock<'_>,
    frame: TextFrame,
    (font, boxed): (&[u8], bool),
) -> ([Point; 4], usize) {
    let (size, w, top) = (block.size, block.width, block.extra() + block.size);
    // Bounds from the rotated box's corners, not an axis-aligned guess — an
    // under-sized /Rect clips the value in every conforming reader.
    for du in [0.0, w] {
        for dv in [0.0, top] {
            bounds.add(frame.at(du, dv));
        }
        bounds.add(frame.at(du, -size * DESCENT));
    }
    // The BASIC box (Pass 69.1): a theoretically-exact value is drawn inside a
    // rectangle, and the box IS the notation. Drawn BEFORE the text so a
    // filled box cannot paint over the glyphs, and sized off the same block
    // the text uses so the two cannot disagree.
    if boxed {
        // Arithmetic kept in the pre-797.0 order so a one-line box bakes the
        // same bytes.
        let pad = size * 0.25;
        let (bw, bh) = (w + pad * 2.0, top + pad * 2.0);
        let (lo, hi) = (-pad - size * 0.25, bh - pad - size * 0.25);
        let quad = [
            frame.at(-pad, lo),
            frame.at(bw - pad, lo),
            frame.at(bw - pad, hi),
            frame.at(-pad, hi),
        ];
        b.move_to(quad[0].x, quad[0].y);
        for q in &quad[1..] {
            b.line_to(q.x, q.y);
        }
        b.close_subpath();
        b.paint(Paint::Stroke);
        for q in quad {
            bounds.add(q);
        }
    }
    let quad = [
        (0.0, -size * DESCENT),
        (w, -size * DESCENT),
        (w, top),
        (0.0, top),
    ]
    .map(|(du, dv)| frame.at(du, dv));

    let (ux, uy) = frame.u;
    let mut unmapped = 0;
    b.begin_text();
    b.set_font(font, size);
    for (i, &(line, lw)) in block.lines.iter().enumerate() {
        let o = frame.at((w - lw) / 2.0, block.extra() - i as f64 * size * LINE_PITCH);
        b.set_text_matrix(ux, uy, -uy, ux, o.x, o.y);
        // WinAnsi, not raw UTF-8: the label font is declared
        // `/WinAnsiEncoding`, so a multi-byte UTF-8 character would read as
        // one glyph per byte (a degree sign drew as `Â°`).
        let (bytes, miss) = crate::vartext::encode_winansi(line);
        unmapped += miss;
        b.show_text(&bytes);
    }
    b.end_text();
    (quad, unmapped)
}

/// A coarse text-width estimate (Helvetica averages ~0.5em per character) —
/// good enough to centre the baked label; exact centring is not load-bearing.
pub(super) fn estimate_text_width(label: &str, size: f64) -> f64 {
    label.chars().count() as f64 * size * 0.5
}
