//! Writing a page edit back to the one `/Contents` stream it changed.
//!
//! An edit splices the page's concatenated content (the array's streams
//! joined at token boundaries, ISO 32000-1 §7.8.2). When the bytes that
//! differ all fall inside one stream, writing that stream alone draws the same
//! page as folding everything into `/Contents[0]`, and leaves every other
//! stream -- including one another page also draws -- untouched.

use std::collections::BTreeSet;

use super::{Command, CommandKind, DecoupledContent, EditSession, ObjectWrite};
use crate::object::ObjId;
use crate::view::DocumentView;
use pdfcer_model::authoring::make_raw_stream;
use pdfcer_ocr::refold::single_part_change;

impl EditSession {
    /// The command writing `new_content` into the single stream it changed,
    /// or `None` when the change spans streams, lands in a stream another page
    /// draws (`shared`), in a stream listed twice, or in a pdfcer OCR layer (unless `kind` is a recognised-text edit),
    /// or when the page carries text decorations.
    pub(super) fn localized_text_edit_command(
        &mut self,
        kind: CommandKind,
        contents: &[ObjId],
        new_content: &[u8],
        shared: &BTreeSet<ObjId>,
        prior: &mut Vec<ObjectWrite>,
        disclosures: &mut Vec<String>,
    ) -> Option<(Command, Option<DecoupledContent>)> {
        // A recognised-text edit rewrites only the layer's own show operators,
        // so its stream stays one whole layer; any other edit landing in a
        // layer is refolded so the layer is re-separated from what it gained.
        let into_layer = matches!(kind, CommandKind::EditRecognisedText { .. });
        let (id, payload) =
            changed_stream(&self.view(), contents, new_content, shared, into_layer)?;
        disclosures.retain(|d| !d.starts_with("multi-stream page:"));
        let span = self.stage_bytes(&payload);
        let mut objects = vec![ObjectWrite {
            id,
            before: self.core.state.get(&id).cloned(),
            after: Some(make_raw_stream(span, payload.len())),
        }];
        objects.append(prior);
        let command = Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        };
        let report = DecoupledContent {
            content_object: id.num,
            emptied: 0,
        };
        Some((command, Some(report)))
    }
}

/// The one stream of `contents` that `folded` changes, with its new payload.
fn changed_stream(
    view: &DocumentView<'_>,
    contents: &[ObjId],
    folded: &[u8],
    shared: &BTreeSet<ObjId>,
    into_layer: bool,
) -> Option<(ObjId, Vec<u8>)> {
    // Decoration rules are recomputed only for a page whose whole content is
    // its first stream (`refresh_decorations`), so a decorated page folds.
    let tag = crate::text_edit::decoration::DECORATION_TAG;
    if contents.len() < 2 || folded.windows(tag.len()).any(|w| w == tag) {
        return None;
    }
    let parts = contents
        .iter()
        .map(|id| crate::ocr::refold::decoded(view, *id))
        .collect::<Option<Vec<_>>>()?;
    let (index, payload) = single_part_change(&parts, folded)?;
    let id = *contents.get(index)?;
    let listed_once = contents.iter().filter(|c| **c == id).count() == 1;
    let movable = listed_once
        && !shared.contains(&id)
        && (into_layer || !crate::ocr::marker::is_layer_stream(view, id));
    movable.then_some((id, payload))
}
