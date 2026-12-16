//! Content surgery on a page or a form XObject: the shared body behind every
//! object edit verb, here and in `pdfcer-core`'s remaining callers.
//!
//! Generic over the planner's error type `E` so a verb in this crate
//! (`E = ObjectEditError`) and a core caller (`E = EditError`) run the same
//! body.

use std::sync::Arc;

use pdfcer_model::content::ContentStream;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use super::ObjectEditError;
use super::host::ObjectHost;
use crate::outcome::{FormExtras, FormSurgeryOutcome};
use crate::{
    DocumentFonts, DocumentXObjects, FormLeaf, ImageSource, Matrix, PageObjects, PlannedEdit,
    VectorEditError, VectorObject, decompose_with_fonts,
};

/// The guards every content edit runs, in order: the document's permissions,
/// then an enforced certification (ISO 32000-1 §12.8.2.2).
pub(super) fn guard(core: &SessionCore) -> Result<(), ObjectEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(ObjectEditError::DocumentEncrypted);
    }
    match census(core).structural_refusal() {
        Some(permission) => Err(ObjectEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The page at `page_index`, or the out-of-range error.
pub(super) fn page_at(core: &SessionCore, page_index: usize) -> Result<Page, ObjectEditError> {
    let mut pages = page_tree::pages_in(core)?;
    let count = pages.len();
    if page_index >= count {
        return Err(ObjectEditError::PageOutOfRange {
            index: page_index,
            count,
        });
    }
    Ok(pages.swap_remove(page_index))
}

/// The page's content as the session currently has it, edits included.
fn current_page_content(
    core: &SessionCore,
    page: &Page,
) -> Result<ContentStream, pdfcer_model::content::ContentError> {
    ContentStream::from_page(&core.view(), page)
}

/// A page's decomposition from the session view, not the base: an
/// `/XObject` or `/Font` added this session exists only in the overlay, and
/// a base resolver would drop its `Do` from the model.
pub fn decompose_current(
    core: &SessionCore,
    stream: &ContentStream,
    resources: &Dict,
) -> PageObjects {
    let view = core.view();
    let resolver = DocumentXObjects {
        view: &view,
        resources,
    };
    let fonts = DocumentFonts::new(&view, resources);
    decompose_with_fonts(stream, Matrix::IDENTITY, &resolver, &fonts)
}

/// Plan against the page's current content and commit the rewrite under
/// `kind`; with `kind` `None`, commit nothing.
///
/// Reading current content, not the base's, is what makes successive edits
/// accumulate: the caller's indices come from the edited revision.
///
/// # Errors
///
/// A refused guard, a missing page or content, or whatever `plan` refuses.
pub fn vector_surgery_inner<H, E>(
    host: &mut H,
    kind: Option<CommandKind>,
    page_index: usize,
    plan: impl FnOnce(&ContentStream, &PageObjects) -> Result<PlannedEdit, E>,
) -> Result<PlannedEdit, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    guard(host.core())?;
    let page = page_at(host.core(), page_index)?;
    let content_id = *page
        .contents
        .first()
        .ok_or(ObjectEditError::VectorEditNoContents { page_index })?;
    let mut planned = {
        let (stream, model) = host
            .page_content_and_objects(&page)
            .map_err(ObjectEditError::VectorEditContent)?;
        plan(&stream, &model)?
    };
    if let Some(kind) = kind {
        let mut disclosures = std::mem::take(&mut planned.disclosures);
        let command = host.page_edit_command(
            kind,
            content_id,
            &page,
            planned.content.clone(),
            &mut disclosures,
        )?;
        planned.disclosures = disclosures;
        apply::commit(host, command);
    }
    Ok(planned)
}

/// [`vector_surgery_inner`] committing under `kind`, returning only the
/// disclosures.
///
/// # Errors
///
/// As [`vector_surgery_inner`].
pub fn vector_surgery<H, E>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    plan: impl FnOnce(&ContentStream, &PageObjects) -> Result<PlannedEdit, E>,
) -> Result<Vec<String>, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    vector_surgery_inner(host, Some(kind), page_index, plan).map(|p| p.disclosures)
}

/// Plan a vector surgery and commit nothing: the preview half of a verb that
/// shares its planner. Runs the same guards and the same decomposition as
/// [`vector_surgery_inner`]; a change to one belongs in the other.
///
/// # Errors
///
/// As [`vector_surgery_inner`].
pub fn vector_plan_only<H, E>(
    host: &H,
    page_index: usize,
    plan: impl FnOnce(&ContentStream, &PageObjects) -> Result<PlannedEdit, E>,
) -> Result<PlannedEdit, E>
where
    H: SessionHost + ?Sized,
    E: From<ObjectEditError>,
{
    let core = host.core();
    guard(core)?;
    let page = page_at(core, page_index)?;
    if page.contents.is_empty() {
        return Err(ObjectEditError::VectorEditNoContents { page_index }.into());
    }
    let stream = current_page_content(core, &page).map_err(ObjectEditError::VectorEditContent)?;
    let model = decompose_current(core, &stream, &page.resources);
    plan(&stream, &model)
}

/// The page's current content and decomposition, through the host's memo.
///
/// # Errors
///
/// The page is missing, has no content, or its content cannot be decoded.
pub fn page_objects<H, E>(host: &mut H, page_index: usize) -> Result<Arc<PageObjects>, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    let page = page_at(host.core(), page_index)?;
    if page.contents.is_empty() {
        return Err(ObjectEditError::VectorEditNoContents { page_index }.into());
    }
    Ok(host
        .page_content_and_objects(&page)
        .map_err(ObjectEditError::VectorEditContent)?
        .1)
}

/// Resolve per-object indices against `model`, refusing a stale or repeated
/// index under the caller's own numbering.
///
/// # Errors
///
/// [`VectorEditError::DuplicateObjectInMove`] or
/// [`VectorEditError::ObjectOutOfRange`].
pub fn resolve_moves(
    model: &PageObjects,
    indices: impl Iterator<Item = usize>,
) -> Result<Vec<&VectorObject>, VectorEditError> {
    let count = model.objects.len();
    let mut seen = std::collections::HashSet::new();
    indices
        .map(|i| {
            if !seen.insert(i) {
                return Err(VectorEditError::DuplicateObjectInMove { index: i });
            }
            model
                .objects
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
        })
        .collect()
}

/// Resolve a selection against a decomposition, refusing the whole call on
/// the first stale index (never a silent subset). No kind check, which is
/// what makes a transform kind-agnostic.
///
/// # Errors
///
/// [`VectorEditError::ObjectOutOfRange`].
pub fn resolve_objects<'m>(
    model: &'m PageObjects,
    indices: &[usize],
) -> Result<Vec<&'m VectorObject>, VectorEditError> {
    let count = model.objects.len();
    indices
        .iter()
        .map(|&i| {
            model
                .objects
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
        })
        .collect()
}

/// A leaf's form and its slot in the page's leaf list, or the out-of-range
/// refusal.
///
/// # Errors
///
/// [`ObjectEditError::FormLeafOutOfRange`] and the page lookups.
pub fn form_leaf_at<H, E>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
) -> Result<(FormLeaf, ObjId), E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    let model = page_objects::<H, E>(host, page_index)?;
    let count = model.leaves.len();
    let out_of_range = || ObjectEditError::FormLeafOutOfRange {
        index: leaf_index,
        count,
    };
    let leaf = model
        .leaves
        .get(leaf_index)
        .ok_or_else(out_of_range)?
        .clone();
    // Never empty for a leaf; handled because the index came from a shell.
    let form_id = *leaf.containment.last().ok_or_else(out_of_range)?;
    Ok((leaf, form_id))
}

/// Resolve a multi-leaf selection to the in-form object indices it names,
/// refusing a selection that spans more than one form or more than one
/// invocation of the same form.
///
/// The invocation must match, not just the form: a form drawn twice yields
/// two leaf sets with the same `form_object_index` values and different
/// placement matrices, so a mixed selection would move one object twice by
/// deltas converted through two matrices.
///
/// # Errors
///
/// [`ObjectEditError::FormLeafOutOfRange`] and
/// [`ObjectEditError::FormLeafSelectionSpansForms`].
pub fn leaf_siblings<H, E>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
) -> Result<Vec<usize>, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    let model = page_objects::<H, E>(host, page_index)?;
    let count = model.leaves.len();
    let mut key: Option<(ObjId, Matrix)> = None;
    let mut out = Vec::with_capacity(leaf_indices.len());
    for &i in leaf_indices {
        let leaf = model
            .leaves
            .get(i)
            .ok_or(ObjectEditError::FormLeafOutOfRange { index: i, count })?;
        let form = *leaf
            .containment
            .last()
            .ok_or(ObjectEditError::FormLeafOutOfRange { index: i, count })?;
        match key {
            None => key = Some((form, leaf.placement)),
            Some((f, m)) if f == form && m == leaf.placement => {}
            Some((f, _)) => {
                return Err(ObjectEditError::FormLeafSelectionSpansForms {
                    first: f,
                    other: form,
                }
                .into());
            }
        }
        out.push(leaf.form_object_index);
    }
    Ok(out)
}

/// The resources a form's content resolves against: its own, else the
/// page's.
#[must_use]
pub fn form_resources(core: &SessionCore, page_index: usize, form_dict: &Dict) -> Dict {
    core.view()
        .resolve(form_dict.get(b"Resources").unwrap_or(&Object::Null))
        .as_dict()
        .cloned()
        .unwrap_or_else(|| {
            page_tree::pages_in(core)
                .ok()
                .and_then(|p| p.get(page_index).map(|p| p.resources.clone()))
                .unwrap_or_default()
        })
}

/// A form's decomposition in **page space**: started from the leaf's
/// `placement`, not the identity, so the planners' page-space targets invert
/// correctly through each object's CTM.
#[must_use]
pub fn form_model(
    core: &SessionCore,
    page_index: usize,
    stream: &ContentStream,
    form_dict: &Dict,
    leaf: &FormLeaf,
) -> PageObjects {
    let resources = form_resources(core, page_index, form_dict);
    let view = core.view();
    let resolver = DocumentXObjects {
        view: &view,
        resources: &resources,
    };
    let fonts = DocumentFonts::new(&view, &resources);
    decompose_with_fonts(stream, leaf.placement, &resolver, &fonts)
}

/// Every form a page reaches: direct `Do`s plus each leaf's containment
/// chain.
fn page_form_invocations(core: &SessionCore, page: &Page) -> Option<Vec<ObjId>> {
    let stream = current_page_content(core, page).ok()?;
    let model = decompose_current(core, &stream, &page.resources);
    let mut out: Vec<ObjId> = model
        .objects
        .iter()
        .filter_map(|obj| match obj {
            VectorObject::Image(img) if img.source == ImageSource::Form => img.xobject,
            _ => None,
        })
        .collect();
    out.extend(
        model
            .leaves
            .iter()
            .flat_map(|l| l.containment.iter().copied()),
    );
    Some(out)
}

/// How far one form XObject reaches: `(invocations, pages)`.
///
/// A form no walk reaches reports 1/1, which discloses nothing rather than a
/// reach that was not measured.
pub fn form_invocation_reach(core: &SessionCore, form_id: ObjId) -> (usize, usize) {
    let Ok(page_list) = page_tree::pages_in(core) else {
        return (1, 1);
    };
    let (mut invocations, mut pages) = (0usize, 0usize);
    for page in &page_list {
        let Some(forms) = page_form_invocations(core, page) else {
            continue;
        };
        let n = forms.into_iter().filter(|id| *id == form_id).count();
        if n > 0 {
            invocations = invocations.saturating_add(n);
            pages = pages.saturating_add(1);
        }
    }
    if invocations == 0 {
        (1, 1)
    } else {
        (invocations, pages)
    }
}

/// Plan an edit to one leaf's form: the guards, the form's current content
/// and dictionary, the plan.
///
/// # Errors
///
/// A refused guard, a stale leaf, an unreadable form, or the planner's.
pub fn form_plan<H, E>(
    host: &mut H,
    page_index: usize,
    leaf_index: usize,
    form_dict: Option<Dict>,
    plan: impl FnOnce(&ContentStream, &PageObjects, usize) -> Result<PlannedEdit, E>,
) -> Result<(PlannedEdit, ObjId, Dict), E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    guard(host.core())?;
    let (leaf, form_id) = form_leaf_at::<H, E>(host, page_index, leaf_index)?;
    let core = host.core();
    // The form's CURRENT content, so a second edit composes on the first. A
    // staged form stream carries no `/Filter`, so the decode is a no-op.
    let stream = ContentStream::from_form(&core.view(), form_id)
        .map_err(ObjectEditError::VectorEditContent)?;
    let Some(Object::Stream(form_stream)) = core.value(form_id) else {
        return Err(ObjectEditError::NotADictionary {
            id: form_id,
            key: "Subtype",
        }
        .into());
    };
    let form_dict = form_dict.unwrap_or_else(|| form_stream.dict.clone());
    let model = form_model(core, page_index, &stream, &form_dict, &leaf);
    let planned = plan(&stream, &model, leaf.form_object_index)?;
    Ok((planned, form_id, form_dict))
}

/// Content surgery inside a form XObject, committing the form's new content
/// and `extras`.
///
/// Writing a form's buffer changes every invocation of it, on every page
/// (decision 076: edit in place, disclosed, `unshare_form` as the operator's
/// option). The reach is returned as counts so each shell words it.
///
/// # Errors
///
/// As [`form_plan`].
pub fn form_surgery_extras<H, E>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    leaf_index: usize,
    extras: FormExtras,
    plan: impl FnOnce(&ContentStream, &PageObjects, usize) -> Result<PlannedEdit, E>,
) -> Result<FormSurgeryOutcome, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    let (planned, form_id, form_dict) =
        form_plan(host, page_index, leaf_index, extras.form_dict, plan)?;
    let (invocations, pages) = form_invocation_reach(host.core(), form_id);
    let mut disclosures = planned.disclosures.clone();
    disclosures.extend(extras.disclosures);
    let mut command = host.form_edit_command(kind, form_id, &form_dict, planned.content);
    command.objects.extend(extras.writes);
    apply::commit(host, command);
    Ok(FormSurgeryOutcome::from_parts(
        form_id,
        invocations,
        pages,
        disclosures,
    ))
}

/// [`form_surgery_extras`] with nothing extra to commit.
///
/// # Errors
///
/// As [`form_plan`].
pub fn form_surgery_inner<H, E>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    leaf_index: usize,
    plan: impl FnOnce(&ContentStream, &PageObjects, usize) -> Result<PlannedEdit, E>,
) -> Result<FormSurgeryOutcome, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    form_surgery_extras(
        host,
        kind,
        page_index,
        leaf_index,
        FormExtras::default(),
        plan,
    )
}
