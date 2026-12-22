//! Authoring a geometric or text-markup annotation.

use pdfcer_annot::annot::AnnotFlags;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_session::apply::commit;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::appearance_stage::{alloc_id, gate, page_target, stage_stream, wire, write_note_keys};
use super::{MarkupAuthorFault, MarkupAuthorHost, MarkupAuthorOptions, validate_geometry};
use crate::annot_author::spec_kind::annot_kind_of;
use crate::annot_author::{AppearanceOptions, MarkupSpec, build_appearance_opts};
use pdfcer_annot::verbs::annots_append;

/// Author one markup annotation on `page_index` and commit it as one undo
/// entry, returning its id.
///
/// Guards run in this order, so the first to fail is the one reported:
/// encryption, certification, geometry, page range, hidden objects.
///
/// # Errors
///
/// Any [`MarkupAuthorFault`] the guards or the `/Annots` patch raise.
pub fn add_markup<H: MarkupAuthorHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    spec: &MarkupSpec,
    options: &MarkupAuthorOptions<'_>,
) -> Result<ObjId, MarkupAuthorFault> {
    gate(host.core())?;
    validate_geometry(spec)?;
    let (slots, page_id) = page_target(host.core(), page_index)?;

    let order = host.quad_point_order();
    let authored = build_appearance_opts(
        spec,
        &AppearanceOptions::new(order, options.dash.cloned(), options.highlighter),
    );

    let core = host.core_mut();
    let ap_id = alloc_id(core)?;
    let annot_id = alloc_id(core)?;
    let ap_stream = stage_stream(core, authored.ap_dict, &authored.ap_content);

    let mut annot = authored.annot;
    wire(&mut annot, ap_id, page_id, AnnotFlags::PRINT);
    if let Some(alpha) = options.opacity {
        annot.insert(Name::from(b"CA"), Object::Real(alpha));
    }
    if let Some(note) = options.note {
        write_note_keys(&mut annot, note);
    }

    let mut objects = vec![
        ObjectWrite {
            id: ap_id,
            before: None,
            after: Some(ap_stream),
        },
        ObjectWrite {
            id: annot_id,
            before: None,
            after: Some(Object::Dict(annot)),
        },
    ];
    objects.append(&mut annots_append(core, page_id, &[annot_id], &slots)?);
    commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: annot_kind_of(spec),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(annot_id)
}
