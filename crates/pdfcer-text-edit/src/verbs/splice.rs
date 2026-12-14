//! Writing an edited page (or form) content back as one undoable command.
//!
//! An edit splices the page's concatenated content (the `/Contents` array's
//! streams joined at token boundaries, ISO 32000-1 7.8.2). Where the changed
//! bytes land decides what is written: one stream alone, a decoupled copy when
//! another page draws the stream, an OCR-layer refold, or the first stream
//! with the rest emptied.

use std::collections::BTreeSet;

use pdfcer_model::authoring::make_raw_stream;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Page, PageTreeError};
use pdfcer_model::view::DocumentView;
use pdfcer_ocr::refold::{Refold, refold, restate, single_part_change};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use crate::decoration::DECORATION_TAG;
use crate::edit::SHARED_CONTENT_DISCLOSURE;

/// A refusal from building a splice command; one variant per
/// `pdfcer_core::edit::EditError` variant of the same name, with the same
/// message, because callers quote it (`CommitFailed`).
#[derive(Debug, Clone, thiserror::Error)]
pub enum SpliceError {
    /// The page tree could not be walked.
    #[error("the page tree could not be resolved: {0}")]
    PageTree(#[from] PageTreeError),
    /// No object number is left to allocate.
    #[error("the document has no unused object number left")]
    ObjectNumbersExhausted,
    /// The page object that must carry `/Contents` is not a dictionary.
    #[error("object {id} is not a dictionary, so /{key} cannot be set on it")]
    NotADictionary {
        /// The offending object.
        id: ObjId,
        /// The key the edit wanted to write.
        key: &'static str,
    },
}

/// Where a decoupled page-content edit actually wrote, so the verb's report
/// names that stream rather than the shared one it left alone.
#[derive(Debug, Clone, Copy)]
pub struct DecoupledContent {
    /// The content stream's object number.
    pub content_object: u32,
    /// How many other content streams were emptied.
    pub emptied: u64,
}

/// A splice command and, when the write did not land in the page's first
/// stream, where it did.
pub type Spliced = (Command, Option<DecoupledContent>);

/// Content streams of `page` that another page also lists.
pub fn content_streams_shared_with_other_pages(
    core: &SessionCore,
    page: &Page,
) -> Result<BTreeSet<ObjId>, SpliceError> {
    let mine: BTreeSet<ObjId> = page.contents.iter().copied().collect();
    let mut shared = BTreeSet::new();
    for other in page_tree::pages_in(core)?
        .iter()
        .filter(|p| p.id != page.id)
    {
        shared.extend(other.contents.iter().filter(|id| mine.contains(id)));
    }
    Ok(shared)
}

/// The command that rewrites `content_id` (a stream of `page`) to
/// `new_content`, plus the `prior` writes riding in the same command.
///
/// Before any fold, an edit whose changed bytes all lie inside one unshared
/// stream rewrites that stream alone. Every surgery empties each extra
/// content stream whose current payload is non-empty, so streams appended by
/// `add_text`, `add_image` and `paste_objects` do not accumulate; `before`
/// comes from the overlay, so undo restores it.
pub fn text_edit_command(
    core: &mut SessionCore,
    kind: CommandKind,
    content_id: ObjId,
    page: &Page,
    new_content: Vec<u8>,
    mut prior: Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Result<Spliced, SpliceError> {
    let is_page_stream = page.contents.first() == Some(&content_id);
    let shared = if is_page_stream {
        content_streams_shared_with_other_pages(core, page)?
    } else {
        BTreeSet::new()
    };
    if is_page_stream
        && let Some(local) = localized_text_edit_command(
            core,
            kind,
            &page.contents,
            &new_content,
            &shared,
            &mut prior,
            disclosures,
        )
    {
        return Ok(local);
    }
    if !shared.is_empty() {
        let decoupled = decoupled_text_edit_command(
            core,
            kind,
            content_id,
            page,
            &new_content,
            &shared,
            prior,
        )?;
        disclosures.push(SHARED_CONTENT_DISCLOSURE.to_owned());
        return Ok(decoupled);
    }
    if is_page_stream && let Some(r) = refold(&core.view(), &page.contents, &new_content) {
        return Ok(refolded_command(
            core,
            kind,
            content_id,
            r,
            prior,
            disclosures,
        ));
    }
    let content_before = core.state.get(&content_id).cloned();

    let len = new_content.len();
    let span = core.stage_bytes(&new_content);
    let mut objects = vec![ObjectWrite {
        id: content_id,
        before: content_before,
        after: Some(make_raw_stream(span, len)),
    }];
    objects.append(&mut prior);
    objects.extend(empty_folded_extras(core, page, content_id));

    Ok((
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
        None,
    ))
}

fn empty_folded_extras(core: &mut SessionCore, page: &Page, content_id: ObjId) -> Vec<ObjectWrite> {
    let mut extras = Vec::new();
    for id in page.contents.iter().skip(1) {
        if *id == content_id {
            continue;
        }
        let nonempty = matches!(core.value(*id), Some(Object::Stream(s)) if s.data_span.len > 0);
        if nonempty {
            let empty = core.stage_bytes(&[]);
            extras.push(ObjectWrite {
                id: *id,
                before: core.state.get(id).cloned(),
                after: Some(make_raw_stream(empty, 0)),
            });
        }
    }
    extras
}

fn decoupled_text_edit_command(
    core: &mut SessionCore,
    kind: CommandKind,
    content_id: ObjId,
    page: &Page,
    new_content: &[u8],
    shared: &BTreeSet<ObjId>,
    mut prior: Vec<ObjectWrite>,
) -> Result<Spliced, SpliceError> {
    let target = if shared.contains(&content_id) {
        ObjId::new(
            core.alloc_number()
                .ok_or(SpliceError::ObjectNumbersExhausted)?,
            0,
        )
    } else {
        content_id
    };
    let span = core.stage_bytes(new_content);
    let mut objects = vec![ObjectWrite {
        id: target,
        before: core.state.get(&target).cloned(),
        after: Some(make_raw_stream(span, new_content.len())),
    }];
    let mut emptied = 0u64;
    for id in page.contents.iter().collect::<BTreeSet<_>>() {
        if *id == target || shared.contains(id) {
            continue;
        }
        let nonempty = matches!(core.value(*id), Some(Object::Stream(s)) if s.data_span.len > 0);
        if nonempty {
            let empty = core.stage_bytes(&[]);
            objects.push(ObjectWrite {
                id: *id,
                before: core.state.get(id).cloned(),
                after: Some(make_raw_stream(empty, 0)),
            });
            emptied += 1;
        }
    }
    // The page dictionary may already be written by `prior` (a font bound
    // into its `/Resources`); that write is edited rather than duplicated.
    let page_write = match prior.iter().position(|w| w.id == page.id) {
        Some(i) => prior.remove(i),
        None => ObjectWrite {
            id: page.id,
            before: core.state.get(&page.id).cloned(),
            after: core.value(page.id).cloned(),
        },
    };
    let Some(Object::Dict(mut dict)) = page_write.after else {
        return Err(SpliceError::NotADictionary {
            id: page.id,
            key: "Contents",
        });
    };
    dict.insert(Name::from(b"Contents"), Object::Reference(target));
    objects.push(ObjectWrite {
        id: page.id,
        before: page_write.before,
        after: Some(Object::Dict(dict)),
    });
    objects.append(&mut prior);
    Ok((
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
        Some(DecoupledContent {
            content_object: target.num,
            emptied,
        }),
    ))
}

/// The command for a page whose fold keeps its pdfcer OCR layers as their
/// own `/Contents` streams.
fn refolded_command(
    core: &mut SessionCore,
    kind: CommandKind,
    content_id: ObjId,
    r: Refold,
    mut prior: Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Spliced {
    restate(disclosures, &r);
    let mut objects = Vec::with_capacity(r.others.len() + 1 + prior.len());
    for (id, payload) in std::iter::once((content_id, r.first)).chain(r.others) {
        let span = core.stage_bytes(&payload);
        objects.push(ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(make_raw_stream(span, payload.len())),
        });
    }
    objects.append(&mut prior);
    let command = Command {
        kind,
        objects,
        removals: Vec::new(),
        trailer: None,
    };
    let report = DecoupledContent {
        content_object: content_id.num,
        emptied: r.emptied,
    };
    (command, Some(report))
}

/// Write back to the one `/Contents` stream the edit changed, when the bytes
/// that differ all fall inside it. `None` when the change spans streams, lands
/// in a stream another page draws (`shared`), in a stream listed twice, or in
/// a pdfcer OCR layer (unless `kind` is a recognised-text edit), or when the
/// page carries text decorations.
fn localized_text_edit_command(
    core: &mut SessionCore,
    kind: CommandKind,
    contents: &[ObjId],
    new_content: &[u8],
    shared: &BTreeSet<ObjId>,
    prior: &mut Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Option<Spliced> {
    // A recognised-text edit rewrites only the layer's own show operators, so
    // its stream stays one whole layer; any other edit landing in a layer is
    // refolded so the layer is re-separated from what it gained.
    let into_layer = matches!(kind, CommandKind::EditRecognisedText { .. });
    let (id, payload) = changed_stream(&core.view(), contents, new_content, shared, into_layer)?;
    disclosures.retain(|d| !d.starts_with("multi-stream page:"));
    let span = core.stage_bytes(&payload);
    let mut objects = vec![ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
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

fn changed_stream(
    view: &DocumentView<'_>,
    contents: &[ObjId],
    folded: &[u8],
    shared: &BTreeSet<ObjId>,
    into_layer: bool,
) -> Option<(ObjId, Vec<u8>)> {
    // Decoration rules are recomputed only for a page whose whole content is
    // its first stream (`refresh_decorations`), so a decorated page folds.
    let tag = DECORATION_TAG;
    if contents.len() < 2 || folded.windows(tag.len()).any(|w| w == tag) {
        return None;
    }
    let parts = contents
        .iter()
        .map(|id| pdfcer_ocr::refold::decoded(view, *id))
        .collect::<Option<Vec<_>>>()?;
    let (index, payload) = single_part_change(&parts, folded)?;
    let id = *contents.get(index)?;
    let listed_once = contents.iter().filter(|c| **c == id).count() == 1;
    let movable = listed_once
        && !shared.contains(&id)
        && (into_layer || !pdfcer_ocr::marker::is_layer_stream(view, id));
    movable.then_some((id, payload))
}

/// The next object number, or [`SpliceError::ObjectNumbersExhausted`].
pub fn alloc_number(core: &mut SessionCore) -> Result<u32, SpliceError> {
    core.alloc_number()
        .ok_or(SpliceError::ObjectNumbersExhausted)
}

/// A form XObject stream as one command: `form_dict` with `new_content`.
pub fn form_edit_command(
    core: &mut SessionCore,
    kind: CommandKind,
    form_id: ObjId,
    form_dict: &Dict,
    new_content: Vec<u8>,
) -> Command {
    use crate::edit::make_form_stream;
    let before = core.state.get(&form_id).cloned();
    let len = new_content.len();
    let span = core.stage_bytes(&new_content);
    Command {
        kind,
        objects: vec![ObjectWrite {
            id: form_id,
            before,
            after: Some(make_form_stream(form_dict, span, len)),
        }],
        removals: Vec::new(),
        trailer: None,
    }
}
