//! Keep a layer's applied `/Usage /View /ViewState` in step with a visibility
//! edit (ISO 32000-1 §8.11.4.4 Tables 102 and 103, §8.11.4.5; ISO 32000-2
//! Table 100).
//!
//! The applicability test and the view-state read mirror
//! `pdfcer_model::optional_content::apply_view_usage`, so the edit changes a
//! view state exactly when the reader would apply it.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::optional_content::{apply_view_usage, oc_refs, optional_content_default_off};
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

use super::LayerEditError;
use super::layer_chain::Values;
use super::layer_order::layer_node;
use super::layer_props::edit_usage;
use super::layer_writable::check_usage;
use crate::layer_edit::{LayerEdit, LayerViewStatePolicy};

type Staged = BTreeMap<ObjId, Object>;

/// Under [`LayerViewStatePolicy::Follow`], stage `layer`'s view state as the
/// requested visibility when a View-event usage application applies it and
/// it says the opposite. Reads `staged` over the document, so the edit's own
/// changes are seen. A view state no application applies, an absent one and
/// an unrecognised value are left alone.
///
/// # Errors
///
/// `LayerDataNotEditable` when the view state must change and `/Usage` or
/// `/Usage /View` is a stream or an over-long reference chain; nothing is
/// committed then.
pub(crate) fn stage_view_state(
    core: &SessionCore,
    layer: ObjId,
    edit: &LayerEdit,
    staged: &mut Staged,
) -> Result<(), LayerEditError> {
    let Some(visible) = edit.visible_by_default else {
        return Ok(());
    };
    if edit.view_state != LayerViewStatePolicy::Follow {
        return Ok(());
    }
    let removed = HashSet::new();
    let graph = PendingGraph {
        core,
        scratch: staged,
        removed: &removed,
    };
    if !view_applied(&graph, layer) || view_state(&graph, layer) != Some(!visible) {
        return Ok(());
    }
    if let Some(Object::Dict(group)) = graph.value(layer) {
        check_usage(core, group, &[(b"View", "/Usage /View")])?;
    }
    let v = Values::new(core);
    let load = |id: ObjId| v.load(id);
    let state: &[u8] = if visible { b"ON" } else { b"OFF" };
    let mut group = Object::Reference(layer);
    layer_node(&load, staged, &mut group, |staged, g| {
        if let Object::Dict(g) = g {
            edit_usage(&v, staged, g, (b"View", b"ViewState"), Some(state));
        }
    });
    Ok(())
}

/// Whether a viewer opening the document at 100% shows `layer` opposite to
/// the visibility `edit` requested; `false` when it requested none.
pub(crate) fn view_differs(core: &SessionCore, layer: ObjId, edit: &LayerEdit) -> bool {
    let Some(visible) = edit.visible_by_default else {
        return false;
    };
    let mut off = optional_content_default_off(core);
    let _notes = apply_view_usage(core, &mut off, 1.0);
    off.contains(&layer) == visible
}

/// Whether a `/D /AS` entry with `/Event /View` and `View` in `/Category`
/// lists `layer` in `/OCGs` (Table 103).
fn view_applied<G: ObjectGraph + ?Sized>(graph: &G, layer: ObjId) -> bool {
    let Some(d) = graph.catalog_dict().and_then(|c| {
        let ocp = graph
            .resolve(c.get(b"OCProperties").unwrap_or(&Object::Null))
            .as_dict()?;
        graph
            .resolve(ocp.get(b"D").unwrap_or(&Object::Null))
            .as_dict()
    }) else {
        return false;
    };
    let Some(Object::Array(apps)) = d.get(b"AS").map(|o| graph.resolve(o)) else {
        return false;
    };
    let is_view = |o: &Object| {
        graph
            .resolve(o)
            .as_name()
            .is_some_and(|n| n.as_bytes() == b"View")
    };
    apps.iter()
        .filter_map(|a| graph.resolve(a).as_dict())
        .any(|app| {
            app.get(b"Event").is_some_and(is_view)
                && matches!(
                    app.get(b"Category").map(|o| graph.resolve(o)),
                    Some(Object::Array(items)) if items.iter().any(is_view)
                )
                && oc_refs(graph, app.get(b"OCGs")).contains(&layer)
        })
}

/// `layer`'s `/Usage /View /ViewState` as `Some(on)`, `None` when absent or
/// neither `ON` nor `OFF` (Table 102).
fn view_state<G: ObjectGraph + ?Sized>(graph: &G, layer: ObjId) -> Option<bool> {
    let group = graph.resolved(layer).as_dict()?;
    let usage = graph
        .resolve(group.get(b"Usage").unwrap_or(&Object::Null))
        .as_dict()?;
    let view = graph
        .resolve(usage.get(b"View").unwrap_or(&Object::Null))
        .as_dict()?;
    match graph
        .resolve(view.get(b"ViewState").unwrap_or(&Object::Null))
        .as_name()?
        .as_bytes()
    {
        b"ON" => Some(true),
        b"OFF" => Some(false),
        _ => None,
    }
}
