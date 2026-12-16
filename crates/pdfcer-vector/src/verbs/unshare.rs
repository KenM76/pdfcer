//! Giving one page a private copy of a shared form XObject.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{ObjectEditError, surgery};
use crate::{Matrix, decompose_page};

/// Re-point every `/XObject` name on `page_index` that names `form` at one
/// fresh copy of it, as one undoable command. Returns the copy and how many
/// names moved. Every refusal happens before anything is allocated.
///
/// # Errors
///
/// The document forbids the change or hides objects the copy could expose, the
/// page is out of range, the page does not invoke `form` directly, or object
/// numbers are exhausted.
pub fn unshare_form<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    form: ObjId,
) -> Result<(ObjId, usize), ObjectEditError> {
    surgery::guard(host.core())?;
    let suppressed = host.core().base.suppressed_object_count();
    if suppressed > 0 {
        return Err(ObjectEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let core = host.core();
    let pages = page_tree::pages_in(core)?;
    let page = pages
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count: pages.len(),
        })?;
    let page_id = page.id;
    let mut resources = page.resources.clone();
    let mut xobjects = {
        let view = core.view();
        resources
            .get(b"XObject")
            .map(|o| view.resolve(o))
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_default()
    };
    let names: Vec<Vec<u8>> = xobjects
        .iter()
        .filter(|(_, v)| v.as_reference() == Some(form))
        .map(|(k, _)| k.0.clone())
        .collect();
    if names.is_empty() {
        return Err(if form_is_nested_on_page(core, page, form) {
            ObjectEditError::FormNestedInAnotherForm { form: form.num }
        } else {
            ObjectEditError::FormNotOnPage {
                form: form.num,
                page_index,
            }
        });
    }
    let Some(original) = core.value(form).cloned() else {
        return Err(ObjectEditError::FormNotOnPage {
            form: form.num,
            page_index,
        });
    };
    let copy_id = ObjId::new(
        host.core_mut()
            .alloc_number()
            .ok_or(ObjectEditError::ObjectNumbersExhausted)?,
        0,
    );
    let page_before = host.core().value(page_id).cloned();
    let mut new_page = page_before
        .as_ref()
        .and_then(Object::as_dict)
        .cloned()
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count: page_index.saturating_add(1),
        })?;

    for name in &names {
        xobjects.insert(Name(name.clone()), Object::Reference(copy_id));
    }
    resources.insert(Name::from(b"XObject"), Object::Dict(xobjects));
    new_page.insert(Name::from(b"Resources"), Object::Dict(resources));
    commit_copy(
        host,
        copy_id,
        original,
        page_id,
        page_before,
        Object::Dict(new_page),
    );
    Ok((copy_id, names.len()))
}

/// Write the copy and the re-pointed page as one `UnshareForm` command.
fn commit_copy<H: SessionHost + ?Sized>(
    host: &mut H,
    copy_id: ObjId,
    original: Object,
    page_id: ObjId,
    page_before: Option<Object>,
    page_after: Object,
) {
    apply::commit(
        host,
        Command {
            kind: CommandKind::UnshareForm,
            objects: vec![
                ObjectWrite {
                    id: copy_id,
                    before: None,
                    after: Some(original),
                },
                ObjectWrite {
                    id: page_id,
                    before: page_before,
                    after: Some(page_after),
                },
            ],
            removals: Vec::new(),
            trailer: None,
        },
    );
}

/// Whether `form` is reachable on the page only from inside another form,
/// read from the decomposition's containment paths (the one walker with a
/// cycle guard and depth bound).
fn form_is_nested_on_page(core: &SessionCore, page: &Page, form: ObjId) -> bool {
    let Ok(model) = decompose_page(&core.view(), page, Matrix::IDENTITY) else {
        return false;
    };
    // Position 0 is a form invoked by the PAGE; anything past it is invoked
    // by another form and cannot be re-bound without editing the parent.
    model
        .leaves
        .iter()
        .any(|leaf| leaf.containment.iter().skip(1).any(|id| *id == form))
}
