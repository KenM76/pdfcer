//! Replacing a 3D annotation's poster (`ThreeDMut::set_3d_poster`).

use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_forms::verbs::FormEditError;
use pdfcer_forms::verbs::markup_author::MarkupAuthorFault;
use pdfcer_vector::markup_options::MarkupOptionsError;
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::{ThreeDEditError, three_d_annot};
use crate::ThreeDPosterOutcome;

/// What a host staged for a poster: the image XObject's id and the
/// appearance form's dictionary (resources included, no `/Length`) and
/// content that draw it fitted inside a rectangle.
pub struct FittedPoster {
    /// The staged image XObject.
    pub image_id: ObjId,
    /// The appearance form's dictionary.
    pub ap_dict: Dict,
    /// The appearance form's content.
    pub ap_content: Vec<u8>,
}

/// The session pieces a poster needs that are not 3D: image staging and the
/// placeholder frame live with the annotation author in the host.
pub trait ThreeDHost: SessionHost {
    /// The host's refusal type; the 3D refusals convert into it.
    type Error: From<ThreeDEditError>
        + From<MarkupOptionsError>
        + From<MarkupAuthorFault>
        + From<FormEditError>;

    /// Stage `image` (and its soft mask) into `objects` and build the
    /// appearance that draws it fitted inside `rect`, preserving its aspect
    /// ratio and EXIF orientation.
    ///
    /// # Errors
    ///
    /// When an object number cannot be allocated.
    fn fitted_poster(
        &mut self,
        rect: Rect,
        image: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<FittedPoster, Self::Error>;

    /// Run the add verb `add`, then put what it added to page `page_index`
    /// on `layer` when there is one, as one undo entry labelled as the add.
    ///
    /// # Errors
    ///
    /// `add`'s own, or the host's refusal to mark the page.
    fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, Self::Error>,
    ) -> Result<T, Self::Error>;
}

/// Workspace-internal body of `ThreeDMut::set_3d_poster`.
///
/// # Errors
///
/// As that verb.
pub fn set_3d_poster<H: ThreeDHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    annot_id: ObjId,
    image: &ImportedImage,
) -> Result<ThreeDPosterOutcome, H::Error> {
    let (target, dict) = three_d_annot(host.core(), page_index, annot_id)?;
    let rect = target.rect.ok_or_else(|| {
        ThreeDEditError::from(AnnotEditError::AnnotationRectMissing {
            subtype: "3D".to_owned(),
        })
    })?;
    let mut objects = Vec::new();
    let fitted = host.fitted_poster(rect, image, &mut objects)?;
    let core = host.core_mut();
    let appearance_id = ObjId::new(
        core.alloc_number()
            .ok_or_else(|| ThreeDEditError::from(AnnotEditError::ObjectNumbersExhausted))?,
        0,
    );
    let mut ap_dict = fitted.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(fitted.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let data_span = core.stage_bytes(&fitted.ap_content);
    objects.push(ObjectWrite {
        id: appearance_id,
        before: None,
        after: Some(Object::Stream(Stream {
            dict: ap_dict,
            data_span,
        })),
    });
    let mut ap = match dict.get(b"AP").map(|o| core.resolve(o)) {
        Some(Object::Dict(existing)) => existing.clone(),
        _ => Dict::new(),
    };
    ap.insert(Name::from(b"N"), Object::Reference(appearance_id));
    let mut annot = dict;
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    objects.push(ObjectWrite {
        id: annot_id,
        before: core.state.get(&annot_id).cloned(),
        after: Some(Object::Dict(annot)),
    });
    apply::commit(
        host,
        Command {
            kind: CommandKind::SetThreeDPoster,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(ThreeDPosterOutcome::new(
        annot_id,
        appearance_id,
        fitted.image_id,
    ))
}
