//! Replace a placed image's pixels in place (pdfcer-gui request G156): the
//! verb body over an [`ImageReplaceHost`] session.

use pdfcer_import::image_author::{ImageAuthorDisclosures, ImageFit, NewImage};
use pdfcer_import::image_import::ImportedImage;
use pdfcer_import::verbs::image_add::{ImageAddHost, image_disclosures};
use pdfcer_import::verbs::place::PlaceFault;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;
use pdfcer_model::span::ByteSpan;
use pdfcer_model::writer::content::emit_number;
use pdfcer_session::history::ObjectWrite;
use pdfcer_vector::{ImageObject, Matrix};

/// What [`replace_image`] did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageReplaceOutcome {
    /// The new image XObject.
    pub image_id: ObjId,
    /// Its `/SMask` image, when the source had an alpha channel.
    pub soft_mask_id: Option<ObjId>,
    /// The `/XObject` resource name the page's content now invokes.
    pub resource_name: Vec<u8>,
    /// The image XObject no longer drawn at this place, or `None` when the
    /// replaced image was inline (§8.9.7). It stays in the file: other
    /// placements may draw it, and an incremental save keeps its bytes.
    pub replaced: Option<ObjId>,
    /// The same facts `EditSession::add_image` reports. The rectangle
    /// they are measured against is the replaced image's own extent, so
    /// `letterboxed` means the new image does not fill the old one's area.
    pub disclosures: ImageAuthorDisclosures,
}

/// What [`replace_image`] needs beyond [`ImageAddHost`].
pub trait ImageReplaceHost: ImageAddHost {
    /// The image placement `object_index` on `page_index`, after the gates
    /// every image edit shares: encryption, certification and hidden
    /// objects. Paths, text and form XObjects are refused.
    ///
    /// # Errors
    ///
    /// The session's refusals; an object that is not a placed image.
    fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, Self::Error>;

    /// Replace the placement at `span` (a `Do`, or a whole inline image) by
    /// `invocation(name)`, where `name` is a fresh `/XObject` resource name
    /// bound to `image_id` on the page. `prior` holds the writes that created
    /// the image. One `CommandKind::ReplaceImage` undo entry; returns `name`.
    ///
    /// # Errors
    ///
    /// The session's content-edit refusals.
    fn repoint_replacement(
        &mut self,
        page_index: usize,
        span: ByteSpan,
        image_id: ObjId,
        prior: Vec<ObjectWrite>,
        invocation: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error>;
}

/// Replace the pixels of image `object_index` on `page_index` with `image`,
/// fitted to the old image's unit square (ISO 32000-1 §8.9.4) by `fit`.
///
/// # Errors
///
/// The host's refusals; a degenerate old extent as
/// [`PlaceFault::RectDegenerate`].
pub fn replace_image<H: ImageReplaceHost>(
    host: &mut H,
    page_index: usize,
    object_index: usize,
    image: &ImportedImage,
    fit: ImageFit,
) -> Result<ImageReplaceOutcome, H::Error> {
    let target = host.editable_placed_image(page_index, object_index)?;
    let extent = extent(target.ctm);
    if !(extent.urx > 0.0 && extent.ury > 0.0) {
        return Err(PlaceFault::RectDegenerate {
            w: extent.urx,
            h: extent.ury,
        }
        .into());
    }
    let mut spec = NewImage::new(page_index, extent, image);
    spec.fit = fit;
    commit_replace_image(host, &spec, target.bytes, target.xobject)
}

fn commit_replace_image<H: ImageReplaceHost>(
    host: &mut H,
    spec: &NewImage<'_>,
    span: ByteSpan,
    replaced: Option<ObjId>,
) -> Result<ImageReplaceOutcome, H::Error> {
    let mut prior = Vec::new();
    let (image_id, soft_mask_id) = host.stage_image_xobject(spec.image, &mut prior)?;
    let placed = spec.placed_rect();
    let name = host.repoint_replacement(spec.page_index, span, image_id, prior, |name| {
        invocation(spec, &placed, name)
    })?;
    Ok(ImageReplaceOutcome {
        image_id,
        soft_mask_id,
        resource_name: name,
        replaced,
        disclosures: image_disclosures(host, spec, &placed, soft_mask_id.is_some()),
    })
}

/// The old image's extent on the page as a rectangle at the origin: the
/// lengths of the CTM's two unit-square edges.
fn extent(ctm: Matrix) -> Rect {
    Rect {
        llx: 0.0,
        lly: 0.0,
        urx: ctm.a.hypot(ctm.b),
        ury: ctm.c.hypot(ctm.d),
    }
}

/// `/Name Do`, preceded by `q … cm` and followed by `Q` when the new image
/// does not exactly fill the unit square or is EXIF-oriented. `placed` is
/// inside `spec.rect`, which is [`extent`]; dividing by the extent maps it
/// back into the unit square.
fn invocation(spec: &NewImage<'_>, placed: &Rect, name: &[u8]) -> Vec<u8> {
    let (w, h) = (spec.rect.urx, spec.rect.ury);
    let (sx, sy) = ((placed.urx - placed.llx) / w, (placed.ury - placed.lly) / h);
    let (tx, ty) = (placed.llx / w, placed.lly / h);
    let [oa, ob, oc, od, oe, of] = spec.image.orientation.unit_square_matrix();
    let m = [
        oa * sx,
        ob * sy,
        oc * sx,
        od * sy,
        oe * sx + tx,
        of * sy + ty,
    ];
    let mut out = Vec::new();
    let identity = m == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    if !identity {
        out.extend_from_slice(b"q ");
        for v in m {
            emit_number(&mut out, v);
            out.push(b' ');
        }
        out.extend_from_slice(b"cm ");
    }
    out.push(b'/');
    // `free_name_in` names are regular-character ASCII (§7.3.5).
    out.extend_from_slice(name);
    out.extend_from_slice(b" Do");
    if !identity {
        out.extend_from_slice(b" Q");
    }
    out
}
