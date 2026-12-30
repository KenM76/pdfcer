//! Embedding a 3D model as a `/3D` annotation (`ThreeDMut::add_3d_annotation`).

use pdfcer_annot::verbs::{annotation_author_target, annots_append};
use pdfcer_forms::annot_author::{self, AuthoredTextAnnot};
use pdfcer_forms::verbs::FormEditError;
use pdfcer_forms::verbs::markup_author::stage_authored_icon;
use pdfcer_forms::verbs::widget_icon::{poster_content, stage_image_xobject};
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::{AnnotKind, CommandKind};
use pdfcer_session::session::SessionCore;
use pdfcer_vector::markup_options::MarkupOptions;

use super::{ThreeDEditError, ThreeDHost, stage_three_d_stream};
use crate::{ThreeDEmbedOutcome, ThreeDPoster, ThreeDSpec, default_poster};

/// Workspace-internal body of `ThreeDMut::add_3d_annotation`.
///
/// Validates `options` and `spec` before any guard that costs work, then
/// stages the annotation, its appearance and its 3D stream as one undo entry,
/// on `options.layer` when there is one (the host's
/// [`ThreeDHost::on_layer_if`]).
///
/// # Errors
///
/// As that verb.
pub fn add_3d_annotation<H: ThreeDHost>(
    host: &mut H,
    page_index: usize,
    spec: &ThreeDSpec,
    options: &MarkupOptions,
) -> Result<ThreeDEmbedOutcome, H::Error> {
    options.validate()?;
    spec.validate().map_err(ThreeDEditError::ThreeD)?;
    let document_version = host.core().base.version();
    host.on_layer_if(page_index, options.layer, |h| {
        let (slots, page_id) =
            annotation_author_target(h.core(), page_index).map_err(ThreeDEditError::Annot)?;
        let mut objects = Vec::new();
        let mut authored = annot_author::three_d_placeholder(spec.rect, spec.color);
        let (poster_image_id, poster) = stage_embed_poster(h, spec, &mut authored, &mut objects)?;
        let staged = stage_authored_icon(
            h.core_mut(),
            authored,
            page_id,
            &options.as_author_options(),
        )?;
        let (annot_id, mut annot, ap_writes) = (staged.annot_id, staged.annot, staged.ap_writes);
        let (stream_id, stream_write) = stage_three_d_stream(h.core_mut(), spec)?;
        annot.insert(Name::from(b"3DD"), Object::Reference(stream_id));
        let mut activation = Dict::new();
        activation.insert(
            Name::from(b"A"),
            Object::Name(Name::from(spec.activation.name())),
        );
        annot.insert(Name::from(b"3DA"), Object::Dict(activation));
        objects.extend(ap_writes);
        objects.push(ObjectWrite {
            id: annot_id,
            before: None,
            after: Some(Object::Dict(annot)),
        });
        objects.push(stream_write);
        objects.append(
            &mut annots_append(h.core_mut(), page_id, &[annot_id], &slots)
                .map_err(ThreeDEditError::Annot)?,
        );
        apply::commit(
            h,
            Command {
                kind: CommandKind::AddAnnotation {
                    kind: AnnotKind::ThreeD,
                },
                objects,
                removals: Vec::new(),
                trailer: None,
            },
        );
        Ok(ThreeDEmbedOutcome::new(
            annot_id,
            stream_id,
            poster_image_id,
            poster,
            spec.required_version(),
            document_version,
        ))
    })
}

/// Draw `spec`'s poster into `authored`: the supplied image, else the
/// rendered default view, else the placeholder (whose colour goes in `/C`
/// for a later resize to redraw it).
fn stage_embed_poster<H: ThreeDHost>(
    host: &mut H,
    spec: &ThreeDSpec,
    authored: &mut AuthoredTextAnnot,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(Option<ObjId>, ThreeDPoster), H::Error> {
    if let Some(img) = &spec.poster {
        let id = attach_fitted_image(host.core_mut(), authored, img, objects)?;
        return Ok((Some(id), ThreeDPoster::Supplied));
    }
    match default_poster(spec) {
        Ok((img, rendered)) => {
            let id = attach_fitted_image(host.core_mut(), authored, &img, objects)?;
            Ok((Some(id), ThreeDPoster::Rendered(rendered)))
        }
        Err(reason) => {
            authored
                .annot
                .insert(Name::from(b"C"), spec.color.to_array());
            Ok((None, ThreeDPoster::Placeholder(reason)))
        }
    }
}

/// Stage `img` as an image XObject and make `authored`'s appearance draw it
/// as `/Poster`, fitted inside `authored.rect`. Returns the image id.
///
/// # Errors
///
/// When an object number cannot be allocated.
pub fn attach_fitted_image(
    core: &mut SessionCore,
    authored: &mut AuthoredTextAnnot,
    img: &ImportedImage,
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, FormEditError> {
    let (image_id, _) = stage_image_xobject(core, img, objects)?;
    authored.ap_content = poster_content((img.width, img.height), img.orientation, authored.rect);
    let mut xobjects = Dict::new();
    xobjects.insert(Name::from(b"Poster"), Object::Reference(image_id));
    let mut resources = Dict::new();
    resources.insert(Name::from(b"XObject"), Object::Dict(xobjects));
    authored
        .ap_dict
        .insert(Name::from(b"Resources"), Object::Dict(resources));
    Ok(image_id)
}
