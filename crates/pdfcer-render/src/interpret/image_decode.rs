//! An image's decode and its reduction to the device, through the render's
//! [`crate::image_memo::ImageMemo`] when the image is an XObject.

use pdfcer_color::color::RenderingIntent;
use pdfcer_model::object::{Dict, ObjId};

use super::{Interpreter, MinifyFilter, RenderCancel};
use crate::gstate::Rgb;
use crate::image::{self, DecodedImage, ImageError, ImageOrigin};
use crate::image_memo::ImageKey;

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
            return Ok(hit);
        }
        let decoded = image::decode_cancellable(
            self.doc,
            dict,
            raw,
            self.resources,
            fill,
            origin,
            self.policy,
            image::IccContext::managed(&self.icc, conversion),
            self.cancel,
        )?;
        let decoded = self.reduced(decoded);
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
    fn reduced(&self, decoded: DecodedImage) -> DecodedImage {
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
        let factors = crate::minify::factors(w, h, self.gs.current.ctm);
        crate::minify::reduce_decoded(decoded, factors, &cancelled)
    }
}
