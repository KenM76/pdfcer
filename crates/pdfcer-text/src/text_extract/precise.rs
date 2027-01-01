//! A glyph's placement in `f64`, and the methods of [`ExtractedGlyph`].

use super::{ExtractedGlyph, glyph_cell};
use pdfcer_model::page_tree::Rect;

/// [`ExtractedGlyph::x`], [`y`](ExtractedGlyph::y),
/// [`advance`](ExtractedGlyph::advance) and [`size`](ExtractedGlyph::size)
/// in `f64`.
///
/// The `f32` fields step by 0.000244 pt near x = 2,384 pt, half a device
/// pixel at 2,000 px per point. These are composed in `f64` from the
/// content stream's operands as written (`cm`, `Tm`, `Td`, `TJ` and every
/// form `/Matrix`), so a caret or selection box drawn from them stays on
/// the glyph the page render draws.
///
/// `Tfs`, `Tc`, `Tw`, `Tz`, `Ts` and the font's widths enter as the `f32`
/// values the walk holds, widened, which is also what the renderer
/// advances by; the origin of a glyph late in a long show string can
/// differ from the render's by a few `1e-7` of its advance per glyph
/// before it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct PreciseGlyph {
    /// Glyph origin x in default user space.
    pub x: f64,
    /// Glyph origin y in default user space.
    pub y: f64,
    /// Advance along [`ExtractedGlyph::direction`], a length.
    pub advance: f64,
    /// Effective font size in default user space.
    pub size: f64,
}

impl PreciseGlyph {
    /// A placement from its four values.
    #[must_use]
    pub const fn new(x: f64, y: f64, advance: f64, size: f64) -> Self {
        Self {
            x,
            y,
            advance,
            size,
        }
    }

    /// The placement of a glyph known only in `f32`, widened: for a
    /// synthesised [`ExtractedGlyph`] with no content stream behind it.
    #[must_use]
    pub fn from_f32(x: f32, y: f32, advance: f32, size: f32) -> Self {
        Self::new(x.into(), y.into(), advance.into(), size.into())
    }
}

impl ExtractedGlyph {
    /// The unit vector one quarter-turn counter-clockwise from
    /// [`Self::direction`] — "up" from the baseline, in the glyph's own
    /// frame.
    ///
    /// `(0.0, 1.0)` for ordinary horizontal text. This is what a caller
    /// drawing a caret, an I-beam or a `/QuadPoints` array needs
    /// alongside the direction, and publishing it removes the one place
    /// a consumer can get the handedness backwards.
    #[must_use]
    pub const fn up(&self) -> (f32, f32) {
        (-self.direction.1, self.direction.0)
    }

    /// The origin of the **next** glyph on this baseline —
    /// `origin + advance × direction`.
    ///
    /// Use this rather than `x + advance`, which is only correct when
    /// the run happens to be horizontal. See [`Self::advance`] for the
    /// one case where this is not exact (a negative §9.4.4 displacement,
    /// whose sign is not published).
    #[must_use]
    pub fn advance_end(&self) -> (f32, f32) {
        (
            self.x + self.advance * self.direction.0,
            self.y + self.advance * self.direction.1,
        )
    }

    /// The axis-aligned default-user-space bounds of this glyph's
    /// approximate cell — see [`glyph_cell`] for the approximation and
    /// for why it is one function rather than four expressions.
    #[must_use]
    pub fn cell(&self) -> Rect {
        glyph_cell(self.x, self.y, self.advance, self.size, self.direction)
    }

    /// [`Self::advance_end`] in `f64`, from [`Self::precise`]: where a
    /// caret after this glyph stands at deep zoom.
    #[must_use]
    pub fn advance_end64(&self) -> (f64, f64) {
        let (dx, dy) = (f64::from(self.direction.0), f64::from(self.direction.1));
        let p = self.precise;
        (p.x + p.advance * dx, p.y + p.advance * dy)
    }
}
