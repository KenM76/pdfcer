//! Editing a text span in place, its preview, and the capability check.

use std::collections::BTreeSet;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::fontwrites::{font_resource_writes, form_fallback_writes, revisions};
use super::host::TextHost;
use super::splice::{form_edit_command, text_edit_command};
use crate::cause::UnsupportedCause;
use crate::edit::{
    EditError, EditOptions, EditPlan, EditPlanTarget, EditReport, EditRequest, EditTarget,
    PlanMode, TextEditPreview, is_locational_error, plan_edit_target, plan_edit_with_records,
    preview_from_layout,
};
use crate::fallback::SHARED_RESOURCES_NOTE;
use crate::forms;

type FormEditParts = (ObjId, Dict, Vec<u8>, EditReport, Vec<ObjectWrite>);

/// What replacing a span would do, without doing it.
///
/// A form-XObject target is refused: the preview walks the page's own
/// content.
pub fn edit_text_preview<H: TextHost>(
    host: &H,
    req: &EditRequest,
    opts: &EditOptions,
) -> Result<TextEditPreview, EditError> {
    let core = host.core();
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::Encrypted);
    }
    if matches!(req.target, EditTarget::Form { .. }) {
        return Err(EditError::Unsupported(
            UnsupportedCause::InsideFormXObject { object: None },
        ));
    }
    let pages = page_tree::pages_in(core)?;
    let page = pages
        .get(req.page_index)
        .ok_or(EditError::PageIndex(req.page_index))?
        .clone();
    let target = EditPlanTarget::page(&page)?;
    let (stream, recs) = host.page_text_walk(&page)?;
    let plan = plan_edit_with_records(
        &core.view(),
        &target,
        &stream,
        &recs,
        req,
        opts,
        PlanMode::Preview,
    )?;
    let mut preview = preview_from_layout(
        req.page_index,
        plan.layout,
        plan.report.disclosures,
        plan.rewritten,
        plan.font_program,
    );
    preview.cid_to_gid = plan.cid_to_gid;
    Ok(preview)
}

/// Replace a span's text in place, on the page's own content or, failing
/// that, in a form XObject the page draws.
pub fn edit_text<H: TextHost>(
    host: &mut H,
    req: &EditRequest,
    opts: &EditOptions,
) -> Result<EditReport, EditError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::Encrypted);
    }
    let pages = page_tree::pages_in(host.core())?;
    let page = pages
        .get(req.page_index)
        .ok_or(EditError::PageIndex(req.page_index))?
        .clone();

    // The page's own `/Contents` first. It reads the session's ALREADY-EDITED
    // raw stream, which is what makes five sequential edits accumulate, and
    // that read is not interchangeable with a fresh decode.
    let mut page_attempt = if matches!(req.target, EditTarget::Auto | EditTarget::PageContents) {
        match page.contents.first().copied() {
            Some(content_id) => {
                let (stream, recs) = host.page_text_walk(&page)?;
                let planned = EditPlanTarget::page(&page).and_then(|target| {
                    plan_edit_with_records(
                        &host.core().view(),
                        &target,
                        &stream,
                        &recs,
                        req,
                        opts,
                        PlanMode::Commit,
                    )
                });
                match planned {
                    Ok(plan) => return commit_page_text_edit(host, content_id, &page, plan),
                    Err(e) => Some(e),
                }
            }
            None => None,
        }
    } else {
        None
    };
    // A refusal that describes the RUN (a font-coverage refusal, an
    // unsupported anchor) is the answer, and searching a second stream would
    // replace a precise diagnosis with a vague one. Only "not in this buffer"
    // lets the search continue; the free `plan_edit_anywhere` follows the same
    // rule.
    if let Some(e) = page_attempt {
        if is_locational_error(&e) {
            page_attempt = Some(e);
        } else {
            return Err(e);
        }
    }
    if matches!(req.target, EditTarget::PageContents) {
        return Err(page_attempt.unwrap_or(EditError::Unsupported(UnsupportedCause::NoContents)));
    }

    edit_text_in_form(host, &page, req, opts, page_attempt)
}

fn commit_page_text_edit<H: TextHost>(
    host: &mut H,
    content_id: ObjId,
    page: &Page,
    mut plan: EditPlan,
) -> Result<EditReport, EditError> {
    let commit_failed =
        |detail: String| EditError::Unsupported(UnsupportedCause::CommitFailed { detail });
    let mut prior = revisions(host.core_mut(), std::mem::take(&mut plan.font_writes))?;
    if let Some(created) = plan.created_font.take() {
        let (writes, shared) = font_resource_writes(host.core_mut(), page.id, true, &created)
            .map_err(commit_failed)?;
        prior.extend(writes);
        if shared {
            plan.report
                .disclosures
                .push(SHARED_RESOURCES_NOTE.to_owned());
        }
    }
    let (command, decoupled) = text_edit_command(
        host.core_mut(),
        CommandKind::EditText,
        content_id,
        page,
        plan.new_content,
        prior,
        &mut plan.report.disclosures,
    )
    .map_err(|e| commit_failed(e.to_string()))?;
    if let Some(d) = decoupled {
        plan.report.content_object = d.content_object;
        plan.report.extra_objects_emptied = d.emptied;
    }
    apply::commit(host, command);
    host.take_structure_notes(&mut plan.report.disclosures);
    Ok(plan.report)
}

fn edit_text_in_form<H: TextHost>(
    host: &mut H,
    page: &Page,
    req: &EditRequest,
    opts: &EditOptions,
    page_error: Option<EditError>,
) -> Result<EditReport, EditError> {
    let scan = forms::scan_page_forms(&host.core().view(), page);
    let mut map = forms::invocation_map(&host.core().view());
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut first_locational = page_error;
    // The SEARCH runs in the loop; the COMMIT happens once, after it
    // (`tools/check-one-commit-per-command.py`).
    let mut found: Option<FormEditParts> = None;
    for form in scan.forms {
        if let EditTarget::Form { object } = req.target
            && form.id.num != object
        {
            continue;
        }
        if !seen.insert(form.id.num) {
            continue;
        }
        // The SESSION view, so a second edit to the same form composes on top
        // of the first. A staged form stream carries no `/Filter` (see
        // `make_form_stream`), so the decode inside `from_form` is a no-op on
        // it and the raw staged bytes come back verbatim.
        let Ok(stream) =
            pdfcer_model::content::ContentStream::from_form(&host.core().view(), form.id)
        else {
            continue;
        };
        let invocations = map.remove(&form.id.num).unwrap_or_default();
        let form_id = form.id;
        let form_dict = form.dict.clone();
        let target = EditPlanTarget::form(form, invocations);
        match plan_edit_target(&host.core().view(), &target, &stream, req, opts) {
            Ok(plan) => {
                found = Some(form_plan_parts(host.core_mut(), form_id, form_dict, plan)?);
                break;
            }
            Err(e) if is_locational_error(&e) => {
                if first_locational.is_none() {
                    first_locational = Some(e);
                }
            }
            Err(e) => return Err(e),
        }
    }
    let Some((form_id, form_dict, new_content, report, writes)) = found else {
        return Err(first_locational.unwrap_or_else(|| EditError::no_match(req.find.clone())));
    };
    let mut command = form_edit_command(
        host.core_mut(),
        CommandKind::EditText,
        form_id,
        &form_dict,
        new_content,
    );
    command.objects.extend(writes);
    apply::commit(host, command);
    Ok(report)
}

fn form_plan_parts(
    core: &mut SessionCore,
    form_id: ObjId,
    mut form_dict: Dict,
    mut plan: EditPlan,
) -> Result<FormEditParts, EditError> {
    let mut writes = revisions(core, std::mem::take(&mut plan.font_writes))?;
    if let Some(created) = plan.created_font.take() {
        let notes = &mut plan.report.disclosures;
        writes.extend(form_fallback_writes(
            core,
            form_id,
            &mut form_dict,
            &created,
            notes,
        )?);
    }
    Ok((form_id, form_dict, plan.new_content, plan.report, writes))
}
