//! Setting or clearing a markup annotation's `/Contents` + `/T` + `/M` note.

use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_fonts::textstring::{decode_text_string, encode_text_string};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::commit;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::note_guards::guard_note_edit;
use super::{MarkupAuthorFault, MarkupAuthorHost, MarkupNoteChange};

/// A text-string dictionary entry as a `String`, `None` if absent or not a
/// string. Decodes through the same path `page_annotations` reads a note, so
/// a note read back and a note reported here cannot differ.
pub fn read_text_string_entry<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
    key: &[u8],
) -> Option<String> {
    match graph.resolve(dict.get(key)?) {
        Object::String(bytes) => Some(decode_text_string(bytes).text),
        _ => None,
    }
}

/// Write `note`'s keys into `updated`, or with `None` remove `/Contents`,
/// `/T` and `/M`; returns the key names changed.
fn apply_note(updated: &mut Dict, note: Option<&MarkupNote>) -> Vec<String> {
    let mut keys = Vec::new();
    match note {
        Some(n) => {
            updated.insert(
                Name::from(b"Contents"),
                Object::String(encode_text_string(&n.text)),
            );
            keys.push("Contents".to_owned());
            if let Some(author) = &n.author {
                updated.insert(Name::from(b"T"), Object::String(encode_text_string(author)));
                keys.push("T".to_owned());
            }
            if let Some(m) = &n.modified {
                updated.insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
                keys.push("M".to_owned());
            }
        }
        None => {
            for key in [&b"Contents"[..], &b"T"[..], &b"M"[..]] {
                if updated.remove(key).is_some() {
                    keys.push(String::from_utf8_lossy(key).into_owned());
                }
            }
        }
    }
    keys
}

/// Drop the rich-text keys that would otherwise contradict the new plain
/// `/Contents` (`/RC`, and `/DS` on a `/FreeText`); returns the names dropped.
fn drop_rich_text(updated: &mut Dict, is_free_text: bool) -> Vec<String> {
    let mut dropped = Vec::new();
    let mut keys: Vec<&[u8]> = vec![b"RC"];
    if is_free_text {
        keys.push(b"DS");
    }
    for key in keys {
        if updated.remove(key).is_some() {
            dropped.push(String::from_utf8_lossy(key).into_owned());
        }
    }
    dropped
}

/// Set (`Some`) or clear (`None`) an annotation's note as one undo entry.
///
/// A `/FreeText` whose appearance is pdfcer's own is re-baked from the new
/// text; the rich-text keys are dropped so `/Contents` and `/RC` cannot
/// disagree.
///
/// # Errors
///
/// [`MarkupAuthorFault::Annot`] for not found, encrypted, wrong verb,
/// certification or a non-dictionary; [`MarkupAuthorFault::AnnotationContentsLocked`].
pub fn write_markup_note<H: MarkupAuthorHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    note: Option<&MarkupNote>,
) -> Result<MarkupNoteChange, MarkupAuthorFault> {
    let target = guard_note_edit(host, annot_id)?;
    let subtype = target.subtype_label();
    let is_free_text = target.subtype == b"FreeText";

    let core = host.core();
    let Some(Object::Dict(dict)) = core.value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Contents",
        }
        .into());
    };
    let dict_before = dict.clone();
    let mut updated = dict.clone();
    let replaced = read_text_string_entry(core, &updated, b"Contents");
    let replaced_author = read_text_string_entry(core, &updated, b"T");

    let keys_written = apply_note(&mut updated, note);
    let rich_text_dropped = drop_rich_text(&mut updated, is_free_text);

    let new_text = note.map_or("", |n| n.text.as_str());
    let rebake = is_free_text
        .then(|| host.rebake_free_text(annot_id, &dict_before, &updated, new_text))
        .flatten();
    let appearance_rebaked = rebake.is_some();

    let state = &host.core().state;
    let write = |id: ObjId, after: Object| ObjectWrite {
        id,
        before: state.get(&id).cloned(),
        after: Some(after),
    };
    let objects = match rebake {
        Some(regen) => vec![
            write(annot_id, Object::Dict(regen.updated)),
            write(regen.ap_id, regen.ap_stream),
        ],
        None => vec![write(annot_id, Object::Dict(updated))],
    };
    commit(
        host,
        Command {
            kind: CommandKind::SetMarkupNote,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(MarkupNoteChange {
        annot_id,
        subtype,
        replaced,
        replaced_author,
        keys_written,
        appearance_rebaked,
        rich_text_dropped,
    })
}
