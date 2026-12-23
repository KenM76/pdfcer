//! Marking what an add verb just wrote: an optional-content layer
//! (§8.11.3.2) and a hand-signature tag (§14.6, [`pdfcer_vector::hand_sig`]), one
//! mechanism for both.
//!
//! The add verbs append their content as new, unfiltered, self-contained
//! streams, so marking wraps each new stream whole and no pre-existing byte
//! is touched. The overlay save/restore pair a verb may add around the
//! page's original content is not the verb's output and is never wrapped.

use pdfcer_model::object::{Name, ObjId, Object, Stream};
use pdfcer_model::page_tree;
use pdfcer_model::view::StreamSource;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::checkpoint::{self, Checkpoint};
use pdfcer_session::fold;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::session::SessionCore;
use pdfcer_vector::hand_sig::{self, HandSignatureError};
use pdfcer_vector::verbs::ObjectEditError;

/// What an add verb's output is wrapped in. Empty means unmarked.
#[derive(Debug, Clone, Copy, Default)]
pub struct ContentMarks<'a> {
    /// The optional-content group the output goes on.
    pub layer: Option<ObjId>,
    /// The signature field the output is the hand signature for.
    pub hand_signature: Option<&'a str>,
    /// The `/Engine` of the pdfcer OCR layer the output joins.
    pub ocr_layer: Option<&'a str>,
}

impl ContentMarks<'_> {
    /// Whether nothing is to be marked.
    pub const fn is_empty(&self) -> bool {
        self.layer.is_none() && self.hand_signature.is_none() && self.ocr_layer.is_none()
    }
}

/// What a page held before an add verb ran, so its additions can be found.
#[derive(Debug, Clone)]
pub struct AddedContentSnapshot {
    contents: Vec<ObjId>,
    annots: Vec<ObjId>,
    history: Checkpoint,
}

/// Refuse marks that cannot be honoured, then record what page
/// `page_index` holds before an add verb runs.
pub fn added_content_snapshot<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    marks: ContentMarks<'_>,
) -> Result<AddedContentSnapshot, ObjectEditError> {
    if let Some(layer) = marks.layer
        && !pdfcer_annot::verbs::is_registered_layer(host.core(), layer)
    {
        return Err(ObjectEditError::LayerNotFound { id: layer });
    }
    if let Some(field) = marks.hand_signature {
        hand_sig::validate_field_name(field)?;
    }
    let pages = page_tree::pages_in(host.core())?;
    let (contents, annots) = pages.get(page_index).map_or_else(Default::default, |page| {
        (page.contents.clone(), page_annot_refs(host.core(), page.id))
    });
    Ok(AddedContentSnapshot {
        contents,
        annots,
        history: checkpoint::checkpoint(host.core()),
    })
}

/// The indirect annotations in page `page_id`'s `/Annots`.
fn page_annot_refs(core: &SessionCore, page_id: ObjId) -> Vec<ObjId> {
    let annots = core
        .value(page_id)
        .and_then(Object::as_dict)
        .and_then(|d| core.deref(d.get(b"Annots")));
    match annots {
        Some(Object::Array(items)) => items.iter().filter_map(Object::as_reference).collect(),
        _ => Vec::new(),
    }
}

/// Wrap what an add verb just added to page `page_index` in `marks`,
/// relative to `before`.
///
/// Every new content stream is wrapped whole: the layer's
/// `/OC /name BDC … EMC` outermost, the hand-signature sequence inside
/// it. Every new `/Annots` entry gets the layer's `/OC` (§12.5.2 Table
/// 164); a hand signature marks content only. All of it, with any new
/// `/Properties` binding, is folded with the add's own undo entries into
/// one. On a failure the add is undone, so the verb lands marked or not
/// at all.
pub fn mark_added_content<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    before: &AddedContentSnapshot,
    marks: ContentMarks<'_>,
) -> Result<(), ObjectEditError> {
    let result = wrap_added_content(host, page_index, before, marks);
    if result.is_err() {
        checkpoint::abandon(host, before.history.clone());
    }
    result
}

fn wrap_added_content<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    before: &AddedContentSnapshot,
    marks: ContentMarks<'_>,
) -> Result<(), ObjectEditError> {
    let added = checkpoint::pushed_since(host.core(), &before.history);
    // The gesture is labelled by its first command: a paste's own entry,
    // not the last annotation it placed.
    let first = host.core().undo.len() - added;
    let Some(kind) = host
        .core()
        .undo
        .get(first)
        .filter(|_| added > 0)
        .map(|c| c.kind)
    else {
        return Ok(());
    };
    let pages = page_tree::pages_in(host.core())?;
    let count = pages.len();
    let page = pages
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .clone();
    let binding = marks.layer.map(|layer| {
        (
            layer,
            pdfcer_vector::verbs::layer::layer_property_binding(host.core(), &page, layer),
        )
    });
    let (open, close) = sequence_brackets(binding.as_ref().map(|(_, (n, _))| n), marks);
    let new_streams: Vec<ObjId> = page
        .contents
        .iter()
        .filter(|id| !before.contents.contains(id))
        .copied()
        .collect();
    let mut objects = wrap_streams(host, &new_streams, &open, &close)?;
    let wrapped_any = !objects.is_empty();
    if marks.hand_signature.is_some() && !wrapped_any {
        return Err(HandSignatureError::NothingToMark.into());
    }
    if let Some(layer) = marks.layer {
        objects.extend(layer_new_annotations(host.core(), page.id, before, layer));
    }
    if objects.is_empty() {
        return Ok(());
    }
    if let Some((layer, (name, true))) = &binding
        && wrapped_any
    {
        objects.extend(pdfcer_vector::verbs::layer::layer_binding_writes(
            host.core(),
            page.id,
            name,
            *layer,
        ));
    }
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    fold::coalesce(host, added + 1, kind);
    Ok(())
}

/// The writes wrapping each of `ids` whole in `open … close`, skipping
/// the overlay save/restore pair.
fn wrap_streams<H: SessionHost + ?Sized>(
    host: &mut H,
    ids: &[ObjId],
    open: &[u8],
    close: &[u8],
) -> Result<Vec<ObjectWrite>, ObjectEditError> {
    let mut objects = Vec::new();
    for &id in ids {
        let Some(Object::Stream(stream)) = host.core().value(id).cloned() else {
            continue;
        };
        let data = StreamSource::Split {
            base: host.core().base.bytes(),
            staged: &host.core().staging,
        }
        .slice(stream.data_span)
        .map(<[u8]>::to_vec);
        let (None, Some(data)) = (stream.dict.get(b"Filter"), data) else {
            return Err(ObjectEditError::LayerContentNotRewritable {
                stream: id,
                reason: "the added content stream is filtered or unreadable",
            });
        };
        if data == page_tree::WRAP_SAVE || data == page_tree::WRAP_RESTORE {
            continue;
        }
        let mut wrapped = open.to_vec();
        wrapped.extend_from_slice(&data);
        wrapped.extend_from_slice(close);
        let mut dict = stream.dict.clone();
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(wrapped.len()).unwrap_or(i64::MAX)),
        );
        let data_span = host.core_mut().stage_bytes(&wrapped);
        objects.push(ObjectWrite {
            id,
            before: Some(Object::Stream(stream)),
            after: Some(Object::Stream(Stream { dict, data_span })),
        });
    }
    Ok(objects)
}

/// The writes putting every annotation added since `before` on `layer`.
fn layer_new_annotations(
    core: &SessionCore,
    page_id: ObjId,
    before: &AddedContentSnapshot,
    layer: ObjId,
) -> Vec<ObjectWrite> {
    page_annot_refs(core, page_id)
        .into_iter()
        .filter(|id| !before.annots.contains(id))
        .filter_map(|id| {
            let Some(Object::Dict(annot)) = core.value(id).cloned() else {
                return None;
            };
            let mut updated = annot.clone();
            updated.insert(Name::from(b"OC"), Object::Reference(layer));
            Some(ObjectWrite {
                id,
                before: Some(Object::Dict(annot)),
                after: Some(Object::Dict(updated)),
            })
        })
        .collect()
}

/// The bytes opening and closing `marks` around one stream: a pdfcer OCR
/// marker outermost (it must open the stream, [`pdfcer_ocr::marker`]), then
/// the layer's section, bound to the page's `/Properties` name `layer_name`.
fn sequence_brackets(layer_name: Option<&Name>, marks: ContentMarks<'_>) -> (Vec<u8>, Vec<u8>) {
    let mut open = Vec::new();
    let mut close = b"\n".to_vec();
    if let Some(engine) = marks.ocr_layer {
        pdfcer_ocr::marker::open_marker(&mut open, Some(engine), false);
    }
    if let Some(name) = layer_name {
        open.extend_from_slice(b"/OC ");
        pdfcer_model::writer::serialize::write_object(
            &mut open,
            &Object::Name(name.clone()),
            ObjId::new(0, 0),
            &[],
            &pdfcer_model::writer::IdentityEncoder,
        );
        open.extend_from_slice(b" BDC\n");
    }
    if let Some(field) = marks.hand_signature {
        open.extend_from_slice(&hand_sig::open_sequence(field));
        close.extend_from_slice(b"EMC\n");
    }
    if layer_name.is_some() {
        close.extend_from_slice(b"EMC\n");
    }
    if marks.ocr_layer.is_some() {
        close.extend_from_slice(b"EMC\n");
    }
    (open, close)
}
