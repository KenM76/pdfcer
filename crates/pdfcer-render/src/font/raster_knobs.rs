//! Rasterisation knobs on [`RenderOptions`](super::RenderOptions): edge
//! antialiasing, stroke display, sub-pixel text outlines and glyph
//! rasterisation.

/// Whether the edges of filled and stroked shapes, clips and images are
/// antialiased (`Pass 700.1`).
///
/// # Why it can be turned off
///
/// Antialiasing gives each edge pixel a partial coverage and composites the
/// shapes one after another. Where two shapes ABUT — a knockout tile beside
/// its neighbour, a trapped object beside its hole — each covers half of the
/// shared pixels, and `½ over ½` leaves a quarter of the backdrop showing: a
/// faint seam the page does not contain. ISO 32000-1 §10.6.1 (a note) leaves
/// the algorithm to the device, and at print resolution the stair-step it hides is far
/// below what the eye resolves, while the seam is not.
///
/// `Off` paints each pixel whose centre the shape covers (§10.6.4 states that
/// rule for images; fills get [`SubPixelFill`]), so abutting shapes tile
/// exactly. It is a raster choice
/// only: no export writes it into a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum EdgeAntialiasing {
    /// Antialias every edge. The default, and right for a screen.
    #[default]
    On,
    /// Hard edges, so abutting shapes leave no seam. For print resolutions.
    Off,
    /// Smooth AND seam-free: the page is drawn with hard edges at
    /// [`SUPERSAMPLE_FACTOR`]× the requested resolution and box-filtered
    /// down. Abutting shapes tile exactly at the fine resolution, so no
    /// backdrop leaks between them, while every edge still gets
    /// `factor²` coverage levels. Costs `factor²` the pixels and time.
    Supersampled,
}

/// How a filled path smaller than an output pixel in both directions is
/// drawn.
///
/// ISO 32000-1 §10.6.4 (2.0 §10.7.4): a shape "shall be scan-converted by
/// painting any pixel whose square region intersects the shape, no matter
/// how small the intersection is", so "no shape ever disappears". Coverage
/// antialiasing composites each shape alone, so many abutting dots a pixel
/// apart in ink leave 1 − (1 − 1/n)ⁿ ≈ 63% of it, and a lone dot nearly
/// vanishes; only informative notes (§10.6.1, §11.3.7.2) permit that.
/// Strokes, glyphs, images and vector exports are unaffected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SubPixelFill {
    /// Paint every output pixel the path's bounds touch, fully. The default.
    #[default]
    Touched,
    /// Paint the path's coverage, as a larger fill is.
    Coverage,
}

/// The per-axis oversampling of [`EdgeAntialiasing::Supersampled`].
pub const SUPERSAMPLE_FACTOR: u32 = 4;

impl EdgeAntialiasing {
    /// Whether the rasterizer antialiases each edge itself. `false` for
    /// [`Self::Supersampled`], whose smoothing comes from the downsample.
    #[must_use]
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// Fine raster pixels per output pixel along each axis: 1, or
    /// [`SUPERSAMPLE_FACTOR`] for [`Self::Supersampled`]. Device-pixel
    /// thresholds (the thinnest stroke, sub-pixel culling) scale by it so
    /// they keep meaning one OUTPUT pixel.
    #[must_use]
    pub const fn pixel_factor(self) -> u32 {
        match self {
            Self::Supersampled => SUPERSAMPLE_FACTOR,
            Self::On | Self::Off => 1,
        }
    }
}

/// How strokes are drawn relative to their declared width (`Pass 254.0`).
///
/// A DISPLAY convention, set by a shell for its interactive canvas — NOT an
/// export knob. Every export (PNG/JPEG/SVG/EMF/DXF/PDF) renders with the
/// document's real widths; a hairline raster is a reading aid, never something
/// that follows the operator into a file (`pdfcer-gui` request 2026-09-05).
///
/// # Why an enum and not a `bool`
///
/// There is a **third**, opposite convention with an equal claim to the name
/// "thin lines": Acrobat's *enhance thin lines*, which thickens strokes that
/// would fall below one device pixel so they do not fade. `hairline: bool`
/// would then have to mean "one of the two", and the field would be unable to
/// say which. It is not implemented here — it is only the reason the shape of
/// this type is an enum.
///
/// # Where the spec sits, and where it does not
///
/// ISO 32000-1 §8.4.3.2 defines the line-width parameter and gives `0 w` the
/// meaning *"the thinnest line that can be rendered at device resolution: 1
/// device pixel wide"*, and §10.6.4 *Scan Conversion Rules* (renumbered
/// §10.7.4 in ISO 32000-2) sets the minimum-coverage floor that keeps a
/// sub-pixel stroke visible. Both are FLOORS, and pdfcer implements them in
/// [`Actual`](Self::Actual) — see the floor in `Interpreter::stroke_params`.
///
/// **No clause authorises a ceiling.** Thinning a stroke the file declared
/// wide has no basis in the standard and is not offered as one: it is a
/// reading aid the operator switches on, applied at display time only, and it
/// never reaches emitted bytes (`w`, `/LW` and `/SA` round-trip untouched
/// under R34 — this is a render-radius decision, like the zoom). The standard
/// does not even contain the word *hairline*: measured zero hits in ISO
/// 32000-1 and zero in ISO 32000-2, so it is an industry term used here for
/// what it communicates, never cited as a spec concept.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum StrokeDisplay {
    /// Draw every stroke at its declared width, mapped through the CTM (with
    /// the pre-existing one-device-pixel floor, §8.4.3.2). The default.
    #[default]
    Actual,
    /// The CAD "line weights OFF" convention (AutoCAD `LWDISPLAY` off): CAP
    /// every stroke's DEVICE width at one pixel, so a fat 8 px stroke reads as
    /// 1 px and adjacent geometry stops merging into a blob. A CEILING, not a
    /// set — combined with pdfcer's existing sub-pixel floor, every stroke
    /// ends up ~1 device pixel. FILLS are untouched (only `S`/`s`/`B`/`B*`
    /// strokes change): a filled region is geometry, not a drafting weight.
    /// This is the OPPOSITE of Acrobat's "enhance thin lines" (which makes thin
    /// things thicker); this makes thick things thinner.
    ///
    /// # A CEILING, not a set — what happens to an already-thin stroke
    ///
    /// Nothing. A stroke whose device width is already at or below one pixel
    /// is drawn exactly as [`Actual`](Self::Actual) would draw it: one device
    /// pixel for a path stroke (pdfcer's §8.4.3.2/§10.6.4 floor), and for a
    /// stroked glyph outline whatever [`TextStrokeWidth`] says, in both
    /// modes. A page of hairlines therefore renders **byte-identically**
    /// with this mode on and off, and `Diagnostics::strokes_hairlined` reports
    /// `0` for it. The mode can only ever remove weight, never add it.
    ///
    /// # What it applies to
    ///
    /// Every stroking paint, because the cap lives at the single point where
    /// stroke geometry is resolved: path strokes (`S`, `s`, `B`, `B*`, `b`,
    /// `b*`), stroked TEXT (§9.3.6 render modes 1/2/5/6 — §9.3.6 requires the
    /// line width to be interpreted in user space for text exactly as for a
    /// path, so a stroked title block thins with the drawing rather than
    /// standing out against it), and the same operators inside form XObjects,
    /// tiling patterns, Type 3 glyph procedures and annotation appearance
    /// streams. Dash patterns, caps, joins and the miter limit are untouched:
    /// a dashed centreline stays a dashed centreline, drawn thin.
    Hairline,
    /// Every stroke drawn at exactly `device_px` DEVICE pixels, whatever
    /// width the file declared, thinner and thicker alike: the print
    /// "line weights off, one fixed width" option (G039).
    ///
    /// Device pixels because that is the space the stroke is resolved in; a
    /// print shell converts millimetres or points with the job's resolution
    /// (`mm / 25.4 × dpi`). Same reach as [`Hairline`](Self::Hairline):
    /// path strokes, stroked text, forms, patterns, Type 3 procedures and
    /// appearance streams; dashes, caps and joins untouched; fills untouched.
    ///
    /// Unlike `Hairline` this is a SET, so it can make a line thicker.
    /// `Diagnostics::strokes_width_fixed` counts the strokes whose width it
    /// changed in either direction. A non-finite or non-positive `device_px`
    /// renders as [`Actual`](Self::Actual) and counts nothing.
    Fixed {
        /// The stroke width, in device pixels.
        device_px: f32,
    },
}

/// Bitwise on `device_px`, so equality is a true equivalence (reflexive even
/// for NaN) and agrees with [`Hash`].
impl PartialEq for StrokeDisplay {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Actual, Self::Actual) | (Self::Hairline, Self::Hairline) => true,
            (Self::Fixed { device_px: a }, Self::Fixed { device_px: b }) => {
                a.to_bits() == b.to_bits()
            }
            _ => false,
        }
    }
}

impl Eq for StrokeDisplay {}

impl std::hash::Hash for StrokeDisplay {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        if let Self::Fixed { device_px } = self {
            device_px.to_bits().hash(state);
        }
    }
}

/// How a stroked glyph outline (text render modes 1, 2, 5 and 6, ISO
/// 32000-2 §9.3.6) thinner than one device pixel is drawn (`Pass 995.0`).
///
/// Path strokes (`S`, `s`, `B`, `b` and their starred forms, including those
/// inside Type 3 glyph procedures) always take the one-pixel floor; this
/// knob reaches only the outline the text render mode adds to a glyph. A
/// line width of exactly `0` is one device pixel under both values
/// (§8.4.3.2: "the thinnest line that can be rendered at device
/// resolution").
///
/// # Why there are two
///
/// ISO 32000-1 §10.6.4 (§10.7.4 in ISO 32000-2) paints every pixel a shape
/// touches, which on a bilevel device is a one-pixel floor; §11.3.7.2 NOTE 1
/// lets an antialiasing renderer express boundary coverage as fractional
/// shape instead, and a sub-pixel stroke is all boundary. Word writes
/// synthetic bold as a fill plus a ~0.3 pt outline in mode 2, so at small
/// sizes a floored outline adds a whole pixel round every edge, closes the
/// counters of dense glyphs and turns the text into a blob.
///
/// # Example
///
/// ```
/// use pdfcer_render::{RenderOptions, TextStrokeWidth};
///
/// assert_eq!(RenderOptions::default().text_stroke_width, TextStrokeWidth::TrueWidth);
/// let floor = RenderOptions::default().with_text_stroke_width(TextStrokeWidth::OnePixelFloor);
/// assert_eq!(floor.text_stroke_width, TextStrokeWidth::OnePixelFloor);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum TextStrokeWidth {
    /// The outline is drawn at its real device width, its edge coverage
    /// taken as shape. Under [`EdgeAntialiasing::On`] coverage comes from the
    /// rasteriser's 4×4 sample grid, so an axis-aligned edge's width is
    /// resolved to a quarter pixel: exact when the edges lie on that grid
    /// and unbiased over sub-pixel placement. The bilevel rasters keep a
    /// floor of one of THEIR pixels, so the outline cannot vanish (§10.6.4):
    /// one output pixel under [`EdgeAntialiasing::Off`] (the same as
    /// [`Self::OnePixelFloor`]) and one fine pixel under
    /// [`EdgeAntialiasing::Supersampled`]. The default.
    #[default]
    TrueWidth,
    /// Every outline is at least one device pixel wide, the same floor as a
    /// path stroke.
    OnePixelFloor,
}

impl super::RenderOptions {
    /// Set how a sub-pixel glyph outline is drawn, returning `self` for
    /// chaining. See [`TextStrokeWidth`].
    #[must_use]
    pub const fn with_text_stroke_width(mut self, mode: TextStrokeWidth) -> Self {
        self.text_stroke_width = mode;
        self
    }
}

/// A stroke's width in user space before any [`StrokeDisplay`] ceiling:
/// `declared`, raised to `one_px` (one OUTPUT pixel in user space) unless it
/// is a glyph outline under `text`'s [`TextStrokeWidth::TrueWidth`]. `0` is
/// always `one_px` (§8.4.3.2). `text` is `None` for a path stroke.
pub(crate) fn floored_stroke_width(
    declared: f32,
    one_px: f32,
    text: Option<(TextStrokeWidth, EdgeAntialiasing)>,
) -> f32 {
    if declared <= 0.0 {
        return one_px;
    }
    #[allow(clippy::cast_precision_loss)] // the factor is single-digit
    let floor = match text {
        Some((TextStrokeWidth::TrueWidth, EdgeAntialiasing::On)) => 0.0,
        Some((TextStrokeWidth::TrueWidth, EdgeAntialiasing::Supersampled)) => {
            one_px / SUPERSAMPLE_FACTOR as f32
        }
        _ => one_px,
    };
    declared.max(floor)
}

/// How glyph outlines are rasterised (`Pass 966.5`).
///
/// A raster choice only: nothing is written into a file, and text
/// extraction, hit-testing and every vector export are unaffected.
///
/// # What `Fast` trades
///
/// `Fast` rasterises a glyph once per (font, glyph, device size and
/// rotation, sub-pixel position rounded to a quarter pixel) into a coverage
/// mask and composites that mask for every repeat. A repeated glyph may sit
/// up to an eighth of a pixel from where `Exact` puts it, which moves
/// antialiased edge pixels by a few levels; layout, advance widths and
/// colour are unchanged. Paints the mask cannot reproduce faithfully take
/// the exact route regardless: stroked, clipping or invisible text render
/// modes, patterns, soft masks, non-`Normal` blend modes, overprint,
/// knockout groups, separations, banded rasters and glyphs larger than a
/// cached mask. A recorded display list (`record_page`) always fills
/// glyphs exactly, so its replay matches an `Exact` render, not a `Fast`
/// one.
///
/// # It is DISCLOSED, not silent (rule 4)
///
/// `Diagnostics::glyphs_from_mask_cache` counts the glyphs a render
/// composited from a cached mask, so a raster says whether it took this
/// route and how often.
///
/// # Example
///
/// ```
/// use pdfcer_render::{GlyphRaster, RenderOptions};
///
/// assert_eq!(RenderOptions::default().glyph_raster, GlyphRaster::Area);
/// let exact = RenderOptions::default().with_glyph_raster(GlyphRaster::Exact);
/// assert_eq!(exact.glyph_raster, GlyphRaster::Exact);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum GlyphRaster {
    /// Composite each repeat of a glyph from a cached coverage mask, at a
    /// quarter-pixel position, each mask drawn by `tiny-skia`'s fill: text
    /// pages render markedly faster than [`Self::Exact`], at a sub-pixel
    /// cost on edge pixels.
    Fast,
    /// Fill every glyph's outline where it falls. Byte-identical to the
    /// renderer without a mask cache; for pixel comparisons and reference
    /// renders.
    Exact,
    /// [`Self::Fast`] with each mask rasterised by pdfcer's own exact-area
    /// rasteriser (`pdfcer-coverage`) instead of `tiny-skia`'s fill: the
    /// same cache, positions, fallbacks and disclosure. A mask byte is the
    /// rounded area of its pixel the outline covers, so edge pixels differ
    /// from `Fast` (about 10 of 255 levels on average) and nothing else
    /// does. Hard-edged text ([`EdgeAntialiasing::Off`] and
    /// [`EdgeAntialiasing::Supersampled`]) uses the same masks as `Fast`.
    /// The default: a new mask costs about a third of `Fast`'s.
    #[default]
    Area,
}
