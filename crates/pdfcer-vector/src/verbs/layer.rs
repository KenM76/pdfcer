//! Moving page objects onto an optional-content layer (ISO 32000-1 §8.11.4.4).

use pdfcer_annot::verbs::is_registered_layer;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::host::ObjectHost;
use super::resources::bind_resource;
use super::{ObjectEditError, listing, surgery};
use crate::{VectorEditError, VectorObject, plan_set_layer};

/// What [`set_objects_layer`] did; core re-expresses it as its public
/// `LayerMove`.
#[derive(Debug, Default)]
pub struct LayerMove {
    /// Objects rewritten onto the requested layer (or off every layer).
    pub moved: usize,
    /// Objects already there, left alone.
    pub unchanged: usize,
    /// The `/Properties` name the content names the layer by.
    pub property_name: Option<String>,
    /// Whether that name was newly added to the page's resources.
    pub binding_added: bool,
    /// Notes on how the edit was expressed.
    pub disclosures: Vec<String>,
}

/// Wrap the listed objects of `page_index` in a section of `layer`, or take
/// them off every layer when `layer` is `None`, as one undoable command.
///
/// # Errors
///
/// The layer is not registered, the page has no content, an index is out of
/// range, an image or form XObject in the selection carries its own `/OC`, or
/// the content cannot be rewritten.
pub fn set_objects_layer<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    layer: Option<ObjId>,
) -> Result<LayerMove, ObjectEditError> {
    if let Some(layer) = layer
        && !is_registered_layer(host.core(), layer)
    {
        return Err(ObjectEditError::LayerNotFound { id: layer });
    }
    let page = surgery::page_at(host.core(), page_index)?;
    let content_id = *page
        .contents
        .first()
        .ok_or(ObjectEditError::VectorEditNoContents { page_index })?;
    let binding = layer.map(|layer| layer_property_binding(host.core(), &page, layer));

    // An XObject's own `/OC` (§8.11.3.3) is intersected with any section
    // around its `Do`, never replaced by it.
    let model = listing::list_page_objects(host, page_index)?;
    let own_oc = object_indices.iter().any(|&i| match model.objects.get(i) {
        Some(VectorObject::Image(img)) => img
            .xobject
            .and_then(|id| host.core().value(id))
            .is_some_and(|o| matches!(o, Object::Stream(s) if s.dict.get(b"OC").is_some())),
        _ => false,
    });
    if own_oc {
        return Err(ObjectEditError::LayerContentNotRewritable {
            stream: content_id,
            reason: "an image or form XObject in the selection carries its own /OC, \
                     which a content-stream section can only intersect",
        });
    }
    let target = binding.as_ref().map(|(n, _)| n.clone());
    let mut unchanged = 0usize;
    let planned = surgery::vector_surgery_inner(host, None, page_index, |stream, model| {
        let count = model.objects.len();
        let objs = object_indices
            .iter()
            .map(|&i| {
                model
                    .objects
                    .get(i)
                    .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let planned = plan_set_layer(stream, &objs, target.as_ref())?;
        unchanged = objs.len().saturating_sub(planned.operators_touched);
        Ok::<_, ObjectEditError>(planned)
    })?;
    let mut change = LayerMove {
        moved: planned.operators_touched,
        unchanged,
        property_name: binding
            .as_ref()
            .map(|(n, _)| String::from_utf8_lossy(n.as_bytes()).into_owned()),
        binding_added: false,
        disclosures: Vec::new(),
    };
    if change.moved == 0 {
        return Ok(change);
    }
    let mut prior = Vec::new();
    if let (Some(layer), Some((name, true))) = (layer, &binding) {
        prior = layer_binding_writes(host.core(), page.id, name, layer);
        change.binding_added = true;
    }
    let command = host.page_edit_command_with(
        CommandKind::SetObjectsLayer { page_index },
        content_id,
        &page,
        planned.content,
        prior,
        &mut change.disclosures,
    )?;
    apply::commit(host, command);
    Ok(change)
}

/// The `/Properties` name `page` binds `layer` under, and whether it is new.
pub fn layer_property_binding(core: &SessionCore, page: &Page, layer: ObjId) -> (Name, bool) {
    let props = core.deref_dict(page.resources.get(b"Properties"));
    let existing = props.as_ref().and_then(|p| {
        p.0.iter()
            .find(|(_, v)| v.as_reference() == Some(layer))
            .map(|(k, _)| k.clone())
    });
    match existing {
        Some(name) => (name, false),
        None => {
            let taken = |n: &[u8]| props.as_ref().is_some_and(|p| p.get(n).is_some());
            let name = (1..)
                .map(|i| format!("OC{i}").into_bytes())
                .find(|n| !taken(n))
                .unwrap_or_default();
            (Name(name), true)
        }
    }
}

/// The writes that add `/Properties /<name> -> layer` to the page's resources.
pub fn layer_binding_writes(
    core: &SessionCore,
    page_id: ObjId,
    name: &Name,
    layer: ObjId,
) -> Vec<ObjectWrite> {
    let (objects, _shared) = bind_resource(
        &core.view(),
        page_id,
        true,
        b"Properties",
        name.as_bytes(),
        Object::Reference(layer),
    );
    objects
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(value),
        })
        .collect()
}
