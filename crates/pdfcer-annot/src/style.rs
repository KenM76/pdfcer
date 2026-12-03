//! Small annotation value types and dictionary readers shared by every
//! annotation-aware module: device [`Color`], [`BorderDash`], text-markup
//! [`Quad`], and the `/BS`, `/DA` and number-array readers (ISO 32000-1
//! §12.5). Lifted out of `pdfcer-core`'s `annot_author` so readers below
//! the edit session can use them; core re-exports each at its old path.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use crate::options::QuadPointOrder;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_model::writer::content::ContentBuilder;

/// A device colour for a markup annotation's stroke/fill and its `/C` /
/// `/IC` arrays (§12.5.6). The array length selects the device colour
/// space exactly as §8.6.3 does: 1 → DeviceGray, 3 → DeviceRGB,
/// 4 → DeviceCMYK (0 → "no colour / transparent", handled by the callers
/// that accept `Option<Color>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    /// DeviceGray (0.0 = black, 1.0 = white).
    Gray(f64),
    /// DeviceRGB, each channel 0.0–1.0.
    Rgb(f64, f64, f64),
    /// DeviceCMYK, each channel 0.0–1.0.
    Cmyk(f64, f64, f64, f64),
}

impl Color {
    /// The `/C` / `/IC` array form (§12.5.6): 1, 3 or 4 numbers.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn to_array(self) -> Object {
        let nums = match self {
            Self::Gray(g) => vec![g],
            Self::Rgb(r, g, b) => vec![r, g, b],
            Self::Cmyk(c, m, y, k) => vec![c, m, y, k],
        };
        Object::Array(nums.into_iter().map(Object::Real).collect())
    }

    /// Apply as the stroking colour in the content stream (§8.6 device
    /// operators). Must be emitted before the path (W-E).
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn apply_stroke(self, b: &mut ContentBuilder) {
        match self {
            Self::Gray(g) => b.set_stroke_gray(g),
            Self::Rgb(r, g, bl) => b.set_stroke_rgb(r, g, bl),
            Self::Cmyk(c, m, y, k) => b.set_stroke_cmyk(c, m, y, k),
        }
    }

    /// The colour as three 0..1 `DeviceRGB` numbers: what pdfcer renders it
    /// as, so a shell's swatch matches the page. Gray is exact; CMYK goes
    /// through `crate::color::cmyk_to_srgb`. Also the value written for a
    /// key the standard types as RGB (a Redact `/IC`, Table 192).
    ///
    /// ```
    /// use pdfcer_annot::style::Color;
    /// assert_eq!(Color::Gray(0.5).to_device_rgb(), [0.5, 0.5, 0.5]);
    /// let [r, g, b] = Color::Cmyk(0.0, 0.0, 0.0, 1.0).to_device_rgb();
    /// assert!(r < 0.3 && g < 0.3 && b < 0.3);
    /// ```
    #[must_use]
    pub fn to_device_rgb(self) -> [f64; 3] {
        let srgb = |v: [f32; 3]| v.map(f64::from);
        match self {
            Self::Gray(g) => [g, g, g],
            Self::Rgb(r, g, b) => [r, g, b],
            #[allow(clippy::cast_possible_truncation)] // colour channels are 0..1
            Self::Cmyk(c, m, y, k) => srgb(pdfcer_color::color::cmyk_to_srgb(
                c as f32, m as f32, y as f32, k as f32,
            )),
        }
    }

    /// Apply as the non-stroking (fill) colour in the content stream.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn apply_fill(self, b: &mut ContentBuilder) {
        match self {
            Self::Gray(g) => b.set_fill_gray(g),
            Self::Rgb(r, g, bl) => b.set_fill_rgb(r, g, bl),
            Self::Cmyk(c, m, y, k) => b.set_fill_cmyk(c, m, y, k),
        }
    }
}

/// A dashed annotation border — `/BS` `<< /S /D /D [..] >>` (§12.5.4,
/// Table 166).
///
/// # Why this is a type and not a bare `Vec<f64>`
///
/// §8.4.3.6 constrains a dash array: every element is non-negative, and
/// they are **not all zero** (a pattern of all zeros describes a line that
/// is never on and never off, which is not a line). An empty array is the
/// standard's own spelling of *solid*. Those are three invariants a caller
/// would otherwise have to re-check at every use, so they are enforced once,
/// here, at construction — and [`Self::new`] returning `None` is what makes
/// a malformed dash in a foreign file **unreadable rather than infectious**.
///
/// # There is no phase, and that is the standard's doing, not an omission
///
/// The content-stream `d` operator takes an array **and a phase**
/// (§8.4.3.6), and [`pdfcer_model::writer::content::ContentBuilder::set_dash`]
/// accordingly takes both. Table 166's `/D` row does **not**: it carries the
/// array alone, and the specification states the phase *"shall be assumed
/// 0"*. So a border dash genuinely has one degree of freedom fewer than a
/// content-stream dash, and modelling a phase here would invent a value the
/// file cannot express and the reader must ignore. pdfcer emits phase `0`
/// when it bakes the appearance, because that is what the dictionary means.
///
/// # Default
///
/// Table 166 gives `/D` the default `[3]` — see [`Self::table_166_default`].
/// That is the pattern an annotation gets when it declares `/S /D` and no
/// `/D` array, and it is what pdfcer reads such an annotation as.
#[derive(Debug, Clone, PartialEq)]
pub struct BorderDash {
    /// Alternating on/off run lengths in points. Non-empty, all finite,
    /// all non-negative, not all zero — the invariant [`Self::new`] holds.
    pattern: Vec<f64>,
}

impl BorderDash {
    /// Build a dash from an on/off run-length array, validating §8.4.3.6.
    ///
    /// Returns `None` when the pattern cannot describe a dashed line:
    /// when it is empty (which *is* the standard's solid line, and so is
    /// not a dash), when any element is negative or non-finite, or when
    /// every element is zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_annot::style::BorderDash;
    ///
    /// assert!(BorderDash::new(vec![3.0]).is_some());
    /// assert!(BorderDash::new(vec![4.0, 2.0]).is_some());
    ///
    /// // Not dashes: solid, negative, and never-on.
    /// assert!(BorderDash::new(vec![]).is_none());
    /// assert!(BorderDash::new(vec![-1.0]).is_none());
    /// assert!(BorderDash::new(vec![0.0, 0.0]).is_none());
    /// ```
    #[must_use]
    pub fn new(pattern: impl Into<Vec<f64>>) -> Option<Self> {
        let pattern = pattern.into();
        if pattern.is_empty()
            || pattern.iter().any(|v| !v.is_finite() || *v < 0.0)
            || pattern.iter().all(|v| *v == 0.0)
        {
            return None;
        }
        Some(Self { pattern })
    }

    /// Table 166's default dash — `[3]`, i.e. 3 points on, 3 points off.
    ///
    /// This is what `/BS << /S /D >>` means when it carries no `/D` array,
    /// so it is what pdfcer reads such a border as rather than treating a
    /// declared-dashed border as solid.
    #[must_use]
    pub fn table_166_default() -> Self {
        Self { pattern: vec![3.0] }
    }

    /// The on/off run lengths, in points.
    #[must_use]
    pub fn pattern(&self) -> &[f64] {
        &self.pattern
    }

    /// The `/D` array as it is written into the border-style dictionary.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn to_array(&self) -> Object {
        Object::Array(self.pattern.iter().copied().map(Object::Real).collect())
    }
}

/// One text-markup quadrilateral (`/QuadPoints` group, §12.5.6.10),
/// authored in the Z / reading-order convention documented in the module
/// docs: upper-left, upper-right, lower-left, lower-right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    /// Upper-left `(x, y)`.
    pub ul: (f64, f64),
    /// Upper-right `(x, y)`.
    pub ur: (f64, f64),
    /// Lower-left `(x, y)`.
    pub ll: (f64, f64),
    /// Lower-right `(x, y)`.
    pub lr: (f64, f64),
}

impl Quad {
    /// A quad covering an axis-aligned rectangle — the marquee/dragged
    /// case (`markup__text_markup_quadpoints.md`: a Highlight over an
    /// image-only page is a geometry-only quad matching the dragged rect).
    #[must_use]
    pub fn from_rect(rect: Rect) -> Self {
        Self {
            ul: (rect.llx, rect.ury),
            ur: (rect.urx, rect.ury),
            ll: (rect.llx, rect.lly),
            lr: (rect.urx, rect.lly),
        }
    }

    /// Read one `/QuadPoints` group of eight in **any** corner order.
    ///
    /// Producers disagree (ambiguity `QP-A1`): §12.5.6.10 Table 179 walks the
    /// corners counterclockwise from the baseline start, Acrobat and most
    /// others write upper-left, upper-right, lower-left, lower-right, and
    /// bottom-left, bottom-right, top-left, top-right also occurs. Every one of
    /// them agrees on the one thing the spec states outright: the text runs
    /// along the edge from `(x1, y1)` to `(x2, y2)`. So that edge gives the
    /// reading direction, its left-hand normal gives "up", and the four corners
    /// are classified by projection onto the two — the two highest are the
    /// top, and within each pair the lower projection on the direction is the
    /// left. A degenerate first edge falls back to reading order as written.
    #[must_use]
    pub fn from_quad_points(q: &[f64; 8]) -> Self {
        let &[x1, y1, x2, y2, x3, y3, x4, y4] = q;
        let as_written = Self {
            ul: (x1, y1),
            ur: (x2, y2),
            ll: (x3, y3),
            lr: (x4, y4),
        };
        let (dx, dy) = (x2 - x1, y2 - y1);
        if !(dx.is_finite() && dy.is_finite()) || dx.hypot(dy) < 1e-9 {
            return as_written;
        }
        let up = |p: &(f64, f64)| -dy * p.0 + dx * p.1;
        let along = |p: &(f64, f64)| dx * p.0 + dy * p.1;
        let mut pts = [(x1, y1), (x2, y2), (x3, y3), (x4, y4)];
        // Stable, so a zero-height quad keeps the first edge on top — the
        // reading-order input comes back unchanged.
        pts.sort_by(|a, b| up(b).total_cmp(&up(a)));
        let [t0, t1, b0, b1] = pts;
        let order = |a: (f64, f64), b: (f64, f64)| {
            if along(&a) <= along(&b) {
                (a, b)
            } else {
                (b, a)
            }
        };
        let (ul, ur) = order(t0, t1);
        let (ll, lr) = order(b0, b1);
        Self { ul, ur, ll, lr }
    }

    /// The eight numbers `/QuadPoints` carries, in `order` (§12.5.6.10).
    ///
    /// The two orders differ **only in the last two corners** — reading order
    /// ends `LL, LR`, the counterclockwise walk ends `LR, LL`. That is the
    /// whole of ambiguity `QP-A1`, and it is why the wrong one draws a
    /// bow-tie: swapping the bottom pair crosses the edges.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn points(self, order: QuadPointOrder) -> [f64; 8] {
        let (a, b) = match order {
            QuadPointOrder::ReadingOrder => (self.ll, self.lr),
            QuadPointOrder::Counterclockwise => (self.lr, self.ll),
        };
        [
            self.ul.0, self.ul.1, self.ur.0, self.ur.1, a.0, a.1, b.0, b.1,
        ]
    }

    /// The axis-aligned bounds of this quad's four corners.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn bounds(self) -> Rect {
        let xs = [self.ul.0, self.ur.0, self.ll.0, self.lr.0];
        let ys = [self.ul.1, self.ur.1, self.ll.1, self.lr.1];
        Rect {
            llx: xs.iter().copied().fold(f64::INFINITY, f64::min),
            lly: ys.iter().copied().fold(f64::INFINITY, f64::min),
            urx: xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ury: ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
    }
}

/// Read `/BS` (else `/Border`'s dash) back into a [`BorderDash`] — the
/// dash-preservation half of the border style (§12.5.4, Table 166).
///
/// Returns `Some` when the annotation declares a **dashed** border, and
/// `None` when it declares any other style, declares none, or declares a
/// `/D` array §8.4.3.6 does not admit.
///
/// # The two ways a file says "dashed", and why both are honoured
///
/// Table 166 splits the information across two keys: `/S /D` says *the
/// style is dashed* and `/D [..]` says *with this pattern*. They are
/// independently optional, so three of the four combinations occur:
///
/// | `/S` | `/D` | read as |
/// |---|---|---|
/// | `/D` | present | that pattern |
/// | `/D` | absent | [`BorderDash::table_166_default`] — `[3]`, the table's own default |
/// | absent | present | that pattern — see below |
/// | `/S` (or `/B`, `/I`, `/U`) | either | `None`; not a dash |
///
/// The third row is the interesting one. `/S` defaults to `/S` (solid), so
/// a literal reading makes `/BS << /D [4 2] >>` a **solid** border with a
/// dash array that means nothing. Producers nonetheless write it, and
/// Acrobat draws it dashed; reading it as solid would silently discard a
/// pattern the file went out of its way to state. pdfcer honours it, on the
/// same reasoning [`read_border_effect`] gives for clamping rather than
/// refusing an out-of-range `/I`: a reader that "corrects" a file into
/// losing more than the file got wrong has made the operator's document
/// worse, not more conformant.
///
/// # Why an invalid array degrades to `None` rather than failing the read
///
/// The same reason `/LE` degrades — see [`spec_from_dict`]. The border is
/// cosmetic and the geometry is not, so refusing to recolour a square
/// because its dash array is `[0 0]` would be a refusal with no upside.
/// The loss is disclosed by the caller (`DroppedProperty::DashPattern`),
/// which is what keeps the degradation from being silent.
///
/// # With no `/BS`, the dash is `/Border`'s fourth element
///
/// ISO 32000-1 §12.5.2 Table 164: `/Border [hr vr w [dash]]` may carry
/// *"an optional dash array defining a pattern of dashes and gaps"* (PDF 1.1),
/// and the whole array is *"ignored if a `BS` entry is present"*. So it is
/// read only when `/BS` is absent. ISO 32000-2 adds that its phase is 0,
/// which is the only phase [`BorderDash`] has.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn read_border_dash<G: ObjectGraph + ?Sized>(graph: &G, annot: &Dict) -> Option<BorderDash> {
    let bs = match annot.get(b"BS").map(|o| graph.resolve(o)) {
        Some(Object::Dict(bs)) => bs,
        Some(_) => return None,
        None => return border_array_dash(graph, annot),
    };
    // Table 166: /S defaults to /S (solid). /B, /I and /U are borders
    // pdfcer does not author and are not dashes either.
    let declared_dashed = match bs.get(b"S").map(|o| graph.resolve(o)) {
        Some(Object::Name(n)) => match n.as_bytes() {
            b"D" => true,
            _ => return None,
        },
        // /S absent: not dashed on its own, but a /D array present alongside
        // is honoured — see the doc comment's third row.
        _ => false,
    };
    match bs.get(b"D").map(|o| graph.resolve(o)) {
        Some(Object::Array(items)) => {
            let pattern: Vec<f64> = items
                .iter()
                .filter_map(|o| graph.resolve(o).as_number())
                .collect();
            // A /D that is present but unusable is a dropped pattern, not a
            // reason to call a declared-dashed border solid — fall back to
            // the table default in that case so /S /D still reads as dashed.
            BorderDash::new(pattern).or_else(|| declared_dashed.then(BorderDash::table_166_default))
        }
        _ => declared_dashed.then(BorderDash::table_166_default),
    }
}

/// `/Border`'s optional fourth element as a dash (Table 164).
fn border_array_dash<G: ObjectGraph + ?Sized>(graph: &G, annot: &Dict) -> Option<BorderDash> {
    let Object::Array(border) = graph.resolve(annot.get(b"Border")?) else {
        return None;
    };
    let Object::Array(items) = graph.resolve(border.get(3)?) else {
        return None;
    };
    let pattern: Vec<f64> = items
        .iter()
        .filter_map(|o| graph.resolve(o).as_number())
        .collect();
    BorderDash::new(pattern)
}

/// The size operand of the FIRST `Tf` in a `/DA` string or a content stream
/// (`Pass 287.0`).
///
/// Deliberately naive token scanning rather than a content parse: a `/DA` is
/// not a content stream at all (§12.7.3.3 calls it a sequence of operators),
/// and a stamp's appearance contains exactly one `Tf`, so "first" is "the
/// one".
///
/// Crate-visible and single. `edit.rs` needs the same answer when it
/// recovers a stamp's parameters from its appearance, and two copies of a
/// token scan is two chances to disagree about what a file says — the
/// duplication shape this project keeps recording.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn tf_size_in(bytes: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(bytes).ok()?;
    let tokens: Vec<&str> = text.split_ascii_whitespace().collect();
    let at = tokens.iter().position(|t| *t == "Tf")?;
    // `/Font size Tf` — the size is the token immediately before `Tf`.
    let size: f64 = tokens.get(at.checked_sub(1)?)?.parse().ok()?;
    (size > 0.0).then_some(size)
}

/// Read a key whose value is a flat array of numbers, resolving each
/// element (§7.3.10 substitutability lets any element be indirect).
///
/// Returns empty for an absent key or a non-array value; a non-numeric
/// element is skipped, which the callers then catch as a wrong-length
/// result rather than silently shifting coordinates — hence the exact
/// length matches at every call site.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn read_numbers<G: ObjectGraph + ?Sized>(graph: &G, annot: &Dict, key: &[u8]) -> Vec<f64> {
    match annot.get(key).map(|o| graph.resolve(o)) {
        Some(Object::Array(items)) => items
            .iter()
            .filter_map(|o| graph.resolve(o).as_number())
            .collect(),
        _ => Vec::new(),
    }
}

/// Turn a flat `[x1 y1 x2 y2 …]` array object into coordinate pairs,
/// dropping a trailing unpaired value.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn pairs_of<G: ObjectGraph + ?Sized>(obj: &Object, graph: &G) -> Vec<(f64, f64)> {
    let Some(items) = obj.as_array() else {
        return Vec::new();
    };
    let nums: Vec<f64> = items
        .iter()
        .filter_map(|o| graph.resolve(o).as_number())
        .collect();
    nums.as_chunks::<2>()
        .0
        .iter()
        .map(|&[x, y]| (x, y))
        .collect()
}

/// Widen an `/MK` component to the number the FILE said, not to the number
/// the `f32` happens to be.
///
/// [`MkColor`] stores components as `f32`, so `f64::from` widens the binary
/// value and `0.2` prints as `0.20000000298023224` — seventeen digits that
/// assert a precision the producer never wrote, in a content stream, once per
/// component. Round-tripping through `f32`'s shortest-round-trip `Display`
/// restores `0.2`.
///
/// This matters beyond tidiness: rule 3 makes a re-emitted object's bytes
/// part of the contract, and an appearance regenerated from a colour read out
/// of the same file should come back with the same digits it went in with.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn mk_component(v: f32) -> f64 {
    v.to_string().parse::<f64>().unwrap_or(f64::from(v))
}

impl Quad {
    /// The up-to-four axis-aligned strips covering `outer` minus `keep`:
    /// bottom and top span `outer`'s full width, left and right fill the
    /// band between them. `keep` is clamped to `outer`; empty strips are
    /// omitted, so a `keep` covering `outer` yields none.
    #[must_use]
    pub fn outside(keep: Rect, outer: Rect) -> Vec<Self> {
        let k = Rect::from_corners(
            keep.llx.clamp(outer.llx, outer.urx),
            keep.lly.clamp(outer.lly, outer.ury),
            keep.urx.clamp(outer.llx, outer.urx),
            keep.ury.clamp(outer.lly, outer.ury),
        );
        [
            (outer.llx, outer.lly, outer.urx, k.lly),
            (outer.llx, k.ury, outer.urx, outer.ury),
            (outer.llx, k.lly, k.llx, k.ury),
            (k.urx, k.lly, outer.urx, k.ury),
        ]
        .into_iter()
        .filter(|&(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
        .map(|(x0, y0, x1, y1)| Self::from_rect(Rect::from_corners(x0, y0, x1, y1)))
        .collect()
    }
}

/// A vector `pdfcer_geom::geometry::Rgb` as DeviceRGB, so an RGB swatch passes
/// straight to any verb taking a [`Color`]. Each `f32` component keeps its
/// shortest spelling (`0.3`, not `0.30000001192092896`).
impl From<pdfcer_geom::geometry::Rgb> for Color {
    fn from(c: pdfcer_geom::geometry::Rgb) -> Self {
        Self::Rgb(mk_component(c.r), mk_component(c.g), mk_component(c.b))
    }
}

impl From<Color> for pdfcer_fonts::vartext::TextColor {
    fn from(c: Color) -> Self {
        match c {
            Color::Gray(g) => pdfcer_fonts::vartext::TextColor::Gray(g),
            Color::Rgb(r, g, b) => pdfcer_fonts::vartext::TextColor::Rgb(r, g, b),
            Color::Cmyk(cy, m, y, k) => pdfcer_fonts::vartext::TextColor::Cmyk(cy, m, y, k),
        }
    }
}

/// A widget's border style (§12.5.4, **Table 166**).
///
/// pdfcer wrote no `/BS` at all until now, which is not the same as writing
/// nothing: Table 166 gives `/S` a default of `S` and `/W` a default of `1`,
/// so every field pdfcer authored had a solid one-point border by omission.
/// That was a real style choice made by not making one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderStyle {
    /// `S` — a solid rectangle. Table 166's default, and pdfcer's.
    #[default]
    Solid,
    /// `D` — dashed, using the `/D` dash array.
    Dashed,
    /// `B` — beveled, a solid border with an embossed highlight.
    Beveled,
    /// `I` — inset, a solid border with an engraved lowlight.
    Inset,
    /// `U` — underline, a single line along the bottom edge only.
    Underline,
}

impl BorderStyle {
    /// The `/S` name this style writes.
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Solid => b"S",
            Self::Dashed => b"D",
            Self::Beveled => b"B",
            Self::Inset => b"I",
            Self::Underline => b"U",
        }
    }

    /// A stable token for CLI arguments and disclosure lines.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Beveled => "beveled",
            Self::Inset => "inset",
            Self::Underline => "underline",
        }
    }
}

/// A widget's border, as authored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderSpec {
    /// The line style.
    pub style: BorderStyle,
    /// `/W` — the border width in points. **Zero means no border**, which
    /// Table 166 states explicitly; it is not a degenerate value to refuse.
    pub width: f64,
}

impl Default for BorderSpec {
    /// Table 166's own defaults: solid, one point. Chosen so that adding
    /// this type changed no existing output — a field authored before border
    /// styling existed is byte-identical to one authored with the default.
    fn default() -> Self {
        Self {
            style: BorderStyle::Solid,
            width: 1.0,
        }
    }
}

/// Where a widget is visible (§12.5.3, Table 165's `/F` flags).
///
/// Only the three combinations that make sense for a form field are offered.
/// The flag word admits others — `Invisible`, `NoZoom`, `ToggleNoView` — and
/// exposing every bit would let an operator author a field that is legal and
/// meaningless. This is the smaller, decidable surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    /// Visible on screen and printed. `/F 4` (`Print`) — pdfcer's long-standing
    /// hard-coded value, and still the default.
    #[default]
    VisibleAndPrints,
    /// On screen but never printed. `/F 0`.
    ///
    /// Table 165 on `Print`: *"If clear, never print the annotation,
    /// regardless of whether it is displayed on the screen."*
    ScreenOnly,
    /// Printed but not shown on screen. `/F 36` (`Print` + `NoView`).
    ///
    /// The inverse of `ScreenOnly`, and genuinely useful: a field that
    /// carries data onto paper without cluttering the working view.
    PrintOnly,
    /// Suppressed everywhere. `/F 2` (`Hidden`).
    ///
    /// Distinct from `NoView` and the distinction matters: Table 165 says
    /// `Hidden` means *"do not display or print … regardless of its
    /// annotation type"* — gone from screen AND print — whereas `NoView`
    /// suppresses only the screen and leaves printing to the `Print` flag.
    Hidden,
}

impl Visibility {
    /// The `/F` bits a visibility choice owns: `Hidden` (2), `Print` (4) and
    /// `NoView` (32), Table 165. Every other bit (`ReadOnly`, `Locked`,
    /// `NoZoom`, `LockedContents`, ...) is independent of visibility, so an
    /// edit that sets visibility preserves it and a reader ignores it.
    pub const FLAG_MASK: i64 = 2 | 4 | 32;

    /// `flags` with its visibility bits replaced by this choice's, every
    /// other bit kept.
    #[must_use]
    pub const fn apply_to(self, flags: i64) -> i64 {
        (flags & !Self::FLAG_MASK) | self.flags()
    }

    /// The `/F` value this choice writes.
    #[must_use]
    pub const fn flags(self) -> i64 {
        match self {
            Self::VisibleAndPrints => 4,
            Self::ScreenOnly => 0,
            Self::PrintOnly => 36,
            Self::Hidden => 2,
        }
    }

    /// A stable token for CLI arguments and disclosure lines.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::VisibleAndPrints => "visible",
            Self::ScreenOnly => "screen-only",
            Self::PrintOnly => "print-only",
            Self::Hidden => "hidden",
        }
    }
}

/// Where a push button's caption goes relative to its icon: `/MK /TP`
/// (ISO 32000-1 §12.5.6.19 Table 189).
///
/// # Examples
///
/// ```
/// use pdfcer_core::annot_author::CaptionPosition;
/// assert_eq!(CaptionPosition::from_tp(1), Some(CaptionPosition::IconOnly));
/// assert_eq!(CaptionPosition::CaptionBelow.to_tp(), 2);
/// assert_eq!(CaptionPosition::from_tp(7), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CaptionPosition {
    /// `0` — caption only, no icon. The default when `/TP` is absent.
    #[default]
    CaptionOnly,
    /// `1` — icon only, no caption.
    IconOnly,
    /// `2` — caption below the icon.
    CaptionBelow,
    /// `3` — caption above the icon.
    CaptionAbove,
    /// `4` — caption to the right of the icon.
    CaptionRight,
    /// `5` — caption to the left of the icon.
    CaptionLeft,
    /// `6` — caption overlaid directly on the icon.
    Overlaid,
}

impl CaptionPosition {
    /// The position a `/TP` integer names, or `None` outside `0..=6`.
    #[must_use]
    pub const fn from_tp(tp: i64) -> Option<Self> {
        Some(match tp {
            0 => Self::CaptionOnly,
            1 => Self::IconOnly,
            2 => Self::CaptionBelow,
            3 => Self::CaptionAbove,
            4 => Self::CaptionRight,
            5 => Self::CaptionLeft,
            6 => Self::Overlaid,
            _ => return None,
        })
    }

    /// The `/TP` integer.
    #[must_use]
    pub const fn to_tp(self) -> i64 {
        match self {
            Self::CaptionOnly => 0,
            Self::IconOnly => 1,
            Self::CaptionBelow => 2,
            Self::CaptionAbove => 3,
            Self::CaptionRight => 4,
            Self::CaptionLeft => 5,
            Self::Overlaid => 6,
        }
    }

    /// Whether this position draws the icon (everything but
    /// [`Self::CaptionOnly`]).
    #[must_use]
    pub const fn shows_icon(self) -> bool {
        !matches!(self, Self::CaptionOnly)
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // A short slice is a failing test, not a crash in the engine.
mod outside_tests {
    use super::*;

    fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect::from_corners(x0, y0, x1, y1)
    }

    #[test]
    fn a_centred_keep_leaves_four_strips_that_tile_the_rest() {
        let q = Quad::outside(r(10.0, 20.0, 30.0, 40.0), r(0.0, 0.0, 100.0, 100.0));
        assert_eq!(q.len(), 4);
        let area: f64 = q
            .iter()
            .map(|q| (q.ur.0 - q.ul.0) * (q.ul.1 - q.ll.1))
            .sum();
        assert!((area - (10_000.0 - 400.0)).abs() < 1e-9, "{area}");
    }

    #[test]
    fn a_keep_touching_an_edge_drops_that_strip() {
        let q = Quad::outside(r(0.0, 0.0, 50.0, 100.0), r(0.0, 0.0, 100.0, 100.0));
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].ll, (50.0, 0.0));
    }

    #[test]
    fn a_keep_covering_everything_leaves_nothing() {
        assert!(Quad::outside(r(-5.0, -5.0, 200.0, 200.0), r(0.0, 0.0, 100.0, 100.0)).is_empty());
    }
}
