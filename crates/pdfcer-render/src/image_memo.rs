//! Image XObjects already decoded and reduced during one render, so an
//! image drawn again at the same scale is decoded once (ARCHITECTURE.md
//! §10.1).
//!
//! A form that draws a large masked image, invoked forty times on a page,
//! is forty full decodes without this; with it, one per distinct scale.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use pdfcer_model::object::ObjId;
use tiny_skia::Transform;

use crate::gstate::Rgb;
use crate::icc::Conversion;
use crate::image::DecodedImage;

/// Texel bytes the memo holds before it stops taking entries.
pub(crate) const MAX_MEMO_BYTES: usize = 64 << 20;

/// What a decoded-and-reduced image XObject depends on besides the render's
/// policy, which is fixed for one [`crate::page_budget::PageBudget`]: the
/// image stream, the resources it was drawn under (by address: they live
/// for the whole render), the fill colour (a stencil's paint), the colour
/// conversion, and the transform's linear part (the reduction factors;
/// translation does not change them), compared bit for bit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ImageKey {
    image: ObjId,
    resources: usize,
    fill: [u32; 3],
    conversion: Conversion,
    scale: [u32; 4],
}

impl ImageKey {
    /// The key for one draw.
    pub(crate) fn new(
        image: ObjId,
        resources: *const (),
        fill: Rgb,
        conversion: Conversion,
        ctm: Transform,
    ) -> Self {
        Self {
            image,
            resources: resources as usize,
            fill: [fill.r, fill.g, fill.b].map(f32::to_bits),
            conversion,
            scale: [ctm.sx, ctm.kx, ctm.ky, ctm.sy].map(f32::to_bits),
        }
    }
}

/// The images decoded so far in one render, up to [`MAX_MEMO_BYTES`].
#[derive(Debug, Default)]
pub(crate) struct ImageMemo {
    images: RefCell<HashMap<ImageKey, DecodedImage>>,
    bytes: Cell<usize>,
}

impl ImageMemo {
    /// A copy of the image kept for `key`, if one was.
    pub(crate) fn get(&self, key: &ImageKey) -> Option<DecodedImage> {
        self.images.borrow().get(key).cloned()
    }

    /// Keep a copy of `image` unless the memo is full.
    pub(crate) fn insert(&self, key: ImageKey, image: &DecodedImage) {
        let bytes = self.bytes.get().saturating_add(texel_bytes(image));
        if bytes > MAX_MEMO_BYTES {
            return;
        }
        self.bytes.set(bytes);
        self.images.borrow_mut().insert(key, image.clone());
    }
}

fn texel_bytes(image: &DecodedImage) -> usize {
    let mut n = image.pixmap.data().len();
    if let Some(ink) = &image.ink {
        n += ink.cmy.data().len() + ink.k.data().len();
    }
    if let Some(op) = &image.overprint {
        n += op.tints.cmy.data().len() + op.tints.k.data().len();
        n += op.spots.iter().map(|s| s.tint.data().len()).sum::<usize>();
    }
    n
}

#[cfg(test)]
// Test code: a failed expectation should panic with its message.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use pdfcer_color::color::RenderingIntent;
    use tiny_skia::Pixmap;

    fn key(n: u32, sx: f32) -> ImageKey {
        ImageKey::new(
            ObjId::new(n, 0),
            std::ptr::null(),
            Rgb::BLACK,
            Conversion::new(RenderingIntent::default(), false),
            Transform::from_scale(sx, 1.0),
        )
    }

    fn image() -> DecodedImage {
        DecodedImage {
            pixmap: Pixmap::new(2, 2).unwrap(),
            ink: None,
            gray_source: false,
            overprint: None,
            icc_managed: false,
            notes: crate::image::ImageNotes::default(),
        }
    }

    #[test]
    fn a_stored_image_is_returned_for_its_key_only() {
        let memo = ImageMemo::default();
        memo.insert(key(1, 1.0), &image());
        assert_eq!(memo.get(&key(1, 1.0)).map(|i| i.pixmap.width()), Some(2));
        assert!(memo.get(&key(2, 1.0)).is_none());
        assert!(memo.get(&key(1, 2.0)).is_none());
    }

    #[test]
    fn translation_does_not_change_the_key() {
        let moved = Transform::from_row(1.0, 0.0, 0.0, 1.0, 40.0, 7.0);
        let k = |t| {
            ImageKey::new(
                ObjId::new(1, 0),
                std::ptr::null(),
                Rgb::BLACK,
                Conversion::new(RenderingIntent::default(), false),
                t,
            )
        };
        assert_eq!(k(moved), k(Transform::identity()));
    }

    #[test]
    fn the_memo_stops_taking_images_when_full() {
        let memo = ImageMemo::default();
        memo.bytes.set(MAX_MEMO_BYTES - 8);
        memo.insert(key(1, 1.0), &image());
        assert!(memo.get(&key(1, 1.0)).is_none());
    }
}
