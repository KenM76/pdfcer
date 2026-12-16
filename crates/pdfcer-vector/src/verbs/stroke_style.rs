//! Line width, dash and constant alpha for chosen page paths.

use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::resources::{free_name_in, patch_resource};
use super::surgery::{guard, page_at, page_objects};
use crate::outcome::{PaintOutcome, PaintRefusal, PaintRefusalReason};
use crate::style_wrap::style::{GS_PREFIX, page_scales, style_prefixes, takes_style};
use crate::style_wrap::{alpha, merge};
use crate::{StrokeStyle, VectorEditError, VectorObject};

const SHARED_GS_NOTE: &str = "stroke style: the /ExtGState entry was added to a /Resources \
     dictionary shared with other pages or forms; it is unreferenced there and changes nothing \
     about how they render";

/// Commit the edit and return its disclosures.
fn commit_stroke_style<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    targets: &[usize],
    style: &StrokeStyle,
) -> Result<Vec<String>, ObjectEditError> {
    guard(host.core())?;
    let page = page_at(host.core(), page_index)?;
    let content_id = *page
        .contents
        .first()
        .ok_or(ObjectEditError::VectorEditNoContents { page_index })?;
    let (stream, model) = host
        .page_content_and_objects(&page)
        .map_err(ObjectEditError::VectorEditContent)?;
    let objs = targets
        .iter()
        .map(|&i| {
            model
                .objects
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange {
                    index: i,
                    count: model.objects.len(),
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let core = host.core();
    let actions = alpha::classify(&core.view(), &page.resources, &stream, &objs, style);
    let mut disclosures = Vec::new();
    let mut prior = Vec::new();
    let gs_name = (style.sets_alpha() && actions.iter().any(|a| a.needs_state()))
        .then(|| free_name_in(core, &page.resources, b"ExtGState", GS_PREFIX));
    let scales = page_scales(&objs, style, &mut disclosures);
    let prefixes = style_prefixes(&objs, style, gs_name.as_deref(), &scales);
    let planned = alpha::plan(&stream, &objs, &actions, &prefixes, gs_name.as_deref())?;
    // Another content stream of the page may still name a dropped state.
    let unused: Vec<Vec<u8>> = alpha::superseded(&stream, &actions)
        .into_iter()
        .filter(|n| page.contents.len() == 1 && !merge::mentions(&planned.content, n))
        .collect();
    bind_stroke_gs(
        host,
        &page,
        style,
        gs_name.as_deref(),
        &unused,
        &mut prior,
        &mut disclosures,
    )?;
    let command = host.page_edit_command_with(
        CommandKind::SetObjectStrokeStyle,
        content_id,
        &page,
        planned.content,
        prior,
        &mut disclosures,
    )?;
    apply::commit(host, command);
    Ok(disclosures)
}

/// Allocate the style's `/ExtGState` and bind it in the page's `/Resources`
/// under `name`, and unbind the engine states in `unused` the edit left
/// unreferenced. A shared resource dictionary keeps them: another page or
/// form may name them.
fn bind_stroke_gs<H: ObjectHost + ?Sized>(
    host: &mut H,
    page: &Page,
    style: &StrokeStyle,
    name: Option<&[u8]>,
    unused: &[Vec<u8>],
    prior: &mut Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Result<(), ObjectEditError> {
    let (_, shared) = patch_resource(host.core(), page.id, true, b"ExtGState", |_| {});
    let unused = if shared { &[][..] } else { unused };
    if name.is_none() && unused.is_empty() {
        return Ok(());
    }
    let gs_id = match name {
        Some(_) => Some(ObjId::new(
            host.core_mut()
                .alloc_number()
                .ok_or(ObjectEditError::ObjectNumbersExhausted)?,
            0,
        )),
        None => None,
    };
    let (writes, _) = patch_resource(host.core(), page.id, true, b"ExtGState", |d| {
        for n in unused {
            d.remove(n.as_slice());
        }
        if let (Some(n), Some(id)) = (name, gs_id) {
            d.insert(Name::from(n), Object::Reference(id));
        }
    });
    if let Some(id) = gs_id {
        prior.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(style.ext_gstate())),
        });
    }
    let core = host.core();
    prior.extend(writes.into_iter().map(|(id, value)| ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(value),
    }));
    if shared && name.is_some() {
        disclosures.push(SHARED_GS_NOTE.to_owned());
    }
    Ok(())
}

/// Set the line width, dash and/or constant alpha of page paths in one
/// command; objects the style cannot change are named in the outcome.
///
/// # Errors
///
/// An invalid style, a stale index, a refused guard, or the planner's
/// refusal.
pub fn set_object_stroke_style<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    object_indices: &[usize],
    style: &StrokeStyle,
) -> Result<PaintOutcome, ObjectEditError> {
    style.validate()?;
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let count = model.objects.len();
    let mut changed = Vec::new();
    let mut refused = Vec::new();
    for &i in object_indices {
        let obj = model
            .objects
            .get(i)
            .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })?;
        let reason = match obj {
            _ if !takes_style(obj, style) => PaintRefusalReason::NotAPath,
            VectorObject::Image(img) if alpha::alpha_unchanged(img, style) => {
                PaintRefusalReason::Unchanged
            }
            _ => {
                changed.push(i);
                continue;
            }
        };
        refused.push(PaintRefusal::from_parts(i, reason, None));
    }
    if changed.is_empty() || style.is_empty() {
        changed.clear();
        return Ok(PaintOutcome::from_parts(changed, refused, Vec::new()));
    }
    let disclosures = commit_stroke_style(host, page_index, &changed, style)?;
    Ok(PaintOutcome::from_parts(changed, refused, disclosures))
}
