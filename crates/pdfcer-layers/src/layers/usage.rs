//! `/D /AS` usage applications as the reader reports them (ISO 32000-1
//! §8.11.4.4, Table 103).

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::optional_content::oc_refs;

use super::{LayerDiagnostics, LayerOutputState, Layers};

/// The groups listed by the `/AS` applications whose `/Event` is `event`
/// and, when `category` is given, whose `/Category` array names it.
fn applied<G: ObjectGraph + ?Sized>(
    graph: &G,
    apps: Option<&Object>,
    event: &[u8],
    category: Option<&[u8]>,
) -> BTreeSet<ObjId> {
    let Some(apps) = apps.map(|o| graph.resolve(o)).and_then(Object::as_array) else {
        return BTreeSet::new();
    };
    let is = |o: &Object, n: &[u8]| {
        graph
            .resolve(o)
            .as_name()
            .is_some_and(|x| x.as_bytes() == n)
    };
    let names = |a: &Dict, c: &[u8]| {
        a.get(b"Category")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_array)
            .is_some_and(|items| items.iter().any(|i| is(i, c)))
    };
    apps.iter()
        .filter_map(|a| graph.resolve(a).as_dict())
        .filter(|a| a.get(b"Event").is_some_and(|e| is(e, event)))
        .filter(|a| category.is_none_or(|c| names(a, c)))
        .flat_map(|a| oc_refs(graph, a.get(b"OCGs")))
        .collect()
}

/// The distinct groups a `View`-event application auto-manages: a group
/// named by several applications counts once.
pub(super) fn view_managed_groups<G: ObjectGraph + ?Sized>(
    graph: &G,
    apps: Option<&Object>,
) -> usize {
    applied(graph, apps, b"View", None).len()
}

/// Finish a read: the unregistered-group diagnostics, and each layer's
/// print and export state kept only where a `/D /AS` application with the
/// matching `/Event` and `/Category` lists the layer. Elsewhere the state is
/// not applied — §8.11.4.4: *"If no AS entry is present, states shall not be
/// automatically adjusted based on usage information"* — so the layer prints
/// and exports when visible.
pub(super) fn finish<G: ObjectGraph + ?Sized>(
    graph: &G,
    d: Option<&Dict>,
    out: &mut Layers,
    mut diag: LayerDiagnostics,
) {
    diag.unregistered_groups = out.layers.iter().filter(|l| !l.in_default_config).count();
    diag.base_state_off_with_unregistered =
        diag.base_state_off_in_default && diag.unregistered_groups > 0;
    let apps = d.and_then(|d| d.get(b"AS"));
    let print = applied(graph, apps, b"Print", Some(b"Print"));
    let export = applied(graph, apps, b"Export", Some(b"Export"));
    for layer in &mut out.layers {
        if !print.contains(&layer.id) {
            layer.print = Some(LayerOutputState::WhenVisible);
        }
        if !export.contains(&layer.id) {
            layer.export = Some(LayerOutputState::WhenVisible);
        }
    }
    out.diagnostics = diag;
}
