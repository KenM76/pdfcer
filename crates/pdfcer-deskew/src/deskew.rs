//! Measure and correct the skew of a placed scan image (pdfcer-gui request
//! G165).

use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::view::DocumentView;
use pdfcer_redact::image::{Allocator, Decoded, ImageOutcome};
use pdfcer_samples::{MAX_SKEW_DEGREES, Raster, SkewEstimate};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_vector::{ImageObject, ImageSource, PageObjects, VectorObject};

use crate::encode::{self, DeskewEncoding};
use crate::host::{DeskewFault, DeskewHost};

/// The smallest correction `EditSession::deskew_image` performs; a smaller
/// one would resample every pixel for no visible change.
pub const MIN_DESKEW_DEGREES: f64 = 0.01;

/// What `EditSession::deskew_image` did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageDeskew {
    /// The new, straightened image XObject.
    pub image_id: ObjId,
    /// The `/XObject` resource name the page's content now invokes.
    pub resource_name: Vec<u8>,
    /// The image XObject no longer drawn at this place.
    pub replaced: ObjId,
    /// Whether `replaced` was deleted, because nothing else drew it. When
    /// another placement, page or form may still draw it, it stays.
    pub replaced_dropped: bool,
    /// The correction applied, in degrees: the content was rotated this far
    /// clockwise as displayed ([`crate::deskew`] on the sign).
    pub angle_degrees: f64,
    /// The encoded size of the old image stream, in bytes.
    pub old_stream_bytes: usize,
    /// The encoded size of the new one, in the codec [`DeskewEncoding`]
    /// chose: by default the source's family, so a JPEG scan stays
    /// `DCTDecode` and a 1-bit fax or JBIG2 scan becomes CCITT Group 4.
    pub new_stream_bytes: usize,
    /// What the operator should know (rule 4): the pixels were resampled,
    /// and anything about the colour space or resources that changed.
    pub notes: Vec<String>,
}

/// A placed image decoded for analysis.
pub(crate) struct Target {
    pub(crate) placed: ImageObject,
    pub(crate) id: ObjId,
    pub(crate) stream: Stream,
    pub(crate) decoded: Decoded,
    pub(crate) raster: Raster,
    pub(crate) resources: Dict,
}

/// Measure the skew of placed image `object_index` on page `page_index`;
/// `EditSession::detect_image_skew` documents it.
///
/// # Errors
///
/// The host's refusals, and [`DeskewFault::Unsupported`].
pub fn detect_image_skew<H: DeskewHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
) -> Result<Option<SkewEstimate>, H::Error> {
    let t = deskew_target(host, page_index, object_index)??;
    Ok(pdfcer_samples::detect_in_samples(
        &t.raster,
        &t.decoded.samples,
    ))
}

/// [`detect_image_skew`] on any [`DocumentView`], read-only, for a placed
/// image already looked up, on page resources `resources`.
///
/// # Errors
///
/// [`DeskewFault::Unsupported`] for an image the correction would refuse.
pub fn detect_skew_of(
    view: &DocumentView<'_>,
    placed: ImageObject,
    resources: Dict,
) -> Result<Option<SkewEstimate>, DeskewFault> {
    let t = decode_target(view, placed, resources)?;
    Ok(pdfcer_samples::detect_in_samples(
        &t.raster,
        &t.decoded.samples,
    ))
}

/// Rotate placed image `object_index`'s samples by `angle_degrees` as one
/// undo entry ([`CommandKind::DeskewImage`]); `EditSession::deskew_image_with`
/// documents the behaviour and each refusal.
///
/// # Errors
///
/// The host's refusals, [`DeskewFault::Unsupported`] and
/// [`DeskewFault::ObjectNumbersExhausted`].
pub fn deskew_image_with<H: DeskewHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    angle_degrees: f64,
    encoding: DeskewEncoding,
) -> Result<ImageDeskew, H::Error> {
    check_angle(angle_degrees)?;
    let t = deskew_target(host, page_index, object_index)??;
    let rotated = pdfcer_samples::rotate_samples(&t.raster, &t.decoded.samples, angle_degrees)
        .ok_or_else(|| unsupported("its samples are shorter than its dimensions require"))?;
    let mut prior = Vec::new();
    let size = (t.raster.width, t.raster.height);
    let (image_id, new_stream_bytes, mut notes) =
        stage_resampled(host, &t, &rotated, size, ("deskew:", encoding), &mut prior)?;
    let resource_name = host.repoint_image_placement(
        CommandKind::DeskewImage,
        page_index,
        t.placed.bytes,
        image_id,
        prior,
        do_operator,
    )?;
    let replaced_dropped = host.drop_replaced_image(CommandKind::DeskewImage, page_index, t.id)?;
    notes.insert(
        0,
        format!(
            "deskew: the image's pixels were resampled to rotate it {angle_degrees}° clockwise"
        ),
    );
    Ok(ImageDeskew {
        image_id,
        resource_name,
        replaced: t.id,
        replaced_dropped,
        angle_degrees,
        old_stream_bytes: t.stream.data_span.len,
        new_stream_bytes,
        notes,
    })
}

/// Stage `samples`, a `width x height` image in `t`'s layout encoded as
/// `encoding` asks (and any `/ICCBased` stream its dictionary rewrite
/// needs), into `prior`; returns its id, its encoded size and the notes,
/// each prefixed `note_prefix`.
pub(crate) fn stage_resampled<H: DeskewHost>(
    host: &mut H,
    t: &Target,
    samples: &[u8],
    (width, height): (u32, u32),
    (note_prefix, encoding): (&str, DeskewEncoding),
    prior: &mut Vec<ObjectWrite>,
) -> Result<(ObjId, usize, Vec<String>), DeskewFault> {
    let coded = {
        let view = host.core().view();
        let raw = view.slice(t.stream.data_span).unwrap_or_default();
        encode::encode(t, raw, samples, (width, height), encoding, note_prefix)
    };
    let core = host.core_mut();
    let number = core
        .alloc_number()
        .ok_or(DeskewFault::ObjectNumbersExhausted)?;
    let image_id = ObjId::new(number, 0);
    let mut next = core
        .next_number
        .ok_or(DeskewFault::ObjectNumbersExhausted)?;
    let mut out = ImageOutcome::default();
    let base_len = core.base.bytes().len();
    let mut alloc = Allocator {
        staging: &mut core.staging,
        base_len,
        next_num: &mut next,
    };
    let dict = pdfcer_redact::image::rewrite_dict(
        &t.stream.dict,
        &t.decoded,
        &t.resources,
        &mut alloc,
        &mut out,
    );
    let mut dict = dict;
    dict.insert(Name::from(b"Width"), Object::Integer(i64::from(width)));
    dict.insert(Name::from(b"Height"), Object::Integer(i64::from(height)));
    let image = alloc.encoded_stream(dict, &coded.data, coded.filter, coded.parms);
    core.next_number = Some(next);
    let new_bytes = match &image {
        Object::Stream(s) => s.data_span.len,
        _ => 0,
    };
    for (id, object) in out.objects.into_iter().chain([(image_id, image)]) {
        prior.push(ObjectWrite {
            id,
            before: None,
            after: Some(object),
        });
    }
    let notes = out
        .notes
        .into_iter()
        .map(|n| n.replacen("redaction:", note_prefix, 1))
        .chain(coded.notes)
        .collect();
    Ok((image_id, new_bytes, notes))
}

/// The image placement, decoded, after every refusal that does not
/// depend on the angle.
pub(crate) fn deskew_target<H: DeskewHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
) -> Result<Result<Target, DeskewFault>, H::Error> {
    let placed = host.editable_placed_image(page_index, object_index)?;
    let resources = host.page_resources(page_index)?;
    Ok(decode_target(&host.core().view(), placed, resources))
}

/// The page's largest placed image by area on the page, `None` when it
/// draws none (form XObjects are not counted).
pub fn largest_image(model: &PageObjects) -> Option<usize> {
    let area = |img: &ImageObject| (img.ctm.a * img.ctm.d - img.ctm.b * img.ctm.c).abs();
    model
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| match o {
            VectorObject::Image(img) if img.source != ImageSource::Form => Some((i, area(img))),
            _ => None,
        })
        .fold(None, |best: Option<(usize, f64)>, (i, a)| match best {
            Some((_, b)) if b >= a => best,
            _ => Some((i, a)),
        })
        .map(|(i, _)| i)
}

/// `placed`, decoded for analysis, after every refusal that does not depend
/// on the angle.
pub(crate) fn decode_target(
    view: &DocumentView<'_>,
    placed: ImageObject,
    resources: Dict,
) -> Result<Target, DeskewFault> {
    let id = match (placed.source, placed.xobject) {
        (ImageSource::XObject, Some(id)) => id,
        _ => return Err(unsupported("it is an inline image")),
    };
    let Some(Object::Stream(stream)) = view.graph().value(id).cloned() else {
        return Err(unsupported("its XObject is not a stream"));
    };
    for key in [&b"SMask"[..], b"Mask"] {
        if stream.dict.get(key).is_some() {
            let key = String::from_utf8_lossy(key);
            return Err(unsupported(&format!(
                "it has a /{key}, which would no longer line up"
            )));
        }
    }
    let raw = view
        .slice(stream.data_span)
        .ok_or_else(|| unsupported("its stream data lies outside the file"))?;
    let decoded = pdfcer_redact::image::decode(view, &stream.dict, raw, false, &resources)
        .map_err(|why| unsupported(&why))?;
    if decoded.embedded_alpha.is_some() || decoded.preblended_alpha_dropped {
        return Err(unsupported(
            "its codestream carries transparency, which would not survive",
        ));
    }
    if !matches!(decoded.bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(unsupported(&format!(
            "it has {} bits per component; 1, 2, 4, 8 or 16 are supported",
            decoded.bpc
        )));
    }
    let raster = Raster {
        width: decoded.width,
        height: decoded.height,
        components: decoded.components,
        bpc: decoded.bpc,
        paper_is_ones: decoded.paper,
        indexed: is_indexed(view, &stream.dict, &resources),
    };
    Ok(Target {
        placed,
        id,
        stream,
        decoded,
        raster,
        resources,
    })
}

/// The `/name Do` that draws a staged image XObject.
pub(crate) fn do_operator(name: &[u8]) -> Vec<u8> {
    let mut out = vec![b'/'];
    // `free_name_in` names are regular-character ASCII (§7.3.5).
    out.extend_from_slice(name);
    out.extend_from_slice(b" Do");
    out
}

/// The fault for an image this verb cannot rewrite, with `reason` shown to the operator.
pub(crate) fn unsupported(reason: &str) -> DeskewFault {
    DeskewFault::Unsupported {
        reason: reason.to_owned(),
    }
}

fn check_angle(angle: f64) -> Result<(), DeskewFault> {
    if !angle.is_finite() || angle.abs() > MAX_SKEW_DEGREES {
        return Err(unsupported(&format!(
            "the angle {angle}° is outside ±{MAX_SKEW_DEGREES}°"
        )));
    }
    if angle.abs() < MIN_DESKEW_DEGREES {
        return Err(unsupported(&format!(
            "the angle {angle}° is below {MIN_DESKEW_DEGREES}°; there is nothing to correct"
        )));
    }
    Ok(())
}

/// Whether the image's `/ColorSpace` (directly, or by name through the
/// page's `/ColorSpace` resources) is `/Indexed` (§8.6.6.3).
fn is_indexed(view: &DocumentView<'_>, dict: &Dict, resources: &Dict) -> bool {
    let g = view.graph();
    let mut cs = dict.get(b"ColorSpace").map(|o| g.resolve(o));
    // One level of naming is all §8.6.3 allows for an image's space.
    if let Some(Object::Name(name)) = cs {
        let named = g
            .resolve(resources.get(b"ColorSpace").unwrap_or(&Object::Null))
            .as_dict()
            .and_then(|d| d.get(name.as_bytes()))
            .map(|o| g.resolve(o));
        if named.is_some() {
            cs = named;
        }
    }
    match cs {
        Some(Object::Name(n)) => matches!(n.as_bytes(), b"Indexed" | b"I"),
        Some(Object::Array(items)) => items
            .first()
            .map(|o| g.resolve(o))
            .and_then(|o| match o {
                Object::Name(n) => Some(matches!(n.as_bytes(), b"Indexed" | b"I")),
                _ => None,
            })
            .unwrap_or(false),
        _ => false,
    }
}
