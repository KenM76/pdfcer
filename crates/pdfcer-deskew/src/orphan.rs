//! Dropping the image a deskew or upscale replaced, when nothing draws it
//! any more, so a save does not carry the old scan alongside the new one.

use crate::host::DeskewHost;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{PageTreeError, pages_in};
use pdfcer_optimize::verbs::live::reference_counts;
use pdfcer_session::apply::commit;
use pdfcer_session::fold::coalesce;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_vector::verbs::ObjectEditError;
use pdfcer_vector::verbs::host::ObjectHost;
use pdfcer_vector::verbs::listing::list_page_objects;
use pdfcer_vector::verbs::resources::patch_resource;
use pdfcer_vector::{ImageSource, VectorObject};

/// When `old` is referenced only from `page_index`'s own `/Resources
/// /XObject` (no other page, form, annotation or shared dictionary) and the
/// page draws it nowhere any more, unbind it there and delete it, folded into
/// the last undo entry as `kind`. Returns whether it did.
///
/// Conservative by design: a page that places any form XObject keeps the
/// image, since a form without its own `/Resources` may draw it through the
/// page's (§7.8.3).
///
/// # Errors
///
/// A page that cannot be decomposed or whose tree cannot be read.
pub fn drop_replaced_image<H>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    old: ObjId,
) -> Result<bool, <H as DeskewHost>::Error>
where
    H: DeskewHost + ObjectHost,
    <H as DeskewHost>::Error: From<ObjectEditError> + From<PageTreeError>,
{
    let model = list_page_objects(host, page_index)?;
    let still_drawn = model.objects.iter().any(|o| match o {
        VectorObject::Image(img) => img.source == ImageSource::Form || img.xobject == Some(old),
        _ => false,
    });
    if still_drawn {
        return Ok(false);
    }
    let counts = reference_counts(host.core());
    let once = |id: &ObjId| counts.get(id).copied().unwrap_or(0) == 1;
    if !once(&old) {
        return Ok(false);
    }
    let pages = pages_in(host.core())?;
    let Some(page) = pages.get(page_index) else {
        return Ok(false);
    };
    let graph = host.core();
    let Some(page_dict) = graph.value(page.id).and_then(Object::as_dict) else {
        return Ok(false);
    };
    // The page's own /Resources, each indirect link referenced once.
    let Some(res) = page_dict.get(b"Resources") else {
        return Ok(false);
    };
    let res_ref = res.as_reference();
    let res_dict = graph.resolve(res).as_dict();
    let xo = res_dict.and_then(|d| d.get(b"XObject"));
    let xo_ref = xo.and_then(Object::as_reference);
    let binds_old = xo
        .and_then(|o| graph.resolve(o).as_dict())
        .is_some_and(|d| d.iter().any(|(_, v)| v.as_reference() == Some(old)));
    if !binds_old || !res_ref.iter().chain(&xo_ref).all(once) {
        return Ok(false);
    }
    let (writes, _) = patch_resource(graph, page.id, false, b"XObject", |e| {
        let names: Vec<Vec<u8>> = e
            .iter()
            .filter(|(_, v)| v.as_reference() == Some(old))
            .map(|(k, _)| k.as_bytes().to_vec())
            .collect();
        for name in names {
            e.remove(&name);
        }
    });
    let objects = writes
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: host.core().state.get(&id).cloned(),
            after: Some(value),
        })
        .collect();
    let removal = Removal {
        id: old,
        was_deleted: host.core().deleted.contains(&old),
        is_deleted: true,
    };
    commit(
        host,
        Command {
            kind,
            objects,
            removals: vec![removal],
            trailer: None,
        },
    );
    coalesce(host, 2, kind);
    Ok(true)
}
