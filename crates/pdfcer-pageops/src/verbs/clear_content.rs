//! Emptying every page of a print copy, keeping chosen annotations.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, Object};
use pdfcer_model::page_tree;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

use super::stamp::check_page_stamp;
use super::{PageEditError, commit_writes};

/// `EditSession::clear_page_content`: drop every page's `/Contents` and each
/// annotation whose `/Subtype` bytes `keep_annotation` rejects (ISO 32000-1
/// §7.7.3.3 Table 30: no `/Contents` is an empty page). Returns how many
/// annotations were unlinked.
///
/// # Errors
///
/// The [`check_page_stamp`] refusals and a page-tree read failure, before
/// any write.
pub fn clear_page_content<H: SessionHost + ?Sized>(
    host: &mut H,
    keep_annotation: impl Fn(&[u8]) -> bool,
) -> Result<usize, PageEditError> {
    check_page_stamp(host.core())?;
    let core = host.core();
    let pages = page_tree::pages_in(core)?;
    let mut objects = Vec::new();
    let mut removed = 0;
    for page in &pages {
        let Some(mut dict) = core.resolved(page.id).as_dict().cloned() else {
            continue;
        };
        let had_content = dict.remove(b"Contents").is_some();
        let mut dropped = 0;
        if let Some(annots) = dict.get(b"Annots") {
            let items = match core.resolve(annots) {
                Object::Array(items) => items.clone(),
                _ => Vec::new(),
            };
            let kept: Vec<Object> = items
                .iter()
                .filter(|a| keep_annotation(&subtype_of(core, a)))
                .cloned()
                .collect();
            dropped = items.len() - kept.len();
            if dropped > 0 {
                dict.insert(Name::from(b"Annots"), Object::Array(kept));
            }
        }
        if !had_content && dropped == 0 {
            continue;
        }
        removed += dropped;
        objects.push(ObjectWrite {
            id: page.id,
            before: core.value(page.id).cloned(),
            after: Some(Object::Dict(dict)),
        });
    }
    if !objects.is_empty() {
        commit_writes(host, CommandKind::ClearPageContent, objects);
    }
    Ok(removed)
}

/// The `/Subtype` name bytes of `annot`; empty when absent.
fn subtype_of<G: ObjectGraph + ?Sized>(graph: &G, annot: &Object) -> Vec<u8> {
    graph
        .resolve(annot)
        .as_dict()
        .and_then(|d| d.get(b"Subtype"))
        .and_then(|s| graph.resolve(s).as_name())
        .map(|n| n.as_bytes().to_vec())
        .unwrap_or_default()
}
