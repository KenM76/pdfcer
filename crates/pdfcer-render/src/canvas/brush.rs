//! The owned description of a paint (`Brush`, `BrushSpec`, `SpotInk`) and
//! of a layer composite (`LayerPaint`).

use super::*;

/// What a paint is made of, in **owned** terms.
///
/// # Why this exists at all — `tiny_skia::Paint` cannot be stored
///
/// `Paint<'a>` holds `Shader<'a>`, and the image shader
/// ([`Pattern`]) **borrows the texel pixmap it samples**. A recorder that
/// tried to keep a `Paint` around would be keeping a borrow of a buffer
/// the interpreter is about to drop. So a paint is decomposed into owned
/// parts on the way in and rebuilt on the way out — which is also why
/// `BrushSpec::to_paint` is the single place the rebuild happens, and
/// why it must reproduce the old inline construction exactly.
#[derive(Debug, Clone)]
pub enum Brush {
    /// A solid colour, stored as the **8-bit RGBA quadruple** rather than
    /// a `tiny_skia::Color`.
    ///
    /// Deliberate: the interpreter's `solid()` has always built its paint
    /// with `Paint::set_color_rgba8`, so storing floats and converting
    /// back would re-run a lossy quantisation and could land a step away
    /// from the byte the old code produced. Storing what was actually
    /// handed to `tiny_skia` removes the question.
    Solid {
        /// `[r, g, b, a]`, already quantised exactly as the call site did.
        rgba: [u8; 4],
    },
    /// An image, sampled through [`Pattern`] over §8.9.4's unit square.
    ///
    /// Constructed **only** by the recording branch of
    /// `Canvas::fill_image`: paint mode builds its shader straight off
    /// the interpreter's borrow, so the texel copy this variant implies is
    /// paid exactly where something will read it back.
    /// A native gradient (`Pass 248.3`) — recorded by the EXPORT recorder
    /// only, so an SVG can write `<linearGradient>`/`<radialGradient>`
    /// instead of a raster. Replay paints it through tiny-skia's own
    /// gradient shaders, `Pad` spread; the `Extend` = false ends that
    /// SVG expresses as a clip are approximated by `Pad` on replay, which
    /// no cache ever sees (cache mode still refuses shadings).
    Gradient(Arc<crate::shading::GradientSpec>),
    Image {
        /// The decoded texels, owned because the interpreter's own copy
        /// goes out of scope while a display list outlives the walk.
        texels: Arc<Pixmap>,
        /// Nearest or bilinear, as chosen by `/Interpolate` and the
        /// operator's minification setting (`IM-A1`).
        quality: FilterQuality,
        /// Image space to user space (the unit-square flip).
        transform: Transform,
        /// The fill's constant alpha, `/ca` (§11.6.4.4): 1.0 for opaque.
        opacity: f32,
    },
}

/// A [`Brush`] plus the two paint-level flags that are not part of the
/// brush itself: §11.3.5's blend mode and the anti-alias switch.
///
/// Kept separate from [`Brush`] because both flags are properties of *this
/// paint*, not of the colour or image being painted with — an image's
/// anti-alias flag, in particular, is a function of the CTM
/// (`image_edge_needs_antialiasing`), not of the image.
#[derive(Debug, Clone)]
pub struct BrushSpec {
    /// What to paint with.
    pub brush: Brush,
    /// §11.3.5 `/BM`, carried on the paint so path fill, path stroke,
    /// glyph fill and glyph stroke cannot come to disagree about it.
    pub blend: BlendMode,
    /// Whether tiny_skia anti-aliases this paint's edges.
    pub anti_alias: bool,
    /// The paint's SPOT colorants and their tints, when the file stated
    /// any — the half [`Self::cmyk`] structurally cannot carry.
    ///
    /// Empty for every process colour space, which is 98.6 % of a
    /// 4,023-file corpus, so the common paint allocates nothing.
    ///
    /// # Why the LUT rides along, and why it is an `Arc`
    ///
    /// A spot colorant's appearance comes from its **tint transform**
    /// (§8.6.6.4), which is a property of the colour space and is
    /// therefore knowable only in the interpreter. The colorant buffer,
    /// which is where the tint has to arrive, sees only a `BrushSpec`. So
    /// the curve has to travel with the paint.
    ///
    /// It is sampled **once per colorant per document**, cached in the
    /// interpreter, and shared by `Arc` — so cloning a `BrushSpec`
    /// (which happens per paint, and again inside every knockout split)
    /// is a refcount bump rather than 256 samples of a PostScript
    /// calculator function. Putting a `SpotLut` here by value would
    /// reintroduce exactly the per-paint cost the type was created to
    /// avoid.
    pub spots: Vec<SpotInk>,
    /// The paint's colour as **process tints only** — the four process
    /// channels this source actually named, with everything else zero —
    /// for use when [`Self::spots`] are deposited into their own planes.
    ///
    /// # Why this is a THIRD colour field and not a refinement of `cmyk`
    ///
    /// [`Self::cmyk`] is the colour **flattened**: for a `/Separation` over
    /// a `DeviceCMYK` alternate it is the tint transform's own output,
    /// which is what `Pass 140.1` established as the right paint colour and
    /// what makes a spot FILL and a spot IMAGE of the same tint agree.
    ///
    /// That is correct exactly while the spot has nowhere else to go. The
    /// moment its tint is also deposited into a plane, the flattened value
    /// lays the SAME INK DOWN A SECOND TIME — the collapse multiplies the
    /// plane's contribution into a process colour that already contains it.
    ///
    /// Not theoretical: the first cut of the deposit did exactly this, and
    /// `devicen_image_ink`'s agreement tests caught it as `(97, 169, 135)`
    /// against an expected `(158, 208, 186)`. The arithmetic is decisive —
    /// `158² / 255 = 97.9` — which is what a value multiplied by itself
    /// looks like.
    ///
    /// So the two answer different questions and both are needed:
    /// *"what does this colour flatten to"* (`cmyk`, used when no plane is
    /// granted) and *"which process channels did this source state"*
    /// (`process_tints`, used when every spot got one). A spot-only source
    /// answers `[0, 0, 0, 0]` here, which is the truth: it states no
    /// process ink at all.
    pub process_tints: Option<[f32; 4]>,
    /// The tint of a `/Separation /All` paint: every colorant of the page,
    /// process and spot, at this tint (ISO 32000-1 §8.6.6.4), so a
    /// registration mark lands on every plate. `None` for every other paint.
    pub all_colorants: Option<f32>,
    /// Set only on an export recording, on a paint the interpreter routed
    /// to overprint (§11.7.4.3) and recorded as a knockout: per process
    /// plate, the tint Table 149 deposits, `None` where the backdrop
    /// survives. The plate metafiles (`pdfcer_emf::export_emf_plates`) read
    /// it; every other writer ignores it.
    pub overprint_process: Option<[Option<f32>; 4]>,
    /// The paint's colour as **authored subtractive tints**, when the
    /// canvas it lands on composites in a subtractive space.
    ///
    /// # Why this is a second field rather than a replacement for the
    /// quantised RGBA
    ///
    /// Because the sRGB path must not move. [`Brush::Solid`]'s `[u8; 4]`
    /// is byte-locked by a test to what the interpreter's inline `solid()`
    /// produced before `Pass 75.0`, and a "correctness improvement"
    /// smuggled in under a colorant field is exactly the change nobody
    /// would think to look for when the parity harness moved. So the two
    /// coexist: `rgba` is what `tiny_skia` paints, `cmyk` is what the
    /// colorant buffer composites, and neither derives from the other.
    ///
    /// # Why it is `Option` rather than always present
    ///
    /// `None` means "the interpreter did not resolve colorants for this
    /// paint" -- a pattern fill, a recorded image brush replayed later, or
    /// a paint built by a test. The colorant buffer then falls back to
    /// [`crate::overprint::rgb_to_cmyk`] on the quantised RGB, which is
    /// §11.6.6's required conversion performed with the only transform
    /// this crate has, and is measurably worse than the authored values
    /// (`DeviceCMYK 0 1 0 0` recovers as `0, 0.995, 0.409, 0.071`). The
    /// distinction is worth a branch precisely because it is not free.
    pub cmyk: Option<[f32; 4]>,
}

/// One spot colorant a paint states: its identity, its tint, and how it
/// looks.
///
/// # The name is the identity, as BYTES
///
/// §8.6.6.4's device test consults only the colorant name, and §7.3.5
/// NOTE 4 makes byte-differing names distinct **even if they render
/// identically**. This is the key `CmykBuffer::spot_index` matches on, so
/// a lossy decode here would let two different inks share one plane and
/// composite as one colour.
#[derive(Debug, Clone)]
pub struct SpotInk {
    /// The colorant name, `#xx`-decoded — the comparison form §7.3.5
    /// specifies.
    pub colorant: std::sync::Arc<[u8]>,
    /// The tint the file stated, `0.0..=1.0`.
    pub tint: f32,
    /// This colorant alone on white paper, sampled across the tint range.
    ///
    /// Shared rather than owned — see [`BrushSpec::spots`]. Built by the
    /// interpreter, which is the only place the tint transform is
    /// reachable.
    pub(crate) lut: std::sync::Arc<crate::cmyk_buffer::SpotLut>,
    /// `lut` came from the space's `/Colorants` entry for this colorant
    /// rather than its tint transform, so the paint's flattened sRGB colour
    /// (the transform's) is not what the colorant buffer composites.
    pub own_appearance: bool,
}

impl SpotInk {
    /// This colorant alone on white paper at `tint`, sRGB `0.0..=1.0`: the
    /// factor the colorant buffer multiplies into the page where its plane
    /// holds `tint` (ISO 32000-2 §10.8.3 step (c)).
    #[must_use]
    pub fn appearance(&self, tint: f32) -> [f32; 3] {
        self.lut.at(tint)
    }
}

impl BrushSpec {
    /// A solid colour at `alpha`, quantised exactly as the interpreter has
    /// always quantised it.
    ///
    /// The `as u8` truncations and the `round()` on alpha are **copied
    /// deliberately** from the previous inline `solid()` — changing either
    /// would shift colours by a level on some documents, and a
    /// "correctness improvement" smuggled in under a refactor is exactly
    /// the change nobody would think to look for when the parity harness
    /// moved.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn solid(c: crate::gstate::Rgb, alpha: f32, blend: BlendMode) -> Self {
        Self {
            brush: Brush::Solid {
                rgba: [
                    (c.r * 255.0) as u8,
                    (c.g * 255.0) as u8,
                    (c.b * 255.0) as u8,
                    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
                ],
            },
            blend,
            // Every solid paint in this renderer has always been
            // anti-aliased; the flag is spelled out rather than defaulted
            // so the image case below reads as the exception it is.
            anti_alias: true,
            // Deliberately NOT derived from `c` here. The interpreter knows
            // the authored colour space and this function does not; a
            // reconstruction made at this level would be indistinguishable
            // from an authored value at the point of use, which is the one
            // property the colorant buffer must be able to tell apart.
            cmyk: None,
            // Same argument as `cmyk` above: only the interpreter knows
            // whether a colour space named a spot colorant, and an empty
            // vector here is the honest "this level was not told".
            spots: Vec::new(),
            process_tints: None,
            all_colorants: None,
            overprint_process: None,
        }
    }

    /// A device-space raster as a brush (`Pass 248.1`): the export
    /// recorder's harvested scratch, placed by `transform` (a pure
    /// translation to the harvested box's origin). `Nearest`, not
    /// anti-aliased, and no colorant data -- it is already pixels on
    /// the page grid, and resampling it would blur what was exact.
    pub(crate) fn raster(texels: Arc<Pixmap>, transform: Transform) -> Self {
        Self {
            brush: Brush::Image {
                texels,
                quality: FilterQuality::Nearest,
                transform,
                opacity: 1.0,
            },
            blend: BlendMode::SourceOver,
            anti_alias: false,
            cmyk: None,
            spots: Vec::new(),
            process_tints: None,
            all_colorants: None,
            overprint_process: None,
        }
    }

    /// The same paint, carrying the spot colorants the file stated.
    ///
    /// Separate from [`Self::with_cmyk`] rather than folded into it
    /// because the two halves come from different readers
    /// (`overprint::authored_tints` and `overprint::authored_spots`) and a
    /// source can legitimately have one and not the other: a
    /// `/Separation` states a spot and no process tint, and a
    /// `DeviceCMYK` states process tints and no spot.
    #[must_use]
    pub(crate) fn with_spots(mut self, spots: Vec<SpotInk>, process: Option<[f32; 4]>) -> Self {
        self.spots = spots;
        self.process_tints = process;
        self
    }

    /// The same paint, carrying its authored subtractive tints.
    ///
    /// Called by the interpreter, which is the only place that can answer
    /// "what colorants did the file actually state?" -- see
    /// `Interpreter::authored_cmyk`.
    #[must_use]
    pub(crate) fn with_cmyk(mut self, cmyk: [f32; 4]) -> Self {
        self.cmyk = Some(cmyk);
        self
    }

    /// Rebuild the `tiny_skia::Paint` this spec describes.
    ///
    /// The returned paint borrows `self` (for the image case's texels),
    /// which is why this returns a value with a lifetime rather than a
    /// `'static` paint.
    pub(crate) fn to_paint(&self) -> Paint<'_> {
        match &self.brush {
            Brush::Solid { rgba } => {
                let mut paint = Paint::default();
                paint.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
                paint.anti_alias = self.anti_alias;
                paint.blend_mode = self.blend;
                paint
            }
            Brush::Gradient(g) => {
                use crate::shading::GradientKind;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let a = (g.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                let stops: Vec<tiny_skia::GradientStop> = g
                    .stops
                    .iter()
                    .map(|(o, c)| {
                        tiny_skia::GradientStop::new(
                            *o,
                            tiny_skia::Color::from_rgba8(c[0], c[1], c[2], a),
                        )
                    })
                    .collect();
                let shader = match g.kind {
                    GradientKind::Linear { x0, y0, x1, y1 } => tiny_skia::LinearGradient::new(
                        tiny_skia::Point::from_xy(x0, y0),
                        tiny_skia::Point::from_xy(x1, y1),
                        stops,
                        SpreadMode::Pad,
                        g.transform,
                    ),
                    GradientKind::Radial { cx, cy, r, fx, fy } => tiny_skia::RadialGradient::new(
                        tiny_skia::Point::from_xy(fx, fy),
                        tiny_skia::Point::from_xy(cx, cy),
                        r,
                        stops,
                        SpreadMode::Pad,
                        g.transform,
                    ),
                };
                Paint {
                    // A degenerate gradient (zero-length axis, zero radius)
                    // paints nothing rather than a guessed solid.
                    shader: shader
                        .unwrap_or(tiny_skia::Shader::SolidColor(tiny_skia::Color::TRANSPARENT)),
                    blend_mode: self.blend,
                    anti_alias: self.anti_alias,
                    force_hq_pipeline: false,
                }
            }
            Brush::Image {
                texels,
                quality,
                transform,
                opacity,
            } => Paint {
                shader: Pattern::new(
                    texels.as_ref().as_ref(),
                    SpreadMode::Pad,
                    *quality,
                    *opacity,
                    *transform,
                ),
                blend_mode: self.blend,
                anti_alias: self.anti_alias,
                force_hq_pipeline: false,
            },
        }
    }

    /// Split this paint into **shape** and **opacity** — the two things
    /// §11.4.6 refuses to let a knockout group collapse.
    ///
    /// Returns a copy of the spec painting at **full opacity**, plus the
    /// `q_s` that was taken out of it.
    ///
    /// # Why a knockout element cannot just be painted normally
    ///
    /// §11.4.8 scales the destination by `(1 − f_si)` where the
    /// non-knockout formula has `(1 − α_si)`. Since `α_s = f_s × q_s`, the
    /// two coincide **exactly** when `q_s = 1` and diverge otherwise — a
    /// knockout element erases more of what is under it than an ordinary
    /// one does. So the compositor needs `f_s` on its own, and the only
    /// way to obtain it from the rasteriser is to ask for coverage
    /// **without** the constant alpha folded in: paint at `q_s = 1` and
    /// read the resulting alpha channel, which is then pure coverage.
    ///
    /// Image brushes carry no constant alpha of their own — the shader is
    /// built at opacity 1 and any `/ca` reaches them through a different
    /// route — so they report `q_s = 1.0` and are unchanged.
    pub(crate) fn split_shape_and_opacity(&self) -> (Self, f32) {
        match &self.brush {
            Brush::Solid { rgba } => (
                Self {
                    brush: Brush::Solid {
                        rgba: [rgba[0], rgba[1], rgba[2], 255],
                    },
                    blend: self.blend,
                    anti_alias: self.anti_alias,
                    // The colorants are a property of the COLOUR. Splitting
                    // shape from opacity changes the alpha byte and nothing
                    // else, so dropping them here would silently downgrade
                    // an authored paint to a reconstructed one inside every
                    // knockout group.
                    cmyk: self.cmyk,
                    // Carried for the identical reason, and cheaply: the
                    // clone is a refcount bump per colorant. Dropping them
                    // here would make a spot fill inside a knockout group
                    // silently lose its plane and fall back to flattening.
                    spots: self.spots.clone(),
                    process_tints: self.process_tints,
                    all_colorants: self.all_colorants,
                    overprint_process: self.overprint_process,
                },
                f32::from(rgba[3]) / 255.0,
            ),
            Brush::Image {
                texels,
                quality,
                transform,
                opacity,
            } => (
                Self {
                    brush: Brush::Image {
                        texels: Arc::clone(texels),
                        quality: *quality,
                        transform: *transform,
                        opacity: 1.0,
                    },
                    ..self.clone()
                },
                *opacity,
            ),
            Brush::Gradient(_) => (self.clone(), 1.0),
        }
    }

    /// The 8-bit quadruple this spec paints with, when it is a solid.
    ///
    /// Exists for the round-trip assertions below and for nothing else — a
    /// paint's colour never affects *where* it lands, so this is
    /// diagnostic rather than geometric.
    #[cfg(test)]
    pub(crate) const fn solid_rgba(&self) -> Option<[u8; 4]> {
        match &self.brush {
            Brush::Solid { rgba } => Some(*rgba),
            Brush::Image { .. } | Brush::Gradient(_) => None,
        }
    }
}

/// How a sub-drawing is composited back into its parent — the
/// `draw_pixmap` half of a transparency group or a `/CA` annotation.
#[derive(Debug, Clone, Copy)]
pub struct LayerPaint {
    /// Constant alpha applied to the layer **as a whole**, which is the
    /// entire reason a layer exists: applying it per-operator instead
    /// darkens every place the drawing overlaps itself.
    pub opacity: f32,
    /// The blend mode in force at the composite (§11.4.5: the outer
    /// state applies to the group's *result*, not to its contents).
    pub blend: BlendMode,
    /// A §11.3.5.3 **non-separable** outer mode, if the state carries one.
    ///
    /// Separate from [`Self::blend`] for the same reason
    /// [`crate::gstate::GraphicsState::nonseparable`] is separate from
    /// `blend_mode`: these four cannot be expressed as a
    /// `tiny_skia::BlendMode` without being computed wrongly. When this is
    /// `Some`, [`Self::blend`] is `SourceOver` and the composite goes per
    /// pixel through [`crate::blend_nonsep`].
    pub nonseparable: Option<crate::blend_nonsep::NonSeparableBlend>,
}
