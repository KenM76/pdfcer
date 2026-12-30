//! The shared second half of an image decode, and the reduced decode of an
//! image whose full size is over the memory budget.
//!
//! An over-budget image is decoded at a whole fraction of its declared size
//! and painted on the same unit square (ISO 32000-2 §8.9.4), so it is drawn
//! whole and coarser instead of not at all. The reduction is disclosed in
//! [`ImageNotes::reduced_decode`].

use pdfcer_image_codec::{self as image_codec, CodedImage, Reduction};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

use super::{
    DecodedImage, IccContext, ImageError, ImageNotes, ImageOrigin, Transparency, check_cancel,
    codec_notes, codec_options, decode_sampled, decode_stencil, fine_mask, map_codec_error,
    positive_dimension, resolve_transparency,
};
use crate::cancel::RenderCancel;
use crate::font::RenderPolicy;
use crate::gstate::Rgb;

/// An image decoded below its declared size to fit the memory budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReducedDecode {
    /// The image dictionary's `/Width` and `/Height`.
    pub declared: (u32, u32),
    /// The size it was decoded at.
    pub decoded: (u32, u32),
}

impl std::fmt::Display for ReducedDecode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}x{} image decoded at {}x{} to fit the memory budget (image/limit/memory-budget)",
            self.declared.0, self.declared.1, self.decoded.0, self.decoded.1
        )
    }
}

/// What every image decode shares besides the image itself.
#[derive(Clone, Copy)]
pub(crate) struct DecodeContext<'a, 'd> {
    pub doc: &'a DocumentView<'d>,
    pub resources: &'a Dict,
    pub fill: Rgb,
    pub policy: RenderPolicy<'a>,
    pub icc: IccContext<'a>,
    pub cancel: Option<&'a RenderCancel>,
}

/// Turn decoded samples of `size` into texels: stencil, transparency
/// ladder, colour conversion. `keep_fine_mask` lets a mask finer than the
/// image set the output grid ([`fine_mask`]).
pub(super) fn finish(
    cx: DecodeContext<'_, '_>,
    dict: &Dict,
    coded: &CodedImage,
    (width, height): (u32, u32),
    keep_fine_mask: bool,
) -> Result<DecodedImage, ImageError> {
    let DecodeContext {
        doc,
        resources,
        fill,
        policy,
        icc,
        cancel,
    } = cx;
    let poll = || cancel.is_some_and(RenderCancel::is_cancelled);
    let mut notes = codec_notes(coded);
    // §8.9.6.2: an image mask has no colour space and no colour conversion;
    // `Decode` is a polarity bit. Step 1 of the precedence ladder on
    // [`super::decode`]: it short-circuits before any mask is looked for.
    if matches!(
        dict.get(b"ImageMask").map(|o| doc.resolve(o)),
        Some(Object::Boolean(true))
    ) {
        return decode_stencil(dict, coded, (width, height), fill, notes, cancel);
    }
    let mut tr = resolve_transparency(
        doc,
        dict,
        coded,
        resources,
        &policy.decode_limits,
        &mut notes,
        &poll,
    );
    fine_mask::drop_resampled_matte(&mut tr, (width, height), &mut notes);
    check_cancel(cancel)?;

    let sampled = |notes: ImageNotes, tr: &Transparency<'_>| {
        decode_sampled(
            doc,
            dict,
            coded,
            width,
            height,
            resources,
            notes,
            tr.alpha.as_ref(),
            tr.colour_key,
            tr.matte.as_deref(),
            policy,
            icc,
            cancel,
        )
    };
    if keep_fine_mask
        && let Some(fine) = fine_mask::decode(&tr, (width, height), policy, &notes, sampled)?
    {
        return Ok(fine);
    }
    sampled(notes, &tr)
}

/// [`super::decode_cancellable`] with each `by.0` x `by.1` box of samples
/// decoded as one, for an image whose full decode is over the budget.
///
/// `Ok(None)` when the image's filter chain has no reduced decode.
///
/// # Errors
///
/// [`ImageError::LimitExceeded`] when the reduced decode is over the budget
/// too; otherwise as [`super::decode`].
pub(crate) fn decode(
    cx: DecodeContext<'_, '_>,
    dict: &Dict,
    raw: &[u8],
    origin: ImageOrigin,
    by: (u32, u32),
) -> Result<Option<DecodedImage>, ImageError> {
    let declared = (
        positive_dimension(cx.doc, dict, b"Width")?,
        positive_dimension(cx.doc, dict, b"Height")?,
    );
    let reduction = Reduction {
        x: by.0,
        y: by.1,
        average: samples_are_intensities(cx.doc, dict, cx.resources),
    };
    let poll = || cx.cancel.is_some_and(RenderCancel::is_cancelled);
    let coded = image_codec::decode_image_reduced(
        cx.doc,
        dict,
        raw,
        origin == ImageOrigin::Inline,
        codec_options(cx.doc, dict, &cx.policy),
        reduction,
        &poll,
    )
    .map_err(map_codec_error)?;
    check_cancel(cx.cancel)?;
    let Some(coded) = coded else {
        return Ok(None);
    };
    let decoded = (coded.width, coded.height);
    if decoded.0 == 0 || decoded.1 == 0 {
        return Ok(None);
    }
    let mut image = finish(cx, dict, &coded, decoded, false)?;
    image.notes.reduced_decode = Some(ReducedDecode { declared, decoded });
    Ok(Some(image))
}

/// Whether averaging neighbouring samples is meaningful: not for palette
/// indices (§8.6.6.3) nor for samples a colour-key `/Mask` compares
/// (§8.9.6.4).
fn samples_are_intensities(doc: &DocumentView<'_>, dict: &Dict, resources: &Dict) -> bool {
    if matches!(
        dict.get(b"Mask").map(|o| doc.resolve(o)),
        Some(Object::Array(_))
    ) {
        return false;
    }
    let Some(mut space) = dict.get(b"ColorSpace").map(|o| doc.resolve(o)) else {
        return true;
    };
    if let Object::Name(name) = space
        && let Some(Object::Dict(spaces)) = resources.get(b"ColorSpace").map(|o| doc.resolve(o))
        && let Some(named) = spaces.get(name.as_bytes())
    {
        space = doc.resolve(named);
    }
    let family = match space {
        Object::Name(n) => Some(n.as_bytes()),
        Object::Array(items) => items
            .first()
            .and_then(|f| doc.resolve(f).as_name())
            .map(|n| n.as_bytes()),
        _ => None,
    };
    !matches!(family, Some(b"Indexed" | b"I"))
}
