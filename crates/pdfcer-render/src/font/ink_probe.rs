//! What an ink probe read, and where its numbers came from.

/// Where an [`InkProbe`]'s numbers came from — and, for two of the three
/// variants, why there are no colorant numbers at all.
///
/// This exists so a reader of a probe line cannot mistake *"this page was
/// not composited in ink"* for *"this pixel has no ink on it"*. They are
/// wholly different facts and both would print as four blanks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InkProbeSource {
    /// The page **was** composited in a four-colorant buffer, and the
    /// values are that buffer's, read immediately before the exit
    /// conversion to sRGB. This is the only variant carrying colorants.
    CmykBuffer,
    /// The page was composited **on screen**, in sRGB — either because its
    /// blending colour space is additive, or because the colorant buffer
    /// was refused for memory (`cmyk_buffer_refused` on the same render).
    /// There are no colorant values to report.
    ScreenSrgb,
    /// The requested coordinate lies outside the raster. Nothing was read.
    OutOfRange,
}

/// One pixel's ink, sampled at the operator's request.
///
/// Emitted only when [`RenderOptions::ink_probe`](super::RenderOptions::ink_probe) is set; absent otherwise,
/// so a caller cannot read a probe that was never asked for.
/// `Copy` was dropped when [`Self::spots`] landed: a page's spot roster is
/// variable-length, so this type owns a `Vec` and cannot be bit-copied. It
/// stays `Clone`. Recorded rather than silently changed because dropping a
/// `Copy` impl is a breaking change for any consumer that relied on implicit
/// copies — and there is exactly one probe per render, so nothing here is on
/// a hot path.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct InkProbe {
    /// The device pixel asked about, echoed back so a report line is
    /// self-describing.
    pub x: u32,
    /// The device pixel asked about, echoed back. Origin top-left.
    pub y: u32,
    /// Where the numbers came from — and whether [`Self::cmyk`] exists.
    pub source: InkProbeSource,
    /// Cyan, magenta, yellow, black tints in `0.0..=1.0`, as they stood in
    /// the page's colorant buffer **before** the conversion to sRGB.
    ///
    /// `None` for every source other than [`InkProbeSource::CmykBuffer`] —
    /// see [`RenderOptions::ink_probe`](super::RenderOptions::ink_probe) for why this is not filled in by
    /// converting the sRGB result backwards.
    pub cmyk: Option<[f32; 4]>,
    /// This page's SPOT colorants at the probed pixel: the colorant name
    /// and its tint, in the buffer's plane order.
    ///
    /// # Why the probe was incomplete without this, and what it cost
    ///
    /// [`Self::cmyk`] reports **four** channels. Once a page composites a
    /// `/Separation` or `/DeviceN` ink in its own plane, four numbers stop
    /// being the whole ink state — and the probe went on printing them as
    /// though they were.
    ///
    /// That is not a cosmetic gap. On 2026-09-02 the probe reported a trap
    /// mark and its surround as **identical** — `c=0 m=0 y=0 k=0.500` at
    /// both — while the rendered pixels were visibly different colours,
    /// because the entire difference lived in a spot plane the probe could
    /// not see. An hour went into reconciling a "clean" measurement with a
    /// defect that was in plain sight in the PNG.
    ///
    /// ⇒ **An instrument that reports a fixed number of channels for a
    /// buffer whose channel count is now variable answers a different
    /// question from the one its name asks.** Empty on a page that names no
    /// spot colorant, which is 98.6 % of a 4,023-file corpus.
    pub spots: Vec<(String, f32)>,
    /// The page group's alpha at this pixel, before the media composite
    /// over white. `None` when there was no colorant buffer to read it
    /// from.
    ///
    /// Reported because a colorant tuple is uninterpretable without it: a
    /// pixel holding `[0,0,0,0]` at `α = 0` is *bare paper*, and one
    /// holding `[0,0,0,0]` at `α = 1` is *deliberately painted no-ink*,
    /// which behave differently under overprint.
    pub alpha: Option<f32>,
    /// The final 8-bit sRGB the raster actually carries at this pixel,
    /// after the exit conversion and the media composite over white.
    ///
    /// Always present (except [`InkProbeSource::OutOfRange`]), and it is
    /// the half of the pair that a PNG can also answer — carried here so a
    /// single probe line states both ends of the conversion under test.
    pub srgb: Option<[u8; 3]>,
}
