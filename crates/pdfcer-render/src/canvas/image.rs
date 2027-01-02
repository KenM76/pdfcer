//! Image paints: `Canvas::fill_image` and its §11.7.4.3 overprint twin.

use super::*;

impl Canvas<'_> {
    /// Fill `path` with an **image**, sampled through `tiny_skia`'s
    /// pattern shader over §8.9.4's unit square.
    ///
    /// # Why images do not go through [`Canvas::fill`]
    ///
    /// Because [`Brush::Image`] owns its texels (`Arc<Pixmap>`) and the
    /// interpreter does not — it holds a freshly decoded `Pixmap` by
    /// reference. Building a `BrushSpec` before the call would therefore
    /// copy the whole decoded raster **on every image paint, in paint
    /// mode, where nothing ever reads the copy**.
    ///
    /// Taking the borrow here moves that copy inside the recording branch,
    /// which is the only branch that needs an owned image. Paint mode
    /// builds the shader straight off the borrow, exactly as the inline
    /// code it replaced did.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_image(
        &mut self,
        path: &Path,
        texels: &Pixmap,
        ink: Option<&crate::image::CmykTexels>,
        // The image's colour AS AUTHORED — process tints plus one plane per
        // spot colorant — when the interpreter wants the spots deposited
        // (`Pass 238.0`). `None` under the composite device model, and for
        // every image whose space names no spot. Taken in preference to
        // `ink` when EVERY spot gets a plane; see the Cmyk arm.
        authored: Option<&crate::image::OverprintSource>,
        // What to do to the spot planes this image does NOT name. Only a
        // colorant buffer reads it; every other destination has no planes.
        spot_source: crate::cmyk_buffer::SpotSource,
        quality: FilterQuality,
        image_to_user: crate::deep_zoom::ImageMap,
        // §11.6.4.4: the fill's constant alpha `/ca`, which an image paint
        // takes exactly as a path fill does (§11.3.7.2).
        alpha: f32,
        blend: BlendMode,
        anti_alias: bool,
        ctm: Transform,
        clip: ClipRef<'_>,
    ) {
        let alpha = alpha.clamp(0.0, 1.0);
        let shape = ImageShape {
            path,
            quality,
            image_to_user,
            anti_alias,
            ctm,
            clip: clip.coverage(),
        };
        match self {
            Self::Record(r) => record_image(r, &shape, texels, clip, alpha, blend),
            Self::Paint(p) => shape.draw(texels, p, alpha, blend),
            Self::Cmyk(b) => {
                fill_image_cmyk(b, &shape, texels, ink, authored, spot_source, alpha, blend);
            }
            Self::Knockout(k) => {
                // An image carries its own per-sample alpha, and that alpha
                // is SHAPE here, not opacity: §11.6.4.2 makes an image's
                // `/SMask` an object-shape input unless `/AIS` says
                // otherwise. So `q_s = 1` and the scratch's alpha channel
                // is `f_s` directly.
                let bounds = fill_bounds(path, ctm);
                k.element(bounds, alpha, blend, |scratch| {
                    shape.draw(texels, scratch, 1.0, blend);
                });
            }
        }
    }

    /// Paint an image through **§11.7.4.3's `CompatibleOverprint`** —
    /// Table 149 applied per colour component, with the source tints
    /// arriving per *sample* rather than per paint.
    ///
    /// # Why an image needs its own entry point at all
    ///
    /// [`Interpreter::paint_overprint`](crate::interpret) covers paths and
    /// glyphs, and it composites **one** source colour through a coverage
    /// mask. An image has a different colour at every texel, so the source
    /// cannot be a `[f32; 4]`. What it *can* be — and this is the whole
    /// reason the operation is affordable — is a second and third
    /// rasterisation of the **same** shape through the **same** shader, one
    /// carrying `C, M, Y` and one carrying `K`, exactly as
    /// [`Canvas::fill_image`]'s ink path already does for a `DeviceCMYK`
    /// image. Identical transform, identical filter quality, identical edge
    /// coverage; only the values sampled differ. Reconstructing the mapping
    /// by inverting the CTM and sampling per device pixel would be a second
    /// implementation of the resampling and would disagree with the first at
    /// every edge.
    ///
    /// `rules` are computed **once by the caller**, from the image's colour
    /// space. That is Table 149's own shape, not a shortcut: its
    /// `Separation`/`DeviceN` row selects on **which colorants the space
    /// names**, never on their tints, and one image has one colour space.
    ///
    /// # Returns
    ///
    /// `Some(changed_pixels)` when the composite ran; **`None` when this
    /// canvas cannot read its destination back**, which a recording canvas
    /// never can. The caller's documented response to `None` is to paint the
    /// image normally **and disclose the shortfall** — never to paint
    /// nothing, and never to paint normally in silence (rule 4).
    ///
    /// A `Some(0)` is a success, not a fallback: it means the composite ran
    /// and turned out to change nothing, which is a different fact from
    /// "overprint was not applied" and is counted as such.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_image_overprint(
        &mut self,
        path: &Path,
        tints: &crate::image::CmykTexels,
        // The image's spot planes (`Pass 238.0`), each already resolved to
        // a plane index by the interpreter — empty when the image names no
        // spot, or when any of them was refused a plane. Under overprint a
        // plane the source names takes the source's tint and every other
        // plane keeps the backdrop, which is Table 149's `Separation` /
        // `DeviceN` row applied to the planes it was written for.
        spots: &[(usize, &crate::image::SpotTexel)],
        rules: [crate::overprint::ComponentRule; 4],
        // How an sRGB destination converts; a CMYK destination ignores it.
        pair: crate::overprint::InkPair,
        quality: FilterQuality,
        image_to_user: crate::deep_zoom::ImageMap,
        anti_alias: bool,
        ctm: Transform,
        clip: ClipRef<'_>,
        alpha: f32,
    ) -> Option<u32> {
        // A recording canvas has no destination to read; poison it by name
        // rather than dropping the effect silently. Checked FIRST so the two
        // scratch allocations below are not paid for a canvas that cannot
        // use them.
        if matches!(self, Self::Record(_)) {
            self.refuse(PoisonReason::Overprint);
            return None;
        }
        let (w, h) = (self.width(), self.height());
        let (Some(mut cmy), Some(mut k)) = (Pixmap::new(w, h), Pixmap::new(w, h)) else {
            return None;
        };
        let mut spot_pix: Vec<(usize, Pixmap)> = Vec::with_capacity(spots.len());
        for (plane, _) in spots {
            spot_pix.push((*plane, Pixmap::new(w, h)?));
        }
        // The identical shader/transform/quality/clip pair `fill_image`'s ink
        // branch uses. `SourceOver` into a transparent scratch: the blend
        // mode belongs to the composite below, and letting `tiny_skia` apply
        // it here would blend against an empty scratch and silently reduce
        // every mode to Normal.
        {
            let shape = ImageShape {
                path,
                quality,
                image_to_user,
                anti_alias,
                ctm,
                clip: clip.coverage(),
            };
            let draw = |src: &Pixmap, dst: &mut Pixmap| {
                shape.draw(src, dst, 1.0, BlendMode::SourceOver);
            };
            draw(&tints.cmy, &mut cmy);
            draw(&tints.k, &mut k);
            for ((_, spot), (_, dst)) in spots.iter().zip(spot_pix.iter_mut()) {
                draw(&spot.tint, dst);
            }
        }
        let region = device_region(fill_bounds(path, ctm), 1.0, w, h)?;
        // Un-premultiply by the alpha both planes were multiplied by — the
        // same dance `composite_cmyk_image` performs, and the reason
        // `write_ink` premultiplies in the first place. The alpha IS the
        // sample's coverage: §11.6.4.2 makes an image's own alpha *shape*,
        // and the constant `ca` is opacity, so the two multiply rather than
        // one standing in for the other.
        let source_at = |x: u32, y: u32| {
            let idx = (y * w + x) as usize;
            let (cm, kk) = (cmy.pixels().get(idx)?, k.pixels().get(idx)?);
            let a = f32::from(cm.alpha()) / 255.0;
            if a <= 0.0 {
                return None;
            }
            let un = |v: u8| f32::from(v) / 255.0 / a;
            Some((
                [un(cm.red()), un(cm.green()), un(cm.blue()), un(kk.red())],
                a,
            ))
        };
        if let Some(b) = self.cmyk_mut() {
            if spot_pix.is_empty() {
                return Some(b.composite_overprint_varying(region, rules, alpha, source_at));
            }
            let spot_at = |x: u32, y: u32| {
                let idx = (y * w + x) as usize;
                let mut out: [Option<f32>; crate::compositor::MAX_SPOTS] =
                    [None; crate::compositor::MAX_SPOTS];
                for (plane, px) in &spot_pix {
                    if let (Some(slot), Some(p)) = (out.get_mut(*plane), px.pixels().get(idx)) {
                        let a = f32::from(p.alpha()) / 255.0;
                        *slot = (a > 0.0).then(|| f32::from(p.red()) / 255.0 / a);
                    }
                }
                out
            };
            return Some(
                b.composite_overprint_varying_spots(region, rules, alpha, |x, y| {
                    source_at(x, y).map(|(c, a)| (c, spot_at(x, y), a))
                }),
            );
        }
        // Every other destination reads back as sRGB. `pixmap_mut` handles
        // the knockout accumulator's disclosure itself and answers `None`
        // for anything that cannot read back at all.
        let dest = self.pixmap_mut()?;
        Some(crate::overprint::composite_varying(
            dest, rules, alpha, region, pair, source_at,
        ))
    }
}

/// One image placement: the shader inputs every image route rasterises
/// through. Sharing them is what makes an image edge land on identical
/// pixels on every route; only the composite differs.
#[derive(Clone, Copy)]
pub(super) struct ImageShape<'p> {
    pub path: &'p Path,
    pub quality: FilterQuality,
    pub image_to_user: crate::deep_zoom::ImageMap,
    pub anti_alias: bool,
    pub ctm: Transform,
    pub clip: Option<&'p Mask>,
}

impl ImageShape<'_> {
    /// Rasterise `src` through this placement into `dst`.
    pub(super) fn draw(&self, src: &Pixmap, dst: &mut Pixmap, opacity: f32, blend: BlendMode) {
        let size = (dst.width(), dst.height());
        let (src, to_path) =
            crate::deep_zoom::sampled(src, self.image_to_user, self.path, self.ctm, size);
        let upright = crate::image_over::Draw {
            texels: src.as_ref(),
            to_path,
            path: self.path,
            ctm: self.ctm,
            quality: self.quality,
            opacity: opacity.clamp(0.0, 1.0),
            blend,
            anti_alias: self.anti_alias,
            clip: self.clip,
        };
        if crate::image_over::draw(dst, &upright) {
            return;
        }
        let paint = Paint {
            shader: Pattern::new(
                src.as_ref().as_ref(),
                SpreadMode::Pad,
                self.quality,
                opacity,
                to_path,
            ),
            blend_mode: blend,
            anti_alias: self.anti_alias,
            force_hq_pipeline: false,
        };
        dst.fill_path_fit(self.path, &paint, FillRule::Winding, self.ctm, self.clip);
    }
}

/// The recording arm of [`Canvas::fill_image`].
fn record_image(
    r: &mut Recorder,
    shape: &ImageShape<'_>,
    texels: &Pixmap,
    clip: ClipRef<'_>,
    alpha: f32,
    blend: BlendMode,
) {
    r.push_masked(
        Op::Fill {
            bounds: fill_bounds(shape.path, shape.ctm),
            glyph: None,
            path: Arc::new(shape.path.clone()),
            brush: BrushSpec {
                // HERE is the copy this method's borrow exists to
                // defer — paid once, in the only branch that will
                // ever read it.
                brush: Brush::Image {
                    texels: Arc::new(texels.clone()),
                    quality: shape.quality,
                    transform: shape.image_to_user.to_path,
                    opacity: alpha,
                },
                blend,
                anti_alias: shape.anti_alias,
                // A recorded image brush is replayed into a
                // `Pixmap`, never into a colorant buffer -- a
                // display list is refused outright on a subtractive
                // page. See `PoisonReason::ColorantBuffer`.
                cmyk: None,
                // Same reason, and doubly so: an image brush states
                // no colorants at all, spot or process.
                spots: Vec::new(),
                process_tints: None,
                all_colorants: None,
                overprint_process: None,
            },
            rule: FillRule::Winding,
            ctm: shape.ctm,
            clip: clip.id,
        },
        clip.mask,
    );
}

/// The colorant-buffer arm of [`Canvas::fill_image`]: the spot route, then
/// the ink route, then the sRGB bridge.
///
/// `DecodedImage::ink` carries the authored colorants for a `DeviceCMYK`
/// image, so that ink reaches the canvas and no `CMYK -> sRGB -> CMYK` round
/// trip is needed (see `CmykBuffer::composite_cmyk_image` for why no inverse
/// would serve: `CMYK -> sRGB` is many-to-one). The bridge runs only for an
/// image where sRGB genuinely is all there is.
///
/// The spot route (`Pass 238.0`) is tried before the ink route because it
/// is the same information one level less flattened: `authored.tints` are
/// the process tints the file stated (all zero for a pure spot) and each
/// `authored.spots` plane is one colorant's tint. If any colorant is refused
/// a plane (roster cap, byte ceiling) the whole image falls through to
/// `ink`, the tint transform's output, which already contains every spot as
/// process ink. Never both: that lays the ink down twice.
#[allow(clippy::too_many_arguments)] // the fill_image inputs this arm reads
fn fill_image_cmyk(
    b: &mut crate::cmyk_buffer::CmykBuffer,
    shape: &ImageShape<'_>,
    texels: &Pixmap,
    ink: Option<&crate::image::CmykTexels>,
    authored: Option<&crate::image::OverprintSource>,
    spot_source: crate::cmyk_buffer::SpotSource,
    alpha: f32,
    blend: BlendMode,
) {
    let cblend =
        crate::compositor::blend_from_tiny_skia(blend).unwrap_or(crate::compositor::Blend::Normal);
    if let Some(src) = authored
        && !src.spots.is_empty()
        && spot_route(b, shape, src, alpha, cblend, spot_source)
    {
        return;
    }
    if let Some(ink) = ink
        && ink_route(b, shape, ink, alpha, cblend, spot_source)
    {
        return;
    }
    // Every other image: sRGB is the only information there is.
    //
    // `SourceOver` into a transparent scratch, then the real blend on the
    // way into the buffer -- letting `tiny_skia` apply the blend would blend
    // against the scratch, which is empty, and silently reduce every mode
    // to `Normal`.
    if let Some(mut scratch) = Pixmap::new(b.width(), b.height()) {
        shape.draw(texels, &mut scratch, 1.0, BlendMode::SourceOver);
        let region = device_region(
            fill_bounds(shape.path, shape.ctm),
            1.0,
            b.width(),
            b.height(),
        );
        if let Some(region) = region {
            b.composite_srgb_with(&scratch, region, alpha, cblend, spot_source);
        }
    }
}

/// The spot route of [`fill_image_cmyk`]. `true` when the image was
/// composited (or its region is empty) and nothing further may paint it.
fn spot_route(
    b: &mut crate::cmyk_buffer::CmykBuffer,
    shape: &ImageShape<'_>,
    src: &crate::image::OverprintSource,
    alpha: f32,
    cblend: crate::compositor::Blend,
    spot_source: crate::cmyk_buffer::SpotSource,
) -> bool {
    let mut planes: Vec<usize> = Vec::with_capacity(src.spots.len());
    for spot in &src.spots {
        match b.spot_index(&spot.colorant, || (*spot.lut).clone()) {
            Some(plane) => planes.push(plane),
            None => break,
        }
    }
    if planes.len() != src.spots.len() {
        return false;
    }
    let (Some(mut cmy), Some(mut k)) = (
        Pixmap::new(b.width(), b.height()),
        Pixmap::new(b.width(), b.height()),
    ) else {
        return false;
    };
    shape.draw(&src.tints.cmy, &mut cmy, 1.0, BlendMode::SourceOver);
    shape.draw(&src.tints.k, &mut k, 1.0, BlendMode::SourceOver);
    let mut spot_pix: Vec<Pixmap> = Vec::with_capacity(src.spots.len());
    for spot in &src.spots {
        let Some(mut px) = Pixmap::new(b.width(), b.height()) else {
            return false;
        };
        shape.draw(&spot.tint, &mut px, 1.0, BlendMode::SourceOver);
        spot_pix.push(px);
    }
    let pairs: Vec<(usize, &Pixmap)> = planes.iter().copied().zip(spot_pix.iter()).collect();
    if let Some(region) = device_region(
        fill_bounds(shape.path, shape.ctm),
        1.0,
        b.width(),
        b.height(),
    ) {
        b.composite_cmyk_image(&cmy, &k, &pairs, region, alpha, cblend, spot_source);
    }
    true
}

/// The ink route of [`fill_image_cmyk`]: a `DeviceCMYK` image's authored
/// ink, rasterised twice through the identical shape so it lands on exactly
/// the pixels the sRGB path would have covered. `true` when it ran.
fn ink_route(
    b: &mut crate::cmyk_buffer::CmykBuffer,
    shape: &ImageShape<'_>,
    ink: &crate::image::CmykTexels,
    alpha: f32,
    cblend: crate::compositor::Blend,
    spot_source: crate::cmyk_buffer::SpotSource,
) -> bool {
    let (Some(mut cmy), Some(mut k)) = (
        Pixmap::new(b.width(), b.height()),
        Pixmap::new(b.width(), b.height()),
    ) else {
        return false;
    };
    shape.draw(&ink.cmy, &mut cmy, 1.0, BlendMode::SourceOver);
    shape.draw(&ink.k, &mut k, 1.0, BlendMode::SourceOver);
    if let Some(region) = device_region(
        fill_bounds(shape.path, shape.ctm),
        1.0,
        b.width(),
        b.height(),
    ) {
        b.composite_cmyk_image(&cmy, &k, &[], region, alpha, cblend, spot_source);
    }
    true
}
