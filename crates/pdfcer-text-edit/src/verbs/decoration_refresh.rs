//! Keeps underline/strikethrough rules on the glyphs they decorate: after
//! any command rewrites a page's content, the rules are recomputed from the
//! markers ([`crate::decoration`]) and the result folded into the same undo
//! entry.

use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_model::view::DocumentView;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_text::text_extract::{ContentStreamRef, ExtractOptions, extract_page_view};

use crate::decoration;
use crate::forms::scan_page_forms;

/// Recompute the decoration rules in every content stream `command`
/// rewrote: a page's first stream, refreshed only when its other streams
/// are empty (so the decoded page buffer is exactly the rewritten bytes), or
/// a form XObject painted by some page.
///
/// `notes` receives what the structure-tree sync could not record (it is
/// cleared first).
pub fn refresh_decorations<H: SessionHost + ?Sized>(
    host: &mut H,
    command: &mut Command,
    notes: &mut Vec<String>,
) {
    let Ok(pages) = page_tree::pages_in(host.core()) else {
        return;
    };
    for i in 0..command.objects.len() {
        let Some(write) = command.objects.get(i) else {
            continue;
        };
        let Some(Object::Stream(s)) = &write.after else {
            continue;
        };
        let id = write.id;
        let mut dict = s.dict.clone();
        let Some(raw) = host.core().view().slice(s.data_span).map(<[u8]>::to_vec) else {
            continue;
        };
        if !raw
            .windows(decoration::DECORATION_TAG.len())
            .any(|w| w == decoration::DECORATION_TAG)
        {
            continue;
        }
        let Some(new) = recompute(&host.core().view(), &pages, id, &raw) else {
            continue;
        };
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(new.len()).unwrap_or(i64::MAX)),
        );
        let data_span = host.core_mut().stage_bytes(&new);
        // The written dictionary is kept: a form's `/Subtype`, `/BBox`
        // and `/Resources` live there.
        let after = Some(Object::Stream(Stream { dict, data_span }));
        apply::put_state(host, id, after.clone());
        if let Some(w) = command.objects.get_mut(i) {
            w.after = after;
        }
    }
    sync_structure(host, command, &pages, notes);
}

/// Record each page's decorations in the structure tree
/// (`decoration::tagged`) for every page whose content `command` rewrote,
/// folding the element rewrites into the same undo entry and leaving the
/// notes in `notes`.
fn sync_structure<H: SessionHost + ?Sized>(
    host: &mut H,
    command: &mut Command,
    pages: &[Page],
    notes_out: &mut Vec<String>,
) {
    notes_out.clear();
    let written: Vec<_> = command.objects.iter().map(|w| w.id).collect();
    let mut writes = Vec::new();
    let mut notes = Vec::new();
    {
        let core = host.core();
        let view = core.view();
        if view
            .catalog_dict()
            .and_then(|c| c.get(b"StructTreeRoot"))
            .is_none()
        {
            return;
        }
        let base = |id| core.base.get(id).map(|io| io.value.clone());
        for (index, page) in pages.iter().enumerate() {
            if !page.contents.iter().any(|c| written.contains(c)) {
                continue;
            }
            let sync = decoration::tagged::sync_page(&view, &base, pages, index);
            writes.extend(sync.writes);
            notes.extend(sync.notes);
        }
        if written
            .iter()
            .any(|id| is_decorated_form(&view, pages, *id))
        {
            notes.push(
                "decoration inside a form XObject is not recorded in the structure tree"
                    .to_owned(),
            );
        }
    }
    *notes_out = notes;
    for (id, after) in writes {
        if host.core().view().value(id) == Some(&after) {
            continue;
        }
        let before = host.core().state.get(&id).cloned();
        apply::put_state(host, id, Some(after.clone()));
        command.objects.push(ObjectWrite {
            id,
            before,
            after: Some(after),
        });
    }
}

/// Whether `id` is a form XObject (no page's content stream) whose current
/// bytes carry a decoration marker.
fn is_decorated_form(view: &DocumentView<'_>, pages: &[Page], id: ObjId) -> bool {
    if pages.iter().any(|p| p.contents.contains(&id)) {
        return false;
    }
    let Some(Object::Stream(s)) = view.value(id) else {
        return false;
    };
    let is_form = s
        .dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_some_and(|n| n.as_bytes() == b"Form");
    is_form
        && ContentStream::from_form(view, id)
            .is_ok_and(|cs| !decoration::Scan::of(&cs).markers.is_empty())
}

/// The refreshed bytes of stream `id` with decoded content `raw`, found as a
/// page's first stream or else as a form some page paints.
fn recompute(view: &DocumentView<'_>, pages: &[Page], id: ObjId, raw: &[u8]) -> Option<Vec<u8>> {
    let (index, page, source, resources, cs) = pages
        .iter()
        .enumerate()
        .find(|(_, p)| p.contents.first() == Some(&id))
        .and_then(|(index, page)| {
            let cs = ContentStream::from_page(view, page).ok()?;
            Some((
                index,
                page,
                ContentStreamRef::Page,
                page.resources.clone(),
                cs,
            ))
        })
        .or_else(|| {
            pages.iter().enumerate().find_map(|(index, page)| {
                let scan = scan_page_forms(view, page);
                let form = scan.find(id.num)?;
                let cs = ContentStream::from_form(view, form.id).ok()?;
                let source = ContentStreamRef::Form { object: id.num };
                Some((index, page, source, form.resources.clone(), cs))
            })
        })?;
    if cs.buf != raw {
        return None;
    }
    let options = ExtractOptions::default().with_provenance(true);
    let text = extract_page_view(view, page, index, &options).ok()?;
    let glyphs: Vec<_> = text.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
    decoration::refresh(view, &resources, source, &cs, &glyphs).map(|r| r.content)
}
