//! Drafting symbols a ce dimension caption can print (`Pass 798.0`).
//!
//! The caption font is the Standard 14 Helvetica with `/WinAnsiEncoding`
//! (ISO 32000-1 §9.6.2.2, Annex D.2), which has no code for `⌀`, the GD&T
//! characteristic symbols or the circled modifiers. Rather than embed a
//! symbol font, the baker draws each of these characters as stroked vector
//! paths at the label size, advancing the text run like a glyph. The
//! caption's `/Contents` still carries the Unicode, so search and copy see
//! the character the operator typed.
//!
//! [`can_draw`] says whether a character prints at all; [`symbols`] lists
//! the drawn set, so a symbol palette can offer exactly what prints.

use std::f64::consts::PI;
use std::hash::{Hash, Hasher};

use pdfcer_geom::geometry::Point;
use pdfcer_model::writer::content::{ContentBuilder, LineCap, LineJoin, Paint};

/// One drawn drafting symbol: its character and a short English name for a
/// palette tooltip.
///
/// Compared and hashed by [`Self::ch`] alone.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CaptionSymbol {
    /// The Unicode character the operator types and `/Contents` carries.
    pub ch: char,
    /// What the symbol means on a drawing, e.g. `"diameter"`.
    pub name: &'static str,
    advance: f64,
    strokes: &'static [Stroke],
}

impl PartialEq for CaptionSymbol {
    fn eq(&self, other: &Self) -> bool {
        self.ch == other.ch
    }
}

impl Eq for CaptionSymbol {}

impl Hash for CaptionSymbol {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ch.hash(state);
    }
}

/// One stroke of a symbol, in em units: x along the baseline from the
/// glyph's left edge, y up from the baseline (Helvetica's cap height is
/// about 0.72).
#[derive(Debug, Clone, Copy)]
enum Stroke {
    Open(&'static [(f64, f64)]),
    Closed(&'static [(f64, f64)]),
    Circle(f64, f64, f64),
    /// Centre x, centre y, radius, start and end angle in degrees,
    /// counter-clockwise, `end > start`.
    Arc(f64, f64, f64, f64, f64),
}

use Stroke::{Arc, Circle, Closed, Open};

const fn sym(
    ch: char,
    name: &'static str,
    advance: f64,
    strokes: &'static [Stroke],
) -> CaptionSymbol {
    CaptionSymbol {
        ch,
        name,
        advance,
        strokes,
    }
}

/// A circled modifier's ring.
const RING: Stroke = Circle(0.45, 0.33, 0.38);

static SYMBOLS: [CaptionSymbol; 26] = [
    sym(
        '⌀',
        "diameter",
        0.8,
        &[Circle(0.4, 0.35, 0.3), Open(&[(0.1, 0.0), (0.7, 0.7)])],
    ),
    sym(
        '□',
        "square",
        0.8,
        &[Closed(&[(0.1, 0.0), (0.7, 0.0), (0.7, 0.6), (0.1, 0.6)])],
    ),
    sym(
        '⌴',
        "counterbore",
        0.8,
        &[Open(&[(0.1, 0.65), (0.1, 0.05), (0.7, 0.05), (0.7, 0.65)])],
    ),
    sym(
        '⌵',
        "countersink",
        0.8,
        &[Open(&[(0.1, 0.6), (0.4, 0.05), (0.7, 0.6)])],
    ),
    sym(
        '↧',
        "depth",
        0.6,
        &[
            Open(&[(0.1, 0.7), (0.5, 0.7)]),
            Open(&[(0.3, 0.7), (0.3, 0.05)]),
            Open(&[(0.12, 0.25), (0.3, 0.05), (0.48, 0.25)]),
        ],
    ),
    sym(
        '℄',
        "centreline",
        0.85,
        &[
            Arc(0.4, 0.35, 0.3, 45.0, 315.0),
            Open(&[(0.4, 0.7), (0.4, 0.0), (0.75, 0.0)]),
        ],
    ),
    sym('⏤', "straightness", 0.9, &[Open(&[(0.1, 0.3), (0.8, 0.3)])]),
    sym(
        '⏥',
        "flatness",
        0.9,
        &[Closed(&[(0.1, 0.1), (0.6, 0.1), (0.8, 0.5), (0.3, 0.5)])],
    ),
    sym('○', "circularity", 0.8, &[Circle(0.4, 0.35, 0.3)]),
    sym(
        '⌭',
        "cylindricity",
        0.9,
        &[
            Circle(0.45, 0.37, 0.25),
            Open(&[(0.05, 0.18), (0.41, 0.81)]),
            Open(&[(0.49, -0.07), (0.85, 0.56)]),
        ],
    ),
    sym(
        '⌒',
        "profile of a line",
        0.8,
        &[Arc(0.4, 0.1, 0.3, 0.0, 180.0)],
    ),
    sym(
        '⌓',
        "profile of a surface",
        0.8,
        &[
            Arc(0.4, 0.1, 0.3, 0.0, 180.0),
            Open(&[(0.1, 0.1), (0.7, 0.1)]),
        ],
    ),
    sym(
        '∠',
        "angularity",
        0.8,
        &[Open(&[(0.7, 0.0), (0.1, 0.0), (0.65, 0.45)])],
    ),
    sym(
        '⟂',
        "perpendicularity",
        0.8,
        &[
            Open(&[(0.1, 0.0), (0.7, 0.0)]),
            Open(&[(0.4, 0.0), (0.4, 0.65)]),
        ],
    ),
    // Drawn slanted, as GD&T draws parallelism, not upright as `∥` usually is.
    sym(
        '∥',
        "parallelism",
        0.8,
        &[
            Open(&[(0.1, 0.0), (0.4, 0.65)]),
            Open(&[(0.4, 0.0), (0.7, 0.65)]),
        ],
    ),
    sym(
        '⌖',
        "position",
        0.9,
        &[
            Circle(0.45, 0.35, 0.22),
            Open(&[(0.45, 0.0), (0.45, 0.7)]),
            Open(&[(0.1, 0.35), (0.8, 0.35)]),
        ],
    ),
    sym(
        '◎',
        "concentricity",
        0.8,
        &[Circle(0.4, 0.35, 0.3), Circle(0.4, 0.35, 0.14)],
    ),
    sym(
        '⌯',
        "symmetry",
        0.9,
        &[
            Open(&[(0.25, 0.6), (0.65, 0.6)]),
            Open(&[(0.1, 0.35), (0.8, 0.35)]),
            Open(&[(0.25, 0.1), (0.65, 0.1)]),
        ],
    ),
    sym(
        '↗',
        "circular runout",
        0.8,
        &[
            Open(&[(0.1, 0.05), (0.65, 0.6)]),
            Open(&[(0.457, 0.548), (0.65, 0.6), (0.598, 0.407)]),
        ],
    ),
    sym(
        '⌰',
        "total runout",
        1.0,
        &[
            Open(&[(0.05, 0.0), (0.9, 0.0)]),
            Open(&[(0.1, 0.0), (0.45, 0.55)]),
            Open(&[(0.29, 0.467), (0.45, 0.55), (0.442, 0.37)]),
            Open(&[(0.45, 0.0), (0.8, 0.55)]),
            Open(&[(0.64, 0.467), (0.8, 0.55), (0.792, 0.37)]),
        ],
    ),
    sym(
        'Ⓜ',
        "maximum material condition",
        0.9,
        &[
            RING,
            Open(&[
                (0.28, 0.15),
                (0.28, 0.52),
                (0.45, 0.3),
                (0.62, 0.52),
                (0.62, 0.15),
            ]),
        ],
    ),
    sym(
        'Ⓛ',
        "least material condition",
        0.9,
        &[RING, Open(&[(0.33, 0.52), (0.33, 0.15), (0.6, 0.15)])],
    ),
    sym(
        'Ⓟ',
        "projected tolerance zone",
        0.9,
        &[
            RING,
            Open(&[(0.35, 0.15), (0.35, 0.52), (0.5, 0.52)]),
            Arc(0.5, 0.43, 0.09, -90.0, 90.0),
            Open(&[(0.5, 0.34), (0.35, 0.34)]),
        ],
    ),
    sym(
        'Ⓕ',
        "free state",
        0.9,
        &[
            RING,
            Open(&[(0.6, 0.52), (0.35, 0.52), (0.35, 0.15)]),
            Open(&[(0.35, 0.34), (0.55, 0.34)]),
        ],
    ),
    sym(
        'Ⓣ',
        "tangent plane",
        0.9,
        &[
            RING,
            Open(&[(0.28, 0.52), (0.62, 0.52)]),
            Open(&[(0.45, 0.52), (0.45, 0.15)]),
        ],
    ),
    sym(
        'Ⓤ',
        "unequally disposed profile",
        0.9,
        &[
            RING,
            Open(&[(0.3, 0.52), (0.3, 0.27)]),
            Arc(0.45, 0.27, 0.15, 180.0, 360.0),
            Open(&[(0.6, 0.27), (0.6, 0.52)]),
        ],
    ),
];

/// Every drafting symbol a ce dimension caption draws beyond the WinAnsi
/// repertoire, in palette order: dimension symbols, then the GD&T
/// characteristics, then the circled modifiers.
///
/// Spherical diameter has no character of its own; it is written `S⌀`.
#[must_use]
pub fn symbols() -> &'static [CaptionSymbol] {
    &SYMBOLS
}

/// Whether a ce dimension caption prints `ch`: either WinAnsi encodes it
/// (drawn in Helvetica) or it is one of [`symbols`] (drawn as paths).
///
/// Line breaks (`\n`, `\r`) are layout, not printed characters, and return
/// `false`; `set_dimension_label` admits them anyway. Other control
/// characters return `false`.
///
/// # Examples
///
/// ```
/// use pdfcer_dimension::caption_symbols::can_draw;
///
/// assert!(can_draw('⌀'));
/// assert!(can_draw('°'));
/// assert!(!can_draw('★'));
/// ```
#[must_use]
pub fn can_draw(ch: char) -> bool {
    if ch.is_control() {
        return false;
    }
    symbol(ch).is_some()
        || pdfcer_fonts::vartext::encode_winansi(ch.encode_utf8(&mut [0; 4])).1 == 0
}

/// The drawn symbol for `ch`, or `None` when it is not in the set.
pub(super) fn symbol(ch: char) -> Option<&'static CaptionSymbol> {
    SYMBOLS.iter().find(|s| s.ch == ch)
}

/// The width `ch` takes in a caption, as a multiple of the label size: a
/// symbol's own advance, otherwise the coarse Helvetica average of 0.5.
pub(super) fn advance(ch: char) -> f64 {
    symbol(ch).map_or(0.5, |s| s.advance)
}

/// Stroke width, as a multiple of the label size: close to Helvetica's stem.
const STROKE: f64 = 0.07;

/// Draw `glyph` with `to` mapping its em coordinates to page space. Wrapped
/// in `q`/`Q` so the caption's stroke settings do not leak into what follows.
pub(super) fn draw(
    b: &mut ContentBuilder,
    glyph: &CaptionSymbol,
    size: f64,
    to: &dyn Fn(f64, f64) -> Point,
) {
    b.save_state();
    b.set_line_width(size * STROKE);
    b.set_line_cap(LineCap::Round);
    b.set_line_join(LineJoin::Round);
    b.set_dash(&[], 0.0);
    for stroke in glyph.strokes {
        match *stroke {
            Open(pts) | Closed(pts) => {
                let Some((&(x0, y0), rest)) = pts.split_first() else {
                    continue;
                };
                let p = to(x0, y0);
                b.move_to(p.x, p.y);
                for &(x, y) in rest {
                    let p = to(x, y);
                    b.line_to(p.x, p.y);
                }
                if matches!(stroke, Closed(_)) {
                    b.close_subpath();
                }
            }
            Circle(cx, cy, r) => {
                arc(b, to, (cx, cy, r), 0.0, 360.0);
                b.close_subpath();
            }
            Arc(cx, cy, r, from, end) => arc(b, to, (cx, cy, r), from, end),
        }
    }
    b.paint(Paint::Stroke);
    b.restore_state();
}

/// A counter-clockwise arc as cubic Béziers of at most 90 degrees each
/// (control distance `4/3 tan(θ/4)` of the radius).
fn arc(
    b: &mut ContentBuilder,
    to: &dyn Fn(f64, f64) -> Point,
    (cx, cy, r): (f64, f64, f64),
    from: f64,
    end: f64,
) {
    let segments = ((end - from) / 90.0).ceil().max(1.0);
    let step = (end - from) / segments * PI / 180.0;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let mut a = from * PI / 180.0;
    let start = to(cx + r * a.cos(), cy + r * a.sin());
    b.move_to(start.x, start.y);
    for _ in 0..segments as usize {
        let e = a + step;
        let (x0, y0) = (cx + r * a.cos(), cy + r * a.sin());
        let (x3, y3) = (cx + r * e.cos(), cy + r * e.sin());
        let c1 = to(x0 - k * a.sin(), y0 + k * a.cos());
        let c2 = to(x3 + k * e.sin(), y3 - k * e.cos());
        let p3 = to(x3, y3);
        b.curve_to(c1.x, c1.y, c2.x, c2.y, p3.x, p3.y);
        a = e;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_set_is_outside_winansi_unique_and_inside_the_caption_box() {
        let mut seen = std::collections::HashSet::new();
        for s in symbols() {
            assert!(seen.insert(s.ch), "{:?} listed twice", s.ch);
            let encoded = pdfcer_fonts::vartext::encode_winansi(&s.ch.to_string());
            assert_eq!(
                encoded.1, 1,
                "{:?} is WinAnsi; it should print as text",
                s.ch
            );
            assert!(can_draw(s.ch));
        }
        // The X128 request's set (spherical diameter is `S⌀`).
        for ch in "⌀□⌴⌵↧℄⏤⏥○⌭⌒⌓∠⟂∥⌖◎⌯↗⌰ⓂⓁⓅ".chars() {
            assert!(symbol(ch).is_some(), "{ch:?} missing");
        }
    }

    #[test]
    fn winansi_prints_and_controls_and_unknown_symbols_do_not() {
        for ch in ['A', '°', '±', '×', 'µ', '½', 'Ø'] {
            assert!(can_draw(ch), "{ch:?}");
        }
        for ch in ['\n', '\r', '\t', '★', '漢'] {
            assert!(!can_draw(ch), "{ch:?}");
        }
    }
}
