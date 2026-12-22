//! Placing a new image as page content (ISO 32000-1 §8.9.5, §7.8.2): the
//! `add_image` verb and the disclosures it reports.

use super::place::{PlaceFault, PlaceGate, PlaceHost, alloc, created, length_dict, page_at};
use crate::image_import::ImportedImage;
use crate::image_author::{ImageAuthorDisclosures, ImageAuthorOutcome, ImageFit, NewImage};
use pdfcer_model::PdfVersion;
use pdfcer_model::object::{ObjId, Object, Stream};
use pdfcer_model::page_tree::{PageSlot, Rect};
use pdfcer_model::writer::content::ContentBuilder;
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

/// What [`add_image`] needs beyond [`PlaceHost`]: the layer and hand-signature
/// marking of the content a placement adds, and one document fact.
pub trait ImageAddHost: PlaceHost {
    /// The state [`Self::snapshot_marks`] records for [`Self::apply_marks`].
    type Marked;

    /// Validate the marks and record the page's state before the placement.
    /// Called only when `layer` or `hand_signature` is set.
    fn snapshot_marks(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        hand_signature: Option<&str>,
    ) -> Result<Self::Marked, Self::Error>;

    /// Wrap the content added since `before` in its marks.
    fn apply_marks(
        &mut self,
        page_index: usize,
        before: &Self::Marked,
        layer: Option<ObjId>,
        hand_signature: Option<&str>,
    ) -> Result<(), Self::Error>;

    /// Whether the document carries a `/StructTreeRoot`.
    fn document_is_tagged(&self) -> bool;
}

/// Place `spec.image` on page `spec.page_index` as content, one
/// `CommandKind::AddImage` command (plus the marking command when a layer
/// or hand signature is set).
///
/// The one `cm` matrix is the composite `O x S x T` of the EXIF orientation's
/// unit-square matrix, the scale to the placed size and the translation to
/// its lower-left corner (§8.9.4).
///
/// # Errors
///
/// A rectangle with no area, a refused gate, a page out of range, object
/// numbers exhausted, a page that is not a dictionary, or a refusal of the
/// marks, each as the host's error.
pub fn add_image<H: ImageAddHost>(
    host: &mut H,
    spec: &NewImage<'_>,
) -> Result<ImageAuthorOutcome, H::Error> {
    let img = spec.image;
    let (rw, rh) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    // `<=` plus an explicit NaN test rather than `!(> 0.0)`: a NaN compares
    // false against every ordering operator.
    if rw <= 0.0 || rh <= 0.0 || rw.is_nan() || rh.is_nan() {
        return Err(PlaceFault::RectDegenerate { w: rw, h: rh }.into());
    }
    host.check_gate(PlaceGate::Content)?;
    let layer = spec.layer;
    let hand = spec.hand_signature.as_deref();
    let marked = if layer.is_none() && hand.is_none() {
        None
    } else {
        Some(host.snapshot_marks(spec.page_index, layer, hand)?)
    };
    let slots = host.page_slots()?;
    let page_id = page_at(&slots, spec.page_index)?;

    let placed = spec.placed_rect();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let (image_id, soft_mask_id) = host.stage_image_xobject(img, &mut objects)?;
    let name = host.free_xobject_name(page_id, &slots);
    let content_id = stage_draw_content(host, img, &placed, &name, &mut objects)?;
    attach_to_page(
        host,
        (page_id, &slots),
        content_id,
        (&name, image_id),
        &mut objects,
    )?;

    let disclosures = image_disclosures(host, spec, &placed, soft_mask_id.is_some());

    apply::commit(
        host,
        Command {
            kind: CommandKind::AddImage,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    if let Some(snapshot) = &marked {
        host.apply_marks(spec.page_index, snapshot, layer, hand)?;
    }

    Ok(ImageAuthorOutcome {
        image_id,
        soft_mask_id,
        content_id,
        resource_name: name,
        placed_rect: placed,
        disclosures,
    })
}

/// Stage the content stream that draws the image named `name` with the
/// composite matrix, and return its id.
fn stage_draw_content<H: ImageAddHost>(
    host: &mut H,
    img: &ImportedImage,
    placed: &Rect,
    name: &[u8],
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, H::Error> {
    let (pw, ph) = (placed.urx - placed.llx, placed.ury - placed.lly);
    let [oa, ob, oc, od, oe, of] = img.orientation.unit_square_matrix();
    let mut cb = ContentBuilder::new();
    cb.save_state();
    cb.concat_matrix(
        oa * pw,
        ob * ph,
        oc * pw,
        od * ph,
        oe * pw + placed.llx,
        of * ph + placed.lly,
    );
    cb.invoke_xobject(name);
    cb.restore_state();
    let content = cb.into_bytes();
    let content_id = alloc(host)?;
    let span = host.core_mut().stage_bytes(&content);
    objects.push(created(
        content_id,
        Object::Stream(Stream {
            dict: length_dict(content.len()),
            data_span: span,
        }),
    ));
    Ok(content_id)
}

/// Append `content_id` to the page's `/Contents` and register the image
/// under `image.0`, as one write of the page dictionary.
fn attach_to_page<H: ImageAddHost>(
    host: &mut H,
    page: (ObjId, &[PageSlot]),
    content_id: ObjId,
    image: (&[u8], ObjId),
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), H::Error> {
    let (page_id, slots) = page;
    let Some(Object::Dict(page_dict)) = host.core().value(page_id) else {
        return Err(PlaceFault::NotADictionary {
            id: page_id,
            key: "Contents",
        }
        .into());
    };
    let mut updated = page_dict.clone();
    let mut wrap = None;
    pdfcer_session::page_overlay::append_page_content(
        host.core_mut(),
        &mut updated,
        content_id,
        &mut wrap,
        objects,
    )
    .ok_or(PlaceFault::ObjectNumbersExhausted)?;
    pdfcer_session::page_overlay::add_page_xobjects(
        host.core(),
        &mut updated,
        page_id,
        &[(image.0.to_vec(), image.1)],
        slots,
    );
    objects.push(ObjectWrite {
        id: page_id,
        before: host.core().state.get(&page_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    Ok(())
}

/// The disclosure set for one placement of `spec` at `placed`, shared by
/// [`add_image`] and the replace-image verb so both quote one derivation.
pub fn image_disclosures<H: ImageAddHost>(
    host: &H,
    spec: &NewImage<'_>,
    placed: &Rect,
    soft_mask_written: bool,
) -> ImageAuthorDisclosures {
    let img = spec.image;
    let notes = img.notes;
    let (pw, ph) = (placed.urx - placed.llx, placed.ury - placed.lly);
    let (px_w, px_h) = img.display_size_px();
    // The pure preview, never re-derived here: a shell shows the operator
    // this number before they commit, and the outcome must quote the same
    // derivation over the same rectangle.
    let (dpi_x, dpi_y) = spec.effective_dpi();

    let requested = spec.rect;
    let (rw, rh) = (requested.urx - requested.llx, requested.ury - requested.lly);
    // A half-point slack tolerance: a rectangle whose aspect matches the
    // image's to within half a point is not letterboxed in any sense the
    // operator would recognise.
    let letterboxed =
        spec.fit == ImageFit::Contain && ((rw - pw).abs() > 0.5 || (rh - ph).abs() > 0.5);
    let aspect_distorted = spec.fit == ImageFit::Stretch
        && px_w > 0
        && px_h > 0
        && rh > 0.0
        && ((rw / rh) - (f64::from(px_w) / f64::from(px_h))).abs() > 0.01;

    let version_ahead_of_document = notes.requires_pdf_version.and_then(|feature| {
        let doc = host.core().base.version();
        let (major, minor) = feature.since();
        let needs = PdfVersion { major, minor };
        (doc < needs).then_some((feature, doc))
    });

    ImageAuthorDisclosures {
        letterboxed,
        aspect_distorted,
        effective_dpi: (dpi_x, dpi_y),
        below_screen_resolution: spec.below_screen_resolution(),
        recompressed: notes.recompressed,
        requested_compression: notes.requested_compression,
        applied_compression: notes.applied_compression,
        lossless_from_lossy: notes.lossless_from_lossy,
        jpeg_from_lossy: notes.jpeg_from_lossy,
        jpeg_quality: notes.jpeg_quality,
        source_bytes: notes.source_bytes,
        stored_bytes: notes.stored_bytes,
        soft_mask_written,
        // `pdfcer-render` composites both mechanisms this placement can write.
        transparency_not_previewed: false,
        colour_key_mask_written: img.color_key_mask.is_some(),
        colour_profile_dropped: notes.colour_profile_dropped,
        cmyk_polarity_unverifiable: notes.cmyk_polarity_unverifiable,
        progressive_jpeg: notes.progressive_jpeg,
        exif_orientation_applied: notes.exif_orientation,
        bmp_fourth_byte_ignored: notes.bmp_fourth_byte_ignored,
        bmp_pixel_offset_repaired: notes.bmp_pixel_offset_repaired,
        version_ahead_of_document,
        tagged_document: host.document_is_tagged(),
        tiff_pages_ignored: notes.tiff_pages_ignored,
        gif_frames_ignored: notes.gif_frames_ignored,
        tiff_associated_alpha_unpremultiplied: notes.tiff_associated_alpha_unpremultiplied,
        tiff_white_is_zero_inverted: notes.tiff_white_is_zero_inverted,
        tiff_extra_samples_dropped: notes.tiff_extra_samples_dropped,
        tiff_palette_assumed_8bit: notes.tiff_palette_assumed_8bit,
    }
}
