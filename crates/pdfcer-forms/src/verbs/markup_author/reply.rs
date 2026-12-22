//! Adding a reply to a markup annotation.

use pdfcer_annot::annot::{Annotation, page_annotations};
use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::session::SessionCore;

use super::{
    MarkupAuthorFault, MarkupAuthorHost, MarkupAuthorOptions, ReplyAdded, add_text_annotation,
};
use crate::annot_author::{Color, StickyIcon, TextAnnotSpec};

/// The parent's page index and its dictionary.
fn find_parent(core: &SessionCore, parent_id: ObjId) -> Result<(usize, Dict), MarkupAuthorFault> {
    let slots = page_tree::page_slots(core)?;
    let index = slots
        .iter()
        .position(|slot| {
            page_annotations(core, slot.id)
                .iter()
                .any(|a| a.id == Some(parent_id))
        })
        .ok_or(AnnotEditError::AnnotationNotFound { id: parent_id })?;
    let Some(Object::Dict(dict)) = core.value(parent_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: parent_id,
            key: "Subtype",
        }
        .into());
    };
    Ok((index, dict.clone()))
}

/// The parent's rectangle as the page lists it.
fn parent_rect(
    core: &SessionCore,
    page_index: usize,
    parent_id: ObjId,
) -> Result<page_tree::Rect, MarkupAuthorFault> {
    let not_found = || AnnotEditError::AnnotationNotFound { id: parent_id };
    let slots = page_tree::page_slots(core)?;
    let page_id = slots.get(page_index).ok_or_else(not_found)?.id;
    let found: Option<Annotation> = page_annotations(core, page_id)
        .into_iter()
        .find(|a| a.id == Some(parent_id));
    Ok(found.and_then(|a| a.rect).ok_or_else(not_found)?)
}

/// The reply's colour: the parent's `/C`, else yellow.
fn reply_color(core: &SessionCore, parent: &Dict) -> Color {
    const YELLOW: Color = Color::Rgb(1.0, 1.0, 0.0);
    let Some(Object::Array(items)) = parent.get(b"C").map(|o| core.resolve(o)) else {
        return YELLOW;
    };
    let c: Vec<f64> = items
        .iter()
        .filter_map(|o| core.resolve(o).as_number())
        .collect();
    match c.as_slice() {
        [g] => Color::Gray(*g),
        [r, gr, b] => Color::Rgb(*r, *gr, *b),
        [c0, m, y, k] => Color::Cmyk(*c0, *m, *y, *k),
        _ => YELLOW,
    }
}

/// Add a reply to `parent_id` as one undo entry: a sticky note on the
/// parent's page, at its rectangle and in its colour, with `/IRT` + `/RT /R`.
///
/// `extra` entries are stamped onto the reply (review states use this).
///
/// # Errors
///
/// [`MarkupAuthorFault::Date`] for an invalid note date;
/// [`MarkupAuthorFault::Annot`] when the parent is on no page or not a
/// dictionary; [`MarkupAuthorFault::AnnotationIsCeDimension`]; and anything
/// [`add_text_annotation`] raises.
pub fn add_reply_with<H: MarkupAuthorHost + ?Sized>(
    host: &mut H,
    parent_id: ObjId,
    note: &MarkupNote,
    extra: &[(Name, Object)],
) -> Result<ReplyAdded, MarkupAuthorFault> {
    note.validate()?;
    let core = host.core();
    let (page_index, parent) = find_parent(core, parent_id)?;
    if host.is_ce_dimension(parent_id, &parent) {
        return Err(MarkupAuthorFault::AnnotationIsCeDimension { id: parent_id });
    }
    let parent_had_popup = parent.contains_key(b"Popup");
    let spec = TextAnnotSpec::Sticky {
        rect: parent_rect(core, page_index, parent_id)?,
        icon: StickyIcon::Comment,
        contents: note.text.clone(),
        color: reply_color(core, &parent),
        open: false,
    };
    let options = MarkupAuthorOptions {
        note: Some(note),
        ..Default::default()
    };
    let reply_id =
        add_text_annotation(host, page_index, &spec, &options, Some(parent_id), extra)?.annot_id;
    let reply_has_popup = matches!(
        host.core().value(reply_id),
        Some(Object::Dict(d)) if d.contains_key(b"Popup")
    );
    Ok(ReplyAdded {
        reply_id,
        parent_id,
        page_index,
        parent_had_popup,
        reply_has_popup,
    })
}
