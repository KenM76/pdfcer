//! Steps the add verbs share: the gates, object numbers, the staged
//! appearance stream, and the keys every authored annotation carries.

use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::MarkupAuthorFault;

/// The encryption and certification gates every authoring verb applies first.
pub(super) fn gate(core: &SessionCore) -> Result<(), MarkupAuthorFault> {
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    pdfcer_annot::verbs::check_certification_for_annotation(core)?;
    Ok(())
}

/// The page slots and the target page's id, refusing a page out of range or a
/// file whose `/Size` hides objects a new one would expose.
pub(super) fn page_target(
    core: &SessionCore,
    page_index: usize,
) -> Result<(Vec<PageSlot>, ObjId), MarkupAuthorFault> {
    let slots = page_tree::page_slots(core)?;
    let count = slots.len();
    let page_id = slots
        .get(page_index)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .id;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(
            AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed }.into(),
        );
    }
    Ok((slots, page_id))
}

/// The next object number as an id.
pub(super) fn alloc_id(core: &mut SessionCore) -> Result<ObjId, MarkupAuthorFault> {
    let number = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

/// Stage `content` and wrap it as a stream with a correct `/Length`.
pub(super) fn stage_stream(core: &mut SessionCore, mut dict: Dict, content: &[u8]) -> Object {
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
    );
    let data_span = core.stage_bytes(content);
    Object::Stream(Stream { dict, data_span })
}

/// Wire `/AP /N`, `/P` and `/F` onto a fresh annotation dictionary.
pub(super) fn wire(annot: &mut Dict, ap_id: ObjId, page_id: ObjId, flags: u32) {
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));
    annot.insert(Name::from(b"F"), Object::Integer(i64::from(flags)));
}

/// `/Contents`, `/T` and `/M` from a note; `/M` is written verbatim.
pub(super) fn write_note_keys(annot: &mut Dict, note: &MarkupNote) {
    annot.insert(
        Name::from(b"Contents"),
        Object::String(encode_text_string(&note.text)),
    );
    if let Some(author) = &note.author {
        annot.insert(Name::from(b"T"), Object::String(encode_text_string(author)));
    }
    if let Some(m) = &note.modified {
        annot.insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
    }
}
