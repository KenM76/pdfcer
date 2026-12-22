//! Enlarge a placed image's samples in place (pdfcer-gui request G198), the
//! twin of [`crate::deskew_image_with`]. The resampler is
//! `pdfcer_samples::resample_with`.

use pdfcer_model::object::ObjId;
use pdfcer_ocr::upscale::{MAX_OUTPUT_PIXELS, Upscale};
use pdfcer_session::kind::CommandKind;

use crate::deskew::{Target, deskew_target, do_operator, stage_resampled};
use crate::host::{DeskewFault, DeskewHost};

/// What `EditSession::upscale_image` did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageUpscale {
    /// The new, enlarged image XObject.
    pub image_id: ObjId,
    /// The `/XObject` resource name the page's content now invokes.
    pub resource_name: Vec<u8>,
    /// The image XObject no longer drawn at this place.
    pub replaced: ObjId,
    /// Whether `replaced` was deleted, because nothing else drew it.
    pub replaced_dropped: bool,
    /// The old `(width, height)` in samples.
    pub old_size: (u32, u32),
    /// The new `(width, height)` in samples.
    pub new_size: (u32, u32),
    /// The encoded size of the old image stream, in bytes.
    pub old_stream_bytes: usize,
    /// The encoded size of the new one, in the source's codec family
    /// ([`DeskewEncoding::SameFamily`](crate::DeskewEncoding::SameFamily)).
    pub new_stream_bytes: usize,
    /// What the operator should know (rule 4): the pixels were
    /// interpolated, and anything about the colour space or resources that
    /// changed.
    pub notes: Vec<String>,
}

/// Enlarge placed image `object_index`'s samples by `upscale`'s factor and
/// kernel as one undo entry ([`CommandKind::UpscaleImage`]);
/// `EditSession::upscale_image` documents the behaviour and each refusal.
///
/// # Errors
///
/// The host's refusals, [`DeskewFault::UpscaleUnsupported`] and
/// [`DeskewFault::ObjectNumbersExhausted`].
pub fn upscale_image<H: DeskewHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    upscale: Upscale,
) -> Result<ImageUpscale, H::Error> {
    if upscale.is_identity() {
        return Err(unsupported("a factor of 1 changes nothing").into());
    }
    let t = deskew_target(host, page_index, object_index)?.map_err(as_upscale_error)?;
    let old_size = (t.raster.width, t.raster.height);
    let new_size = checked_size(&t, upscale)?;
    let samples = pdfcer_samples::resample_with(
        &t.raster,
        &t.decoded.samples,
        new_size.0,
        new_size.1,
        Some(upscale.filter().into()),
    );
    let mut prior = Vec::new();
    let (image_id, new_stream_bytes, mut notes) = stage_resampled(
        host,
        &t,
        &samples,
        new_size,
        ("upscale:", Default::default()),
        &mut prior,
    )?;
    let resource_name = host.repoint_image_placement(
        CommandKind::UpscaleImage,
        page_index,
        t.placed.bytes,
        image_id,
        prior,
        do_operator,
    )?;
    let replaced_dropped = host.drop_replaced_image(CommandKind::UpscaleImage, page_index, t.id)?;
    notes.insert(0, resample_note(&t, upscale, old_size, new_size));
    Ok(ImageUpscale {
        image_id,
        resource_name,
        replaced: t.id,
        replaced_dropped,
        old_size,
        new_size,
        old_stream_bytes: t.stream.data_span.len,
        new_stream_bytes,
        notes,
    })
}

fn checked_size(t: &Target, upscale: Upscale) -> Result<(u32, u32), DeskewFault> {
    let (w, h) = upscale.output_size(t.raster.width, t.raster.height);
    if (w as usize).saturating_mul(h as usize) > MAX_OUTPUT_PIXELS {
        return Err(unsupported(&format!(
            "{w}x{h} would exceed {MAX_OUTPUT_PIXELS} pixels"
        )));
    }
    Ok((w, h))
}

fn resample_note(t: &Target, upscale: Upscale, old: (u32, u32), new: (u32, u32)) -> String {
    let how = if t.raster.indexed {
        "copied to the nearest sample (indexed colour)".to_owned()
    } else {
        format!("interpolated ({})", upscale.filter())
    };
    format!(
        "upscale: the image's pixels were {how} from {}x{} to {}x{}; no detail was added",
        old.0, old.1, new.0, new.1
    )
}

fn as_upscale_error(err: DeskewFault) -> DeskewFault {
    match err {
        DeskewFault::Unsupported { reason } => DeskewFault::UpscaleUnsupported { reason },
        other => other,
    }
}

fn unsupported(reason: &str) -> DeskewFault {
    DeskewFault::UpscaleUnsupported {
        reason: reason.to_owned(),
    }
}
