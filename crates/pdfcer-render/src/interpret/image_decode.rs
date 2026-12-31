//! An image's decode and its reduction to the device, through the render's
//! [`crate::image_memo::ImageMemo`] when the image is an XObject.

use pdfcer_color::color::RenderingIntent;
use pdfcer_image_codec::SizeLimit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use tiny_skia::Transform;

use super::{Interpreter, MagnifyFilter, MinifyFilter, RenderCancel};
use crate::gstate::Rgb;
use crate::image::over_budget::DecodeContext;
use crate::image::{self, DecodedImage, ImageError, ImageOrigin};
use crate::image_memo::ImageKey;

/// The note for an over-budget image whose filter chain cannot be decoded
/// smaller (DCT, CCITT, JBIG2, JPEG XL, or an ASCII filter applied last).
const NO_REDUCED_DECODE: &str =
    "the over-budget image's filter has no reduced-size decode, so it is not drawn";

/// An image whose full decode was refused by the memory budget, decoded
/// at the whole fraction of its size that the device needs, or at the
/// next smaller ones until it fits. `None` when the filter chain has no
/// reduced decode.
fn decode_over_budget(
    cx: DecodeContext<'_, '_>,
    dict: &Dict,
    raw: &[u8],
    origin: ImageOrigin,
    ctm: Transform,
) -> Result<Option<DecodedImage>, ImageError> {
    let side = |key: &[u8]| {
        let n = dict.get(key).map(|o| cx.doc.resolve(o));
        n.and_then(Object::as_int)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(1)
    };
    let (w, h) = (side(b"Width"), side(b"Height"));
    let (mut fx, mut fy) = crate::minify::factors(w, h, ctm);
    if (fx, fy) == (1, 1) {
        (fx, fy) = (2.min(w), 2.min(h));
    }
    loop {
        match image::over_budget::decode(cx, dict, raw, origin, (fx, fy)) {
            Ok(decoded) => return Ok(decoded),
            Err(ImageError::LimitExceeded(_)) if fx < w || fy < h => {
                (fx, fy) = (fx.saturating_mul(2).min(w), fy.saturating_mul(2).min(h));
            }
            Err(e) => return Err(e),
        }
    }
}

impl Interpreter<'_> {
    /// `dict`/`raw` decoded and box-reduced for the current transform.
    ///
    /// The colour context is always managed: the display bridge ends at
    /// sRGB, which an additive page consumes too; the ink bridge builds only
    /// when the document names a destination.
    ///
    /// An image XObject outside a Type 3 glyph is looked up first and kept
    /// after, so a form drawing one image many times decodes it once per
    /// scale. The kept copy is the reduced one, which is what is repeated;
    /// a decode error is not kept.
    pub(super) fn decode_reduced(
        &mut self,
        dict: &Dict,
        raw: &[u8],
        (origin, id): (ImageOrigin, Option<ObjId>),
        fill: Rgb,
        intent: RenderingIntent,
    ) -> Result<DecodedImage, ImageError> {
        let conversion = self.conversion(intent);
        let key = id.filter(|_| self.type3_glyph.is_none()).map(|id| {
            let resources: *const Dict = self.resources;
            ImageKey::new(id, resources.cast(), fill, conversion, self.gs.current.ctm)
        });
        if let Some(hit) = key.as_ref().and_then(|k| self.budget.images.get(k)) {
            self.diag.images_reused += 1;
            if let Some(reduced) = hit.notes.reduced_decode {
                self.diag.note_reduced(reduced);
            }
            return Ok(hit);
        }
        let icc = image::IccContext::managed(&self.icc, conversion);
        let full = image::decode_cancellable(
            self.doc,
            dict,
            raw,
            self.resources,
            fill,
            origin,
            self.policy,
            icc,
            self.cancel,
        );
        let decoded = match full {
            Err(ImageError::LimitExceeded(refusal)) if refusal.limit == SizeLimit::MemoryBudget => {
                let cx = DecodeContext {
                    doc: self.doc,
                    resources: self.resources,
                    fill,
                    policy: self.policy,
                    icc,
                    cancel: self.cancel,
                };
                match decode_over_budget(cx, dict, raw, origin, self.gs.current.ctm) {
                    Ok(Some(decoded)) => decoded,
                    Ok(None) => {
                        self.diag.note_image(NO_REDUCED_DECODE);
                        return Err(ImageError::LimitExceeded(refusal));
                    }
                    // The figures reported are the full decode's.
                    Err(ImageError::LimitExceeded(_)) => {
                        return Err(ImageError::LimitExceeded(refusal));
                    }
                    Err(e) => return Err(e),
                }
            }
            other => other?,
        };
        if let Some(reduced) = decoded.notes.reduced_decode {
            self.diag.note_reduced(reduced);
        }
        let interpolate = matches!(
            dict.get(b"Interpolate").map(|o| self.doc.resolve(o)),
            Some(Object::Boolean(true))
        );
        let decoded = self.reduced(decoded, interpolate);
        if let Some(key) = key
            && !self.cancel.is_some_and(RenderCancel::is_cancelled)
        {
            self.budget.images.insert(key, &decoded);
        }
        Ok(decoded)
    }

    /// `decoded` box-reduced (`crate::minify`) twice over.
    ///
    /// First to at most [`crate::RenderPolicy::image_texel_dpi`] texels per
    /// inch of device, when the page entry point knows the device's
    /// resolution (decision 227). Then, when it is drawn at 2:1 or smaller
    /// on an axis, under [`MinifyFilter::AreaAverage`] outside a Type 3
    /// glyph and for every `type3_minified` glyph image. The same box filter
    /// both times, so at the device resolution the second finds nothing left.
    /// Last, an image shrunk on one axis and magnified on the other has the
    /// magnified axis's texels repeated (`crate::minify::repeats`), so the
    /// bilinear filter its shrunk axis gets leaves that axis point-sampled.
    fn reduced(&self, decoded: DecodedImage, interpolate: bool) -> DecodedImage {
        let cancelled = || self.cancel.is_some_and(RenderCancel::is_cancelled);
        let mut decoded = decoded;
        if let (Some(cap), Some(device)) = (self.policy.image_texel_dpi, self.policy.device_dpi)
            && cap.is_finite()
            && cap > 0.0
        {
            let r = cap / device;
            let ctm = self.gs.current.ctm.post_scale(r, r);
            let (w, h) = (decoded.pixmap.width(), decoded.pixmap.height());
            let factors = crate::minify::factors(w, h, ctm);
            decoded = crate::minify::reduce_decoded(decoded, factors, &cancelled);
        }
        let (w, h) = (decoded.pixmap.width(), decoded.pixmap.height());
        let page_image = matches!(self.policy.image_minify, MinifyFilter::AreaAverage)
            && self.type3_glyph.is_none();
        if !page_image && !self.type3_minified(w, h) {
            return decoded;
        }
        let ctm = self.gs.current.ctm;
        let decoded =
            crate::minify::reduce_decoded(decoded, crate::minify::factors(w, h, ctm), &cancelled);
        if interpolate || !matches!(self.policy.image_magnify, MagnifyFilter::PointSample) {
            return decoded;
        }
        let (w, h) = (decoded.pixmap.width(), decoded.pixmap.height());
        crate::minify::repeat_decoded(decoded, crate::minify::repeats(w, h, ctm))
    }
}
