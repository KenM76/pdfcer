//! Authoring of markup annotations and their notes and replies, over a
//! [`MarkupAuthorHost`]: geometric markup, text markup, `/FreeText`, sticky
//! notes and stamps, `/Contents` + `/T` + `/M` notes, and `/IRT` replies.
//!
//! Workspace-internal: `pdfcer_core::edit::EditSession` forwards its markup
//! authoring methods here and maps [`MarkupAuthorFault`] onto its own error
//! variant for variant. Every verb runs one commit, so one call is one undo
//! entry.

mod add_markup;
mod appearance_stage;
mod fault;
mod geometry;
mod icon;
mod note;
mod note_guards;
mod options;
mod outcome;
mod reply;
mod text_annot;

pub use add_markup::add_markup;
pub use fault::MarkupAuthorFault;
pub use geometry::validate_geometry;
pub use icon::{StagedIcon, stage_authored_icon};
pub use note::{read_text_string_entry, write_markup_note};
pub use options::MarkupAuthorOptions;
pub use outcome::{MarkupNoteChange, ReplyAdded, TextAnnotOutcome};
pub use reply::add_reply_with;
pub use text_annot::add_text_annotation;

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::apply::SessionHost;

/// A `/FreeText` appearance re-baked from new `/Contents`, staged but not
/// committed.
#[derive(Debug, Clone)]
pub struct FreeTextRebake {
    /// The annotation dictionary with the regenerated geometry keys.
    pub updated: Dict,
    /// The `/AP` `/N` stream's object id, existing or new.
    pub ap_id: ObjId,
    /// The stream object, its bytes already staged.
    pub ap_stream: Object,
}

/// What the markup authoring verbs need from the session beyond
/// [`SessionHost`].
pub trait MarkupAuthorHost: SessionHost {
    /// The operator's quad-point corner order for text markup.
    fn quad_point_order(&self) -> QuadPointOrder;

    /// Whether `dict` (annotation `annot_id`) is a ce dimension, by its `/IT`
    /// intent or its dimension sidecar entry.
    fn is_ce_dimension(&self, annot_id: ObjId, dict: &Dict) -> bool;

    /// Whether a note edit on `target` belongs to the dimension verbs: the
    /// annotation is a ce dimension's own and is not a staged redaction mark.
    fn belongs_to_dimension_verb(&self, annot_id: ObjId, target: &Annotation) -> bool;

    /// Re-bake a `/FreeText`'s appearance from `new_text` when the one on
    /// disk is pdfcer's own; `None` when it is foreign or cannot be laid out.
    /// `before` is the dictionary as stored, `after` the one being written.
    fn rebake_free_text(
        &mut self,
        annot_id: ObjId,
        before: &Dict,
        after: &Dict,
        new_text: &str,
    ) -> Option<FreeTextRebake>;
}
