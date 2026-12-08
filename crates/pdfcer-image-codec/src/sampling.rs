//! How images and masks are resampled when drawn at another size than
//! their own pixel grid. `pdfcer-core` re-exports these in `settings`.

/// Which filter resamples a `/SMask` or explicit `/Mask` whose pixel grid
/// differs from its base image's (spec ambiguity `SM-A1`).
///
/// # The silence being filled
///
/// ISO 32000-1 fixes the **geometry** and says nothing about the
/// **filter**. Table 145's `Width` row, verbatim: *"Both images shall be
/// mapped to the unit square in user space (as are all images),
/// **regardless of whether the samples coincide individually**."* §8.9.6.3
/// says the same for an explicit mask (*"need not have the same
/// resolution … their boundaries on the page will coincide"*).
///
/// The spec RAG records the sourced negatives that establish the silence
/// is real rather than merely unfound (`iso32000__s__11.6.5.md` § SM-A1):
/// over the whole 756-page source, `resample*` **0 hits**,
/// `nearest neigh*` **0 hits**, `bilinear` **3 hits, none image-related**.
/// §8.9.5.3's NOTE then grants a conforming reader *"any specific
/// implementation of interpolation that it wishes"*.
///
/// # Default: [`Self::Nearest`] — **EVIDENCE TIER (d)**
///
/// Tier (d) is the register's vocabulary for **reasoned inference only —
/// this is a guess and is written as one**. No tier-(a)/(b)/(c) evidence
/// exists: `Acrobat_Features` does not cover mask resampling, no census
/// has been run, and no other implementation's documented behaviour was
/// located. The reasoning (good, but still reasoning) is that
/// nearest-neighbour is the only filter that cannot invent an alpha value
/// appearing nowhere in the mask — decisive for a 1-bit stencil supplied
/// as an `/SMask`, where a blend across a 0/1 edge fabricates
/// half-transparent texels the document never asked for.
///
/// Do not read this default as evidence of what other readers do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MaskResample {
    /// Take the single mask sample containing the base texel's centre.
    ///
    /// **The shipped default.** Never invents an alpha; preserves a
    /// stencil's hard edges exactly. Aliases (staircases) when a small
    /// mask is stretched over a large base image.
    #[default]
    Nearest,
    /// Average every mask sample the base texel's footprint covers.
    ///
    /// The right answer when the mask is *higher* resolution than the base
    /// image, where nearest-neighbour throws away most of the mask: a
    /// 4× mask read one-sample-per-texel discards fifteen sixteenths of
    /// what the producer supplied. Degenerates to [`Self::Nearest`] when
    /// the footprint covers one sample.
    BoxAverage,
    /// Interpolate linearly between the four mask samples nearest the base
    /// texel's centre.
    ///
    /// Smooth on magnification, which is what makes it the wrong default:
    /// across a stencil's 0↔255 boundary it manufactures intermediate
    /// alphas. Offered for a continuous-tone `/SMask` (a photographic
    /// vignette) supplied at lower resolution than its base image, which
    /// is the case it is actually good at.
    Bilinear,
}

impl MaskResample {
    /// The settings-file token, stable across releases.
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::BoxAverage => "box_average",
            Self::Bilinear => "bilinear",
        }
    }
}

/// How an image XObject is sampled when it is drawn **smaller** than its
/// own pixel grid (spec ambiguity `IM-A1`).
///
/// # The silence being filled
///
/// §8.9.5.3 (*Image Interpolation*) defines interpolation **only for
/// magnification** — *"When the resolution of a source image is
/// significantly **lower** than that of the output device …"* — and its
/// NOTE grants a reader leave to *"not implement this feature"* or to
/// *"use any specific implementation of interpolation that it wishes"*.
///
/// It says nothing at all about minification. Term-frequency evidence over
/// the source (`iso32000__ref__ambiguity_settings_register.md` §5.5):
/// `minif` **0 hits**, `mipmap` **0**, `decimat` **0**, `down-sampl` **0**,
/// `downsampl` **2 hits, both unrelated** (multimedia rate conversion in
/// clause 13; the thumbnail note in §8.9.5.4). So `/Interpolate false`
/// does **not** mandate point-sampling on the way *down* — it switches off
/// the *up*-scaling smoothing the clause actually defines, and a reader
/// minifying an image is unconstrained.
///
/// # Default: [`Self::AreaAverage`], evidence tier (c)
///
/// The operator compared pdfcer against Acrobat on a report page whose
/// drawing is a 1102x804 raster shown near 3:1: Acrobat kept every 1-px
/// line, [`Self::Smooth`] dropped many of them, and [`Self::AreaAverage`]
/// matched Acrobat. [`Self::Smooth`] had itself replaced
/// [`Self::PointSample`] on an earlier operator comparison, so each step is
/// an observation of the reference viewer, not a reading of the clause.
///
/// The cost is one box pass over the decoded image per minified draw
/// (about 1 ms for 0.9 Mpx), which the smaller bilinear draw after it
/// partly repays.
///
/// [`Self::PointSample`] remains the **spec-literal** reading; §8.9.5.3
/// legislates only magnification, so no default here contradicts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MinifyFilter {
    /// Take one texel per output pixel, in both directions — treat
    /// `/Interpolate` as the only switch there is.
    ///
    /// **Spec-literal**, and it is what makes a 2×2 test image's pixels
    /// exactly assertable — which is why several of this project's own
    /// image tests select it explicitly rather than relying on the
    /// default. Its cost is aliasing (shimmer, dropped hairlines) on a
    /// heavily downscaled image, and that cost is what the operator saw.
    ///
    /// No longer the default; see the type docs for the observation that
    /// moved it. The only setting under which a shrunk Type 3 bitmap glyph
    /// is point-sampled; under the other two it is area-averaged, as
    /// [`Self::AreaAverage`] describes. A magnified or 1:1 Type 3 glyph is
    /// never smoothed under any setting.
    PointSample,
    /// Bilinear when the image is drawn smaller than its pixel grid, while
    /// still honouring `/Interpolate` on the way up.
    ///
    /// Removes point-sampling's shimmer, but bilinear reads only a 2x2
    /// neighbourhood, so from about 3:1 down it skips texels and drops
    /// hairlines. Kept for anyone who prefers its softer look.
    Smooth,
    /// Average every texel under each output pixel: box-reduce by the
    /// whole-number minification factor on each axis, then sample
    /// bilinearly (a one-level mipmap). [`Self::Smooth`] reads a 2x2
    /// neighbourhood whatever the scale, so a scan at 4:1 skips 12 of every
    /// 16 texels and its hairlines break up; this reads all of them.
    /// `/Interpolate` behaves as for `Smooth`. **The default.**
    #[default]
    AreaAverage,
}

impl MinifyFilter {
    /// The settings-file token, stable across releases.
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::PointSample => "point_sample",
            Self::Smooth => "smooth",
            Self::AreaAverage => "area_average",
        }
    }
}

/// How an image drawn LARGER than its own pixel grid is sampled when it
/// does not carry `/Interpolate true` (ISO 32000-1 §8.9.5.3).
///
/// `/Interpolate false` lets a processor skip interpolation; it does not
/// forbid it. Display rendering keeps [`Self::PointSample`], the pdfium and
/// Acrobat behaviour that render parity is measured against. A consumer that
/// reads the raster rather than showing it (OCR) wants [`Self::Smooth`]: a
/// 50 dpi scan rendered at 150 dpi point-sampled read 42.6 % of words with
/// `ocrs`, against 74.5 % rendered at its own 50 dpi.
///
/// Not a `pdfcer_image_codec::sampling::Settings` key: it is chosen per render call, not per viewer.
/// `/Interpolate true` smooths whatever this is, and an image mask inside a
/// Type 3 glyph is never smoothed (see `MinifyFilter`'s render rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum MagnifyFilter {
    /// One texel per output pixel: a magnified image shows square blocks.
    #[default]
    PointSample,
    /// Bilinear interpolation between texels.
    Smooth,
}

impl MagnifyFilter {
    /// The command-line spelling: `point-sample` or `smooth`.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::PointSample => "point-sample",
            Self::Smooth => "smooth",
        }
    }
}

/// [`MagnifyFilter::from_str`](std::str::FromStr::from_str) was given
/// neither `point-sample` nor `smooth`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown magnify filter {0:?}; expected point-sample or smooth")]
pub struct UnknownMagnifyFilter(pub String);

impl std::str::FromStr for MagnifyFilter {
    type Err = UnknownMagnifyFilter;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "point-sample" => Ok(Self::PointSample),
            "smooth" => Ok(Self::Smooth),
            _ => Err(UnknownMagnifyFilter(s.to_owned())),
        }
    }
}
