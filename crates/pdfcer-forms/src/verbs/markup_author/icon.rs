//! Staging the icon-style annotations (caret, sound, screen, file attachment,
//! image stamp, 3D poster): one annotation dictionary plus its appearance.

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::appearance_stage::{alloc_id, stage_look, wire, write_note_keys};
use super::{MarkupAuthorFault, MarkupAuthorOptions};
use crate::annot_author::AuthoredTextAnnot;

/// An authored icon annotation made ready to commit: its id, its dictionary
/// (appearance, `/P`, `/F`, opacity and note keys already written) and the
/// write of its appearance stream.
#[derive(Debug)]
pub struct StagedIcon {
    /// The annotation's allocated object id.
    pub annot_id: ObjId,
    /// The annotation dictionary; the caller adds verb-specific keys.
    pub annot: Dict,
    /// The writes creating the appearance: one stream, or two when the
    /// annotation is translucent and its look is drawn at `/CA`.
    pub ap_writes: Vec<ObjectWrite>,
}

/// Allocate ids for `authored` and its appearance stream, stage the stream and
/// wire `/AP`, `/P`, `/F`, `/CA` and the note keys of `options` onto the
/// dictionary. Nothing is committed; the caller appends the annotation to the
/// page's `/Annots` and commits.
///
/// # Errors
///
/// [`MarkupAuthorFault::Annot`] carrying `ObjectNumbersExhausted` when no
/// object number is left, or `ObjectCreationWouldExposeHiddenObjects` for
/// a translucent annotation in a file whose `/Size` hides objects.
pub fn stage_authored_icon(
    core: &mut SessionCore,
    authored: AuthoredTextAnnot,
    page_id: ObjId,
    options: &MarkupAuthorOptions<'_>,
) -> Result<StagedIcon, MarkupAuthorFault> {
    let ap_id = alloc_id(core)?;
    let annot_id = alloc_id(core)?;
    let mut annot = authored.annot;
    wire(&mut annot, ap_id, page_id, authored.flags);
    if let Some(alpha) = options.opacity {
        annot.insert(Name::from(b"CA"), Object::Real(alpha));
    }
    if let Some(note) = options.note {
        write_note_keys(&mut annot, note);
    }
    let mut ap_writes = Vec::new();
    let look = (authored.ap_dict, authored.ap_content.as_slice());
    stage_look(core, ap_id, look, &annot, &mut ap_writes)?;
    Ok(StagedIcon {
        annot_id,
        annot,
        ap_writes,
    })
}
