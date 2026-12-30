//! Authoring a `/FileAttachment` annotation that carries its file.

use pdfcer_forms::annot_author::{self, FileAttachmentSpec};
use pdfcer_forms::verbs::markup_author::{
    MarkupAuthorFault, MarkupAuthorOptions, stage_authored_icon,
};
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_session::apply::{SessionHost, commit};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::{AnnotKind, CommandKind};

use crate::embed::embedded_file_objects;

/// Author a `/FileAttachment` annotation on `page_index` with its embedded
/// file and file specification, as one undo entry; returns the annotation id.
///
/// The note's `/M` doubles as the file's date so the two never disagree. The
/// caller has validated `options` and wraps the call in any layer marking.
///
/// # Errors
///
/// Any [`MarkupAuthorFault`] the page target, object allocation or the
/// `/Annots` patch raise; refusals all fire before anything is committed.
pub fn add_file_attachment_annotation<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    spec: &FileAttachmentSpec,
    options: &MarkupAuthorOptions<'_>,
) -> Result<ObjId, MarkupAuthorFault> {
    let core = host.core_mut();
    let (slots, page_id) = pdfcer_annot::verbs::annotation_author_target(core, page_index)?;
    let staged = stage_authored_icon(core, annot_author::file_attachment(spec), page_id, options)?;
    let (annot_id, mut annot) = (staged.annot_id, staged.annot);
    let file_id = alloc(core)?;
    let spec_id = alloc(core)?;
    let note = options.note;
    let meta = (
        note.map(|n| n.text.as_str()),
        note.and_then(|n| n.modified.as_deref()),
    );
    let (file_stream, filespec) =
        embedded_file_objects(core, &spec.file_name, &spec.bytes, meta, file_id);
    annot.insert(Name::from(b"FS"), Object::Reference(spec_id));

    let mut objects = staged.ap_writes;
    objects.extend([
        written(annot_id, Object::Dict(annot)),
        written(file_id, file_stream),
        written(spec_id, Object::Dict(filespec)),
    ]);
    objects.append(&mut pdfcer_annot::verbs::annots_append(
        core,
        page_id,
        &[annot_id],
        &slots,
    )?);
    commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: AnnotKind::FileAttachment,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(annot_id)
}

fn alloc(core: &mut pdfcer_session::session::SessionCore) -> Result<ObjId, MarkupAuthorFault> {
    let number = core
        .alloc_number()
        .ok_or(pdfcer_annot::verbs::AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

fn written(id: ObjId, after: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: None,
        after: Some(after),
    }
}
