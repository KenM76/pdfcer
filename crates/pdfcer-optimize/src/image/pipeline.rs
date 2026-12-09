//! Deciding what resolved image settings do to one image XObject: the
//! output size from the binding placement, the source kind, and the target
//! encoding. [`super::encode::run`] performs the result.

use super::convert::{self, ConvertJob};
use super::{
    Conversion, ImageConvert, ImageEncode, ImageSkip, ImageStep, KeyedResample, Predictor,
    ResampleMethod, ResolvedImage, SettingSource, VersionRaise, sourced,
};
use crate::SkipReason;
use crate::space_audit::{ImageClass, ImagePlacement, ImageSpace};
use crate::streams::{GENERIC, chain};
use pdfcer_import::jpeg_write::JpegOptions;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::view::DocumentView;
use pdfcer_samples::Kernel;

/// What one image's rewrite did, for the report.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageChange {
    /// The settings that produced it, each with its source.
    pub settings: ResolvedImage,
    /// Pixel size before, `(width, height)`.
    pub size_before: (u32, u32),
    /// Pixel size after; equal to `size_before` when only the encoding
    /// changed.
    pub size_after: (u32, u32),
    /// The placement that limited the reduction: the one drawn largest,
    /// at the lowest effective ppi. `None` when nothing was resampled.
    pub binding: Option<ImagePlacement>,
    /// That placement's effective ppi after resampling.
    pub binding_ppi_after: Option<f64>,
    /// The encoding written; never `Keep`.
    pub encoded_as: ImageEncode,
    /// Bits per component before and after.
    pub bpc: (u8, u8),
    /// For JPEG output, the quality written and why.
    pub jpeg: Option<JpegQuality>,
    /// The colour conversion, when the settings asked for one that applied.
    pub conversion: Option<Conversion>,
    /// The colour space before and after, by family name (`DeviceRGB`,
    /// `Indexed DeviceRGB`, …); equal when not converted.
    pub color_space: (String, String),
    /// Whether the Flate or LZW output was PNG-predicted (`/Predictor 15`).
    pub predicted: bool,
    /// For LZW output, the size Flate level 9 gives the same samples with
    /// the same predictor choice.
    pub flate_bytes: Option<u64>,
    /// For `encode=auto`, each candidate tried, in trial order, with its
    /// size in bytes; `encoded_as` is the one written. Empty otherwise.
    pub candidates: Vec<(ImageEncode, u64)>,
    /// The version the filter written needs, when it is above the
    /// document's and `version-raise=allow`: committing the plan sets the
    /// catalog's `/Version` to it (ISO 32000-2 §7.7.2). Never set under
    /// `auto`.
    pub raises_version: Option<pdfcer_model::PdfVersion>,
    /// For a `/Matte` soft mask, the parent image it was resampled with:
    /// its size follows the parent's, not its own settings (ISO 32000-2
    /// §11.6.5.3 requires the two sizes to be equal).
    pub resampled_with: Option<ObjId>,
    /// Byte-identical images planned with this one: its binding placement
    /// is the lowest over every copy's uses, so all are written alike and
    /// the structure rebuild's `merge_duplicates` keeps one. Empty when
    /// it has no copy or `merge_duplicates` is off.
    pub copies: Vec<ObjId>,
}

impl ImageChange {
    /// Whether the rewrite lost information: it resampled, wrote JPEG,
    /// narrowed the bit depth, or converted lossily. An exact palette at
    /// the same size is lossless.
    #[must_use]
    pub fn is_lossy(&self) -> bool {
        self.size_after != self.size_before
            || self.encoded_as == ImageEncode::Jpeg
            || self
                .conversion
                .as_ref()
                .map_or(self.bpc.1 < self.bpc.0, Conversion::is_lossy)
    }
}

impl ImageChange {
    /// Fill in what performing the job found, returning its stream.
    pub fn record(&mut self, w: super::encode::Written) -> (Dict, Vec<u8>) {
        self.bpc.1 = u8::try_from(w.bpc).unwrap_or(u8::MAX);
        self.conversion = w.conversion;
        self.predicted = w.predicted;
        self.flate_bytes = w.flate_bytes;
        if let Some(auto) = w.auto {
            self.encoded_as = auto.chosen;
            self.candidates = auto.candidates;
        }
        if let (Some(jpeg), Some((used, pick))) = (self.jpeg.as_mut(), w.ssim) {
            jpeg.used = used;
            jpeg.ssim = Some(pick);
        }
        (w.dict, w.data)
    }
}

/// The JPEG quality an image was written at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct JpegQuality {
    /// The quality the settings asked for; under `ssim=` the search's
    /// ceiling, 100 unless `quality` was set.
    pub asked: u8,
    /// The quality written: `asked` capped at `source_estimate`, or the
    /// `ssim=` search's pick below that.
    pub used: u8,
    /// A JPEG source's estimated IJG quality; `None` for a non-JPEG source
    /// or tables that match no IJG scaling.
    pub source_estimate: Option<u8>,
    /// What an `ssim=` search chose; `None` without one.
    pub ssim: Option<super::SsimPick>,
}

/// How the source's samples are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Generic lossless filters only.
    Generic,
    /// `/DCTDecode` last, generic filters before it.
    Dct,
}

/// What the samples are written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// `/FlateDecode` at `level`, predicted as `predictor` says.
    Flate { level: u8, predictor: Predictor },
    /// `/DCTDecode`.
    Jpeg(JpegOptions),
    /// `/RunLengthDecode`.
    RunLength,
    /// `/LZWDecode`, predicted as `predictor` says.
    Lzw { predictor: Predictor },
    /// `/BrotliDecode` at `quality`, predicted as `predictor` says.
    Brotli { quality: u8, predictor: Predictor },
    /// `/CCITTFaxDecode` Group 4, 1-bit 1-component samples only.
    Ccitt,
    /// `/JBIG2Decode` generic region, 1-bit 1-component samples only.
    Jbig2,
    /// The smallest lossless candidate; `jbig2` says the document's
    /// version allows JBIG2.
    Auto { predictor: Predictor, jbig2: bool },
}

/// The version `/JBIG2Decode` needs (ISO 32000-1 §7.4.7).
const JBIG2_VERSION: pdfcer_model::PdfVersion = pdfcer_model::PdfVersion { major: 1, minor: 4 };
/// EXTN-BROTLI-1 extends PDF 2.0.
const BROTLI_VERSION: pdfcer_model::PdfVersion = pdfcer_model::PdfVersion { major: 2, minor: 0 };

/// A planned rewrite, redone on a stream an earlier step of the run
/// rewrote.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub struct Job {
    pub src: (u32, u32),
    pub out: (u32, u32),
    pub components: u32,
    pub bpc: u32,
    pub indexed: bool,
    pub source: Source,
    pub target: Target,
    pub kernel: Option<Kernel>,
    pub min_saving_pct: u8,
    pub convert: Option<ConvertJob>,
    /// `ssim=` for a JPEG target.
    pub ssim: Option<super::SsimScore>,
}

/// What the caller knows about one image beyond its own dictionary.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub struct Context<'a, 'v> {
    pub view: &'a DocumentView<'v>,
    /// [`mask_blocker`]'s answer.
    pub blocker: Option<ImageSkip>,
    /// [`convert_blocker`]'s answer.
    pub convert_blocker: Option<ImageSkip>,
    /// Set for a `/Matte` soft mask whose parent was resampled.
    pub lockstep: Option<Lockstep>,
    /// Whether the document identifies itself as PDF/A.
    pub pdfa: bool,
    /// For page content, the scale it starts at on every page drawing it.
    pub start: Option<crate::content::Scale>,
    /// [`crate::OptimizeSettings::compatibility`].
    pub compatibility: Option<pdfcer_model::PdfVersion>,
}

impl Context<'_, '_> {
    /// The highest version a change may use without raising: the
    /// document's, capped by the compatibility target.
    fn allowed_version(&self) -> pdfcer_model::PdfVersion {
        let doc = self.view.version();
        self.compatibility.map_or(doc, |t| t.min(doc))
    }
}

/// A `/Matte` soft mask resampled to its parent's new size.
#[derive(Debug, Clone, Copy)]
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub struct Lockstep {
    pub parent: ObjId,
    pub size: (u32, u32),
    /// The mask's settings, with the parent's method and no conversion.
    pub settings: ResolvedImage,
}

/// What resolved settings ask of one image.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub enum Outcome {
    /// Nothing: no downsampling and the encoding kept.
    Unchanged,
    /// No downsampling; recompress losslessly at this level.
    Lossless(u8),
    /// Rewrite the pixels: downsample, re-encode, or both.
    Rewrite(Job, Box<ImageChange>),
}

fn int(dict: &Dict, key: &[u8]) -> Option<u32> {
    match dict.get(key) {
        Some(Object::Integer(n)) => u32::try_from(*n).ok(),
        _ => None,
    }
}

const fn unsupported(why: ImageSkip) -> SkipReason {
    SkipReason::ImageUnsupported(why)
}

/// Why an image's masking keeps it from being resampled on its own, if it
/// does: a `/Matte` soft mask must keep its parent's size (ISO 32000-2
/// §11.6.5.3), and blending a colour-key image invents fringe colours that
/// no longer match the key. `smask` is the image's resolved `/SMask`;
/// `lockstep` says that mask is resampled with the image, so its `/Matte`
/// does not block.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn mask_blocker(dict: &Dict, smask: Option<&Dict>, lockstep: bool) -> Option<ImageSkip> {
    if dict.contains_key(b"Matte") {
        Some(ImageSkip::MatteMask)
    } else if !lockstep && smask.is_some_and(|m| m.contains_key(b"Matte")) {
        Some(ImageSkip::MatteParent)
    } else if colour_keyed(dict) {
        Some(ImageSkip::ColourKey(ImageStep::Resample))
    } else {
        None
    }
}

/// Why an image's colours cannot be converted, if they cannot: a soft
/// mask's samples are opacity, not colour; a `/Matte` colour is in its
/// parent's colour space (ISO 32000-2 §11.6.5.3); a colour key matches
/// source sample values. `is_soft_mask` says another image names it as
/// its `/SMask`.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn convert_blocker(dict: &Dict, smask: Option<&Dict>, is_soft_mask: bool) -> Option<ImageSkip> {
    if is_soft_mask || dict.contains_key(b"Matte") {
        Some(ImageSkip::SoftMaskConvert)
    } else if smask.is_some_and(|m| m.contains_key(b"Matte")) {
        Some(ImageSkip::MatteParentConvert)
    } else if colour_keyed(dict) {
        Some(ImageSkip::ColourKey(ImageStep::Convert))
    } else {
        None
    }
}

/// The settings a resize runs with, or why masking forbids it. A
/// colour-key blocker gives way under `keyed=subsample`, forcing a
/// nearest-pixel resample sourced from `keyed`.
fn unblocked(
    settings: &ResolvedImage,
    resized: bool,
    ctx: &Context<'_, '_>,
) -> Result<ResolvedImage, SkipReason> {
    let mut settings = *settings;
    let Some(why) = ctx
        .blocker
        .as_ref()
        .filter(|_| resized && ctx.lockstep.is_none())
    else {
        return Ok(settings);
    };
    if *why != ImageSkip::ColourKey(ImageStep::Resample)
        || settings.keyed.value != KeyedResample::Subsample
    {
        return Err(unsupported(why.clone()));
    }
    settings.method = sourced(ResampleMethod::Subsample, settings.keyed.source);
    Ok(settings)
}

fn colour_keyed(dict: &Dict) -> bool {
    matches!(dict.get(b"Mask"), Some(Object::Array(_)))
}

/// The source kind, or the filter that keeps it from being decoded here.
fn source_kind(dict: &Dict) -> Result<Source, SkipReason> {
    let names = chain(dict);
    let mut source = Source::Generic;
    for (i, name) in names.iter().enumerate() {
        if name == "DCTDecode" && i + 1 == names.len() {
            source = Source::Dct;
        } else if !GENERIC.contains(&name.as_bytes()) {
            return Err(SkipReason::UnsupportedFilter(name.clone()));
        }
    }
    Ok(source)
}

/// Decide what `settings` do to the image stored as `raw` under `dict`,
/// audited as `space`.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn decide(
    settings: &ResolvedImage,
    dict: &Dict,
    raw: &[u8],
    space: Option<&ImageSpace>,
    ctx: &Context<'_, '_>,
) -> Result<Outcome, SkipReason> {
    let resized = match &ctx.lockstep {
        Some(l) => space.and_then(|s| (l.size != (s.width, s.height)).then_some(l.size)),
        None => target_size(settings, space)?,
    };
    let convert = convert::plan(
        settings,
        ctx.view,
        dict,
        space,
        ctx.convert_blocker.as_ref(),
    )
    .map_err(SkipReason::ImageUnsupported)?;
    let encode = settings.encode.value;
    if ctx.pdfa {
        match encode {
            ImageEncode::Lzw => return Err(unsupported(ImageSkip::LzwUnderPdfa)),
            ImageEncode::Brotli { .. } => return Err(unsupported(ImageSkip::BrotliUnderPdfa)),
            _ => {}
        }
    }
    let source = match (resized, encode, &convert) {
        (None, ImageEncode::Keep, None) => return Ok(Outcome::Unchanged),
        (None, ImageEncode::Auto, None) if source_kind(dict).is_err() => {
            return Ok(Outcome::Unchanged);
        }
        (None, ImageEncode::Flate { level }, None) if !predictable(settings, dict, space) => {
            return Ok(Outcome::Lossless(level));
        }
        _ => source_kind(dict)?,
    };
    if resized.is_none()
        && convert.is_none()
        && source == Source::Dct
        && let Some(left) = already_jpeg(settings, raw)?
    {
        return Ok(left);
    }
    let settings = &unblocked(settings, resized.is_some(), ctx)?;
    let space = space.ok_or(unsupported(ImageSkip::NotAudited))?;
    let to = convert.as_ref().map(|c| c.to);
    let reduced = matches!(to, Some(ImageConvert::Bilevel | ImageConvert::Indexed));
    let jpeg = match encode {
        ImageEncode::Jpeg => true,
        ImageEncode::Keep | ImageEncode::Auto => source == Source::Dct && !reduced,
        _ => false,
    };
    if jpeg && reduced {
        return Err(unsupported(ImageSkip::ReducedAsJpeg));
    }
    let (components, bpc) = sample_format(dict, space, source, jpeg && convert.is_none())?;
    bilevel_only(settings, to, (components, bpc))?;
    let raises_version = filter_version(settings, ctx.view.version(), ctx.compatibility)?;
    let (target, quality) = target(settings, (source, raw), jpeg, ctx.allowed_version());
    let (w, h) = (space.width, space.height);
    let job = Job {
        src: (w, h),
        out: resized.unwrap_or((w, h)),
        components,
        bpc,
        indexed: space.class() == ImageClass::Indexed,
        source,
        target,
        kernel: kernel(settings.method.value),
        min_saving_pct: settings.min_saving_pct.value,
        convert,
        ssim: settings.ssim.filter(|_| quality.is_some()).map(|s| s.value),
    };
    let mut change = change(settings, space, &job, quality);
    change.resampled_with = ctx.lockstep.map(|l| l.parent);
    change.raises_version = raises_version;
    Ok(Outcome::Rewrite(job, Box::new(change)))
}

/// The filter to write: JPEG with its quality, or the lossless `encode`.
fn target(
    settings: &ResolvedImage,
    (source, raw): (Source, &[u8]),
    jpeg: bool,
    version: pdfcer_model::PdfVersion,
) -> (Target, Option<JpegQuality>) {
    if jpeg {
        let (opts, q) = jpeg_options(settings, source, raw);
        return (Target::Jpeg(opts), Some(q));
    }
    let jbig2 = version >= JBIG2_VERSION;
    let predictor = settings.predictor.value;
    (
        lossless_target(settings.encode.value, predictor, jbig2),
        None,
    )
}

/// Refuses a bilevel-only encoder on output that is not 1-bit,
/// 1-component: by name for the per-object override, "not bilevel" for a
/// rule (decision 193).
fn bilevel_only(
    settings: &ResolvedImage,
    to: Option<ImageConvert>,
    format: (u32, u32),
) -> Result<(), SkipReason> {
    let encode = settings.encode;
    let bilevel = match to {
        Some(to) => to == ImageConvert::Bilevel,
        None => format == (1, 1),
    };
    let bilevel_encoder = matches!(encode.value, ImageEncode::Ccitt | ImageEncode::Jbig2);
    if !bilevel_encoder || bilevel {
        Ok(())
    } else if encode.source == SettingSource::Object {
        Err(unsupported(ImageSkip::NotBilevelOverride(encode.value)))
    } else {
        Err(unsupported(ImageSkip::NotBilevel(encode.value)))
    }
}

/// The version to raise the document to for an encoder whose filter its
/// version predates (`JBIG2Decode` is PDF 1.4, ISO 32000-1 §7.4.7;
/// `BrotliDecode` 2.0, EXTN-BROTLI-1), or the skip under
/// `version-raise=refuse` (decisions 193, 194).
fn filter_version(
    settings: &ResolvedImage,
    document: pdfcer_model::PdfVersion,
    compatibility: Option<pdfcer_model::PdfVersion>,
) -> Result<Option<pdfcer_model::PdfVersion>, SkipReason> {
    let encode = settings.encode.value;
    let needs = match encode {
        ImageEncode::Jbig2 => JBIG2_VERSION,
        ImageEncode::Brotli { .. } => BROTLI_VERSION,
        _ => return Ok(None),
    };
    if let Some(target) = compatibility.filter(|t| *t < needs) {
        return Err(unsupported(ImageSkip::AboveCompatibility {
            encode,
            needs,
            target,
        }));
    }
    if document >= needs {
        Ok(None)
    } else if settings.version_raise.value == VersionRaise::Refuse {
        Err(unsupported(ImageSkip::VersionTooLow {
            encode,
            needs,
            document,
        }))
    } else {
        Ok(Some(needs))
    }
}

/// The lossless target `encode` names; `Keep` resampled is Flate level 9.
/// `jbig2` says the document's version allows `auto` to try JBIG2.
const fn lossless_target(encode: ImageEncode, predictor: Predictor, jbig2: bool) -> Target {
    match encode {
        ImageEncode::Auto => Target::Auto { predictor, jbig2 },
        ImageEncode::RunLength => Target::RunLength,
        ImageEncode::Lzw => Target::Lzw { predictor },
        ImageEncode::Brotli { quality } => Target::Brotli { quality, predictor },
        ImageEncode::Ccitt => Target::Ccitt,
        ImageEncode::Jbig2 => Target::Jbig2,
        ImageEncode::Flate { level } => Target::Flate { level, predictor },
        _ => Target::Flate {
            level: 9,
            predictor,
        },
    }
}

/// Whether a same-size Flate recompression goes through the sample
/// pipeline so it can be PNG-predicted: a generic-filter source, audited,
/// with a sample format the pipeline reads. Otherwise the stream is only
/// re-deflated.
fn predictable(settings: &ResolvedImage, dict: &Dict, space: Option<&ImageSpace>) -> bool {
    settings.predictor.value != Predictor::Off
        && matches!(source_kind(dict), Ok(Source::Generic))
        && space.is_some_and(|s| sample_format(dict, s, Source::Generic, false).is_ok())
}

/// The output size when `settings` resample `space`, else `None`.
fn target_size(
    settings: &ResolvedImage,
    space: Option<&ImageSpace>,
) -> Result<Option<(u32, u32)>, SkipReason> {
    if !settings.resamples() {
        return Ok(None);
    }
    let Some(space) = space.filter(|s| !s.placements.is_empty()) else {
        return match (settings.max_pixels, space) {
            (Some(max), Some(s)) => Ok(capped(s.width, s.height, max.value)),
            (None, _) if settings.ppi.is_none() => Ok(None),
            _ => Err(SkipReason::Unplaced),
        };
    };
    let (Some(ppi), Some(trigger)) = (settings.ppi, settings.trigger()) else {
        return Ok(None);
    };
    let (w, h) = (space.width, space.height);
    let target = f64::from(ppi.value);
    let axis = |len: u32, binding: Option<f64>| match binding {
        Some(b) if b > trigger && len > 1 => scaled(len, target / b),
        _ => len,
    };
    let out = (
        axis(w, space.binding_ppi_x()),
        axis(h, space.binding_ppi_y()),
    );
    Ok((out != (w, h)).then_some(out))
}

/// `w` x `h` scaled by one factor to at most `max` pixels, if it has more.
/// An axis that would fall below one pixel stays at one and the other takes
/// the remaining budget, so the result never exceeds `max`.
pub fn capped(w: u32, h: u32, max: u32) -> Option<(u32, u32)> {
    let pixels = f64::from(w) * f64::from(h);
    if pixels <= f64::from(max) {
        return None;
    }
    let k = (f64::from(max) / pixels).sqrt();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in 1..=len
    let axis = |len: u32| (f64::from(len) * k).floor().clamp(1.0, f64::from(len)) as u32;
    let (a, b) = (axis(w), axis(h));
    let b = b.min(max / a).max(1);
    Some((a.min(max / b).max(1), b))
}

/// A JPEG whose pixels are unchanged is re-encoded only when JPEG is asked at
/// a quality below the source's estimate or with an `ssim=` target; otherwise it is left as it is,
/// silently for `encode=keep` and with a reason for `encode=jpeg`.
fn already_jpeg(settings: &ResolvedImage, raw: &[u8]) -> Result<Option<Outcome>, SkipReason> {
    let asked = settings.quality.value;
    let source_estimate = super::jpeg_quality::estimate_jpeg_quality(raw);
    match (settings.encode.value, source_estimate) {
        (ImageEncode::Jpeg, Some(e)) if asked < e || settings.ssim.is_some() => Ok(None),
        (ImageEncode::Jpeg, _) => Err(unsupported(ImageSkip::AlreadyJpeg {
            source_estimate,
            asked,
        })),
        _ => Ok(Some(Outcome::Unchanged)),
    }
}

/// The JPEG options, the quality capped at a JPEG source's estimate.
fn jpeg_options(
    settings: &ResolvedImage,
    source: Source,
    raw: &[u8],
) -> (JpegOptions, JpegQuality) {
    let asked = match settings.ssim {
        Some(_) if settings.quality.source == SettingSource::BuiltIn => 100,
        _ => settings.quality.value,
    };
    let source_estimate = match source {
        Source::Dct => super::jpeg_quality::estimate_jpeg_quality(raw),
        Source::Generic => None,
    };
    let used = source_estimate.map_or(asked, |e| asked.min(e));
    let opts = JpegOptions {
        quality: used,
        chroma: settings.chroma.value,
        progressive: settings.progressive.value,
        optimize_huffman: true,
    };
    let quality = JpegQuality {
        asked,
        used,
        source_estimate,
        ssim: None,
    };
    (opts, quality)
}

fn change(
    settings: &ResolvedImage,
    space: &ImageSpace,
    job: &Job,
    jpeg: Option<JpegQuality>,
) -> ImageChange {
    let (w, h) = job.src;
    let resized = job.out != job.src;
    let binding = space.binding_placement().filter(|_| resized).cloned();
    let binding_ppi_after = binding.as_ref().map(|b| {
        let sx = f64::from(job.out.0) / f64::from(w);
        let sy = f64::from(job.out.1) / f64::from(h);
        (b.ppi_x * sx).min(b.ppi_y * sy)
    });
    let (encoded_as, bpc_after) = match job.target {
        Target::Flate { .. }
        | Target::RunLength
        | Target::Lzw { .. }
        | Target::Brotli { .. }
        | Target::Auto { .. }
            if job.convert.is_some() =>
        {
            (encoded(job.target), 8)
        }
        Target::Flate { .. }
        | Target::RunLength
        | Target::Lzw { .. }
        | Target::Brotli { .. }
        | Target::Auto { .. } => (encoded(job.target), job.bpc),
        Target::Jpeg(_) => (ImageEncode::Jpeg, 8),
        Target::Ccitt => (ImageEncode::Ccitt, 1),
        Target::Jbig2 => (ImageEncode::Jbig2, 1),
    };
    let before = space
        .color_space
        .clone()
        .unwrap_or_else(|| "none".to_owned());
    let after = job
        .convert
        .as_ref()
        .map_or_else(|| before.clone(), ConvertJob::space_name);
    let narrow = |b: u32| u8::try_from(b).unwrap_or(u8::MAX);
    ImageChange {
        settings: *settings,
        size_before: job.src,
        size_after: job.out,
        binding,
        binding_ppi_after,
        encoded_as,
        bpc: (narrow(job.bpc), narrow(bpc_after)),
        jpeg,
        conversion: job.convert.as_ref().map(ConvertJob::conversion),
        color_space: (before, after),
        predicted: false,
        flate_bytes: None,
        candidates: Vec::new(),
        raises_version: None,
        resampled_with: None,
        copies: Vec::new(),
    }
}

/// The encoding a target writes; `Auto` until the run picks one.
pub(super) const fn encoded(target: Target) -> ImageEncode {
    match target {
        Target::Flate { level, .. } => ImageEncode::Flate { level },
        Target::Jpeg(_) => ImageEncode::Jpeg,
        Target::RunLength => ImageEncode::RunLength,
        Target::Lzw { .. } => ImageEncode::Lzw,
        Target::Brotli { quality, .. } => ImageEncode::Brotli { quality },
        Target::Ccitt => ImageEncode::Ccitt,
        Target::Jbig2 => ImageEncode::Jbig2,
        Target::Auto { .. } => ImageEncode::Auto,
    }
}

/// The image's `(components, bits per component)`, when it can be decoded
/// and, for `jpeg`, written as JPEG.
fn sample_format(
    dict: &Dict,
    space: &ImageSpace,
    source: Source,
    jpeg: bool,
) -> Result<(u32, u32), SkipReason> {
    let (w, h) = (space.width, space.height);
    let (components, bpc) = if space.image_mask {
        (1, 1)
    } else {
        let c = space
            .components
            .ok_or(unsupported(ImageSkip::UnknownComponents))?;
        (u32::from(c), int(dict, b"BitsPerComponent").unwrap_or(0))
    };
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16)
        || (source == Source::Dct && bpc != 8)
        || (int(dict, b"Width"), int(dict, b"Height")) != (Some(w), Some(h))
    {
        return Err(unsupported(ImageSkip::InvalidSize));
    }
    if jpeg && let Some(why) = jpeg_blocker(dict, space, components, bpc) {
        return Err(unsupported(why));
    }
    Ok((components, bpc))
}

/// Why this image cannot be written as JPEG, if it cannot.
fn jpeg_blocker(dict: &Dict, space: &ImageSpace, components: u32, bpc: u32) -> Option<ImageSkip> {
    if space.image_mask || bpc == 1 {
        Some(ImageSkip::OneBitAsJpeg)
    } else if space.class() == ImageClass::Indexed {
        Some(ImageSkip::PaletteAsJpeg)
    } else if colour_keyed(dict) {
        Some(ImageSkip::ColourKey(ImageStep::Jpeg))
    } else if !matches!(components, 1 | 3 | 4) {
        Some(ImageSkip::JpegComponents)
    } else {
        None
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // the product is below `len`, which fits u32
fn scaled(len: u32, factor: f64) -> u32 {
    ((f64::from(len) * factor).round() as u32).clamp(1, len)
}

const fn kernel(method: ResampleMethod) -> Option<Kernel> {
    match method {
        ResampleMethod::Average => Some(Kernel::Average),
        ResampleMethod::Lanczos => Some(Kernel::Lanczos),
        ResampleMethod::Subsample => None,
        _ => Some(Kernel::Bicubic),
    }
}
