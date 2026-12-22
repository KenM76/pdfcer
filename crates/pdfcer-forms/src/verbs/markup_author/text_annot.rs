//! Authoring a `/FreeText`, sticky note or stamp, optionally as a reply.

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::commit;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::appearance_stage::{alloc_id, gate, page_target, stage_stream, wire, write_note_keys};
use super::{MarkupAuthorFault, MarkupAuthorHost, MarkupAuthorOptions, TextAnnotOutcome};
use crate::annot_author::spec_kind::text_annot_kind_of;
use crate::annot_author::{TextAnnotSpec, build_text_annotation};
use pdfcer_annot::verbs::annots_append;

/// A `/FreeText` carries its words in `/Contents`, which the appearance is
/// baked from, so a note with different words would leave the painted text and
/// `/Contents` disagreeing from the first moment. Equal words are harmless.
fn refuse_conflicting_note(
    spec: &TextAnnotSpec,
    options: &MarkupAuthorOptions<'_>,
) -> Result<(), MarkupAuthorFault> {
    if let (TextAnnotSpec::FreeText { text, .. }, Some(note)) = (spec, options.note)
        && &note.text != text
    {
        return Err(MarkupAuthorFault::FreeTextNoteConflictsWithText {
            spec_text: text.clone(),
            note_text: note.text.clone(),
        });
    }
    Ok(())
}

/// The spec with the add route's border dash drawn into a `/FreeText` frame
/// that has none of its own (a spec dash wins).
fn with_frame_dash(spec: &TextAnnotSpec, options: &MarkupAuthorOptions<'_>) -> TextAnnotSpec {
    let mut spec = spec.clone();
    if let (TextAnnotSpec::FreeText { frame, .. }, Some(d)) = (&mut spec, options.dash)
        && frame.dash.is_none()
    {
        frame.dash = Some(d.clone());
    }
    spec
}

/// Author one `/FreeText`, sticky note or stamp on `page_index` and commit it
/// as one undo entry.
///
/// `reply_to` makes it a reply: `/IRT` plus `/RT /R` land in the same command.
/// `extra` entries are stamped onto the annotation dictionary last, so a caller
/// needing more than the spec expresses still gets one undo entry.
///
/// Guards run in the order encryption, certification, free-text/note conflict,
/// page range, hidden objects.
///
/// # Errors
///
/// Any [`MarkupAuthorFault`] the guards, the appearance build or the
/// `/Annots` patch raise.
pub fn add_text_annotation<H: MarkupAuthorHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    spec: &TextAnnotSpec,
    options: &MarkupAuthorOptions<'_>,
    reply_to: Option<ObjId>,
    extra: &[(Name, Object)],
) -> Result<TextAnnotOutcome, MarkupAuthorFault> {
    gate(host.core())?;
    refuse_conflicting_note(spec, options)?;
    let (slots, page_id) = page_target(host.core(), page_index)?;

    let spec = with_frame_dash(spec, options);
    let mut authored = build_text_annotation(&spec)?;
    let outcome_of = |id| TextAnnotOutcome {
        annot_id: id,
        rect: authored.rect,
        stamp_label_fit: authored.stamp_label_fit,
        applied_autosize: authored.applied_autosize,
        unencodable_chars: authored.unencodable_chars,
    };

    let core = host.core_mut();
    let ap_id = alloc_id(core)?;
    let annot_id = alloc_id(core)?;
    let popup_id = match authored.popup {
        Some(_) => Some(alloc_id(core)?),
        None => None,
    };
    let ap_stream = stage_stream(
        core,
        std::mem::take(&mut authored.ap_dict),
        &authored.ap_content,
    );

    let mut annot = std::mem::take(&mut authored.annot);
    wire(&mut annot, ap_id, page_id, authored.flags);
    finish_annot_dict(&mut annot, options, popup_id, reply_to, extra);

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
    let mut annot_refs = vec![annot_id];
    if let (Some(mut popup), Some(pid)) = (authored.popup.take(), popup_id) {
        popup.insert(Name::from(b"Parent"), Object::Reference(annot_id));
        objects.push(ObjectWrite {
            id: pid,
            before: None,
            after: Some(Object::Dict(popup)),
        });
        annot_refs.push(pid);
    }
    objects.append(&mut annots_append(core, page_id, &annot_refs, &slots)?);

    let outcome = outcome_of(annot_id);
    commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: text_annot_kind_of(&spec),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(outcome)
}

/// `/CA`, the note, `/Popup`, `/IRT` + `/RT /R`, then the caller's extras.
///
/// `/CA` goes on the annotation only, never the popup: a popup is chrome the
/// viewer draws, not a markup annotation. `/RT` is written explicitly so the
/// reply says what it is instead of relying on a reader applying Table 170's
/// default.
fn finish_annot_dict(
    annot: &mut Dict,
    options: &MarkupAuthorOptions<'_>,
    popup_id: Option<ObjId>,
    reply_to: Option<ObjId>,
    extra: &[(Name, Object)],
) {
    if let Some(alpha) = options.opacity {
        annot.insert(Name::from(b"CA"), Object::Real(alpha));
    }
    if let Some(note) = options.note {
        write_note_keys(annot, note);
    }
    if let Some(pid) = popup_id {
        annot.insert(Name::from(b"Popup"), Object::Reference(pid));
    }
    if let Some(parent) = reply_to {
        annot.insert(Name::from(b"IRT"), Object::Reference(parent));
        annot.insert(Name::from(b"RT"), Object::Name(Name::from(b"R")));
    }
    for (key, value) in extra {
        annot.insert(key.clone(), value.clone());
    }
}
