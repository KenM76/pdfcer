//! Restyling text and reflowing a text block.

use std::collections::BTreeSet;

use pdfcer_model::content::ContentStream;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_session::apply;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::fontwrites::{bind_alpha_writes, bind_form_alpha_writes, font_resource_writes};
use super::host::TextHost;
use super::splice::{alloc_number, form_edit_command, text_edit_command};
use crate::addtext::bind_font_resource;
use crate::cause::UnsupportedCause;
use crate::edit::{EditPlanTarget, EditTarget};
use crate::format::{
    CreatedFont, FormatError, FormatOptions, FormatReport, FormatRequest,
    is_locational_format_error, plan_format, plan_format_on,
};
use crate::forms;
use crate::opacity::CreatedAlpha;
use crate::reflow::ReflowRequest;
use crate::reflow_apply::{ReflowApplyError, ReflowApplyReport, plan_reflow_from_doc};

type FormatFormHit = (
    ObjId,
    Dict,
    Vec<u8>,
    FormatReport,
    Option<CreatedFont>,
    Vec<CreatedAlpha>,
);

/// Restyle a run, on the page's own content or, failing that, in a form
/// XObject the page draws.
pub fn format_text<H: TextHost>(
    host: &mut H,
    req: &FormatRequest,
    opts: &FormatOptions,
) -> Result<FormatReport, FormatError> {
    // The pre-checks `plan_format` assumes (mirrors the free `set_format`): a
    // no-op request and encryption are refused before any surgery.
    // `FormatRequest::is_empty` is the one emptiness predicate, shared with
    // the free function so a new operation field cannot become a phantom
    // `NoOp` on one path only.
    if req.is_empty() {
        return Err(FormatError::NoOp);
    }
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(FormatError::Encrypted);
    }
    let pages = page_tree::pages_in(host.core())?;
    let page = pages
        .get(req.page_index)
        .ok_or(FormatError::PageIndex(req.page_index))?
        .clone();

    // The page's own `/Contents` first, reading the session's ALREADY-EDITED
    // raw stream so sequential format edits accumulate.
    let mut page_attempt = if matches!(req.target, EditTarget::Auto | EditTarget::PageContents) {
        match page.contents.first().copied() {
            Some(content_id) => {
                let stream = ContentStream::from_page(&host.core().view(), &page)
                    .map_err(FormatError::Content)?;
                match plan_format(&host.core().view(), &page, &stream, req, opts) {
                    Ok(plan) => return commit_page_format(host, content_id, &page, plan),
                    Err(e) => Some(e),
                }
            }
            None => None,
        }
    } else {
        None
    };
    if let Some(e) = page_attempt {
        if is_locational_format_error(&e) {
            page_attempt = Some(e);
        } else {
            return Err(e);
        }
    }
    if matches!(req.target, EditTarget::PageContents) {
        return Err(page_attempt
            .unwrap_or_else(|| FormatError::Unsupported("the page has no /Contents".to_owned())));
    }

    format_text_in_form(host, &page, req, opts, page_attempt)
}

fn commit_page_format<H: TextHost>(
    host: &mut H,
    content_id: ObjId,
    page: &Page,
    plan: crate::format::FormatPlan,
) -> Result<FormatReport, FormatError> {
    let mut report = plan.report;
    let mut prior = Vec::new();
    // The plan may require a `/Font` resource that does not exist yet. It goes
    // into the SAME command, so one undo removes both the restyle and the
    // resource it needed.
    if let Some(created) = plan.created_font {
        let (writes, shared) = font_resource_writes(host.core_mut(), page.id, true, &created)
            .map_err(|e| {
                // The only realistic failure is object-number exhaustion;
                // named because "this document cannot take another object" is
                // actionable and "the font change failed" is not.
                FormatError::Unsupported(format!(
                    "the new font resource could not be allocated: {e}"
                ))
            })?;
        prior = writes;
        if shared {
            report.disclosures.push(
                "font: this page's /Resources is an object SHARED with \
                 other pages, so the new font resource is visible to \
                 them too. It is unreferenced there and changes nothing \
                 about how they render -- pdfcer patches the shared \
                 dictionary rather than cloning it, because cloning \
                 would silently restructure the document as a side \
                 effect of a restyle."
                    .to_owned(),
            );
        }
    }
    bind_alpha_writes(
        host.core(),
        &mut prior,
        page.id,
        true,
        &plan.created_alphas,
        &mut report.disclosures,
    );
    let (command, decoupled) = text_edit_command(
        host.core_mut(),
        CommandKind::FormatText,
        content_id,
        page,
        plan.new_content,
        prior,
        &mut report.disclosures,
    )
    .map_err(|e| FormatError::Unsupported(e.to_string()))?;
    if let Some(d) = decoupled {
        report.content_object = d.content_object;
        report.extra_objects_emptied = d.emptied;
    }
    apply::commit(host, command);
    host.take_structure_notes(&mut report.disclosures);
    Ok(report)
}

fn format_text_in_form<H: TextHost>(
    host: &mut H,
    page: &Page,
    req: &FormatRequest,
    opts: &FormatOptions,
    page_error: Option<FormatError>,
) -> Result<FormatReport, FormatError> {
    let scan = forms::scan_page_forms(&host.core().view(), page);
    let mut map = forms::invocation_map(&host.core().view());
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut first_locational = page_error;
    let mut found: Option<FormatFormHit> = None;
    for form in scan.forms {
        if let EditTarget::Form { object } = req.target
            && form.id.num != object
        {
            continue;
        }
        if !seen.insert(form.id.num) {
            continue;
        }
        let Ok(stream) = ContentStream::from_form(&host.core().view(), form.id) else {
            continue;
        };
        let invocations = map.remove(&form.id.num).unwrap_or_default();
        let form_id = form.id;
        let form_dict = form.dict.clone();
        let target = EditPlanTarget::form(form, invocations);
        match plan_format_on(&host.core().view(), &target, &stream, req, opts) {
            Ok(plan) => {
                found = Some((
                    form_id,
                    form_dict,
                    plan.new_content,
                    plan.report,
                    plan.created_font,
                    plan.created_alphas,
                ));
                break;
            }
            Err(e) if is_locational_format_error(&e) => {
                if first_locational.is_none() {
                    first_locational = Some(e);
                }
            }
            Err(e) => return Err(e),
        }
    }
    let Some((form_id, mut form_dict, new_content, mut report, created, alphas)) = found else {
        return Err(first_locational.unwrap_or_else(|| FormatError::NoMatch(req.find.clone())));
    };
    // The resource is bound BEFORE the stream is built, so the command
    // serialises the already patched dictionary. Building the stream first and
    // patching after would put two writes for one object id in one command,
    // where the later silently wins.
    //
    // `may_inherit` is FALSE: a form XObject carries its own `/Resources`
    // (ISO 32000-1 8.10.1) and has no `/Parent` chain to inherit one from.
    let extra = bind_form_resources(host, form_id, &mut form_dict, created, &alphas, &mut report)?;
    let mut command = form_edit_command(
        host.core_mut(),
        CommandKind::FormatText,
        form_id,
        &form_dict,
        new_content,
    );
    command.objects.extend(extra);
    apply::commit(host, command);
    host.take_structure_notes(&mut report.disclosures);
    Ok(report)
}

/// Bind a form restyle's new font and opacity resources into the form's own
/// `/Resources`, returning the writes beside the form's stream.
fn bind_form_resources<H: TextHost>(
    host: &mut H,
    form_id: ObjId,
    form_dict: &mut Dict,
    created: Option<CreatedFont>,
    alphas: &[CreatedAlpha],
    report: &mut FormatReport,
) -> Result<Vec<ObjectWrite>, FormatError> {
    let mut extra: Vec<ObjectWrite> = Vec::new();
    if let Some(created) = created {
        bind_created_font(host, form_id, form_dict, &created, &mut extra, report)?;
    }
    bind_form_alpha_writes(
        host.core(),
        &mut extra,
        form_id,
        form_dict,
        alphas,
        &mut report.disclosures,
    );
    Ok(extra)
}

/// Allocate and bind the font a form restyle created into the form's own
/// `/Resources`, folding the form's patched dictionary into `form_dict`.
fn bind_created_font<H: TextHost>(
    host: &mut H,
    form_id: ObjId,
    form_dict: &mut Dict,
    created: &CreatedFont,
    extra: &mut Vec<ObjectWrite>,
    report: &mut FormatReport,
) -> Result<(), FormatError> {
    let core = host.core_mut();
    let font_id = ObjId::new(
        alloc_number(core).map_err(|e| FormatError::Unsupported(format!("{e}")))?,
        0,
    );
    for _ in 1..created.object_count() {
        alloc_number(core).map_err(|e| FormatError::Unsupported(format!("{e}")))?;
    }
    let (font, rest) = created
        .build(font_id, |bytes| core.stage_bytes(bytes))
        .map_err(FormatError::Unsupported)?;
    let (mut objects, shared) =
        bind_font_resource(&*core, form_id, false, &created.key, font_id, font);
    objects.extend(rest);
    for (id, value) in objects {
        if id == form_id {
            // The binder returned the FORM'S OWN dictionary, patched, which
            // happens whenever the form's `/Resources` is a direct value. It
            // must NOT be written as a plain dictionary: a form XObject is a
            // STREAM, and a bare dict for its id would replace the whole form
            // with something that has no content. It is also the id the
            // command is about to write, so it is fed into the stream rebuild
            // instead of appended beside it.
            if let Object::Dict(d) = value {
                *form_dict = d;
            }
            continue;
        }
        extra.push(ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(value),
        });
    }
    if shared {
        report.disclosures.push(
            "font: the new font resource was added to a FORM XObject's /Resources. If \
             that form is drawn in more than one place, every one of them shares this \
             dictionary -- the entry is unreferenced except by the run that was \
             restyled, so nothing else changes how it draws."
                .to_owned(),
        );
    }
    Ok(())
}

/// Reflow one recognised block on a page, writing the page's content back.
pub fn reflow_block<H: TextHost>(
    host: &mut H,
    page_index: usize,
    block_index: usize,
    req: &ReflowRequest,
) -> Result<ReflowApplyReport, ReflowApplyError> {
    use ReflowApplyError as RErr;

    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(RErr::Encrypted);
    }
    let pages = page_tree::pages_in(host.core())?;
    let page = pages.get(page_index).ok_or(RErr::PageIndex(page_index))?;
    let content_id = *page
        .contents
        .first()
        .ok_or(RErr::Unsupported(UnsupportedCause::NoContents))?;

    // The planner reads the SESSION VIEW, and `ContentStream::from_page`
    // concatenates every `/Contents` entry, so text appended this session is
    // in the plan's source and survives the consolidation.
    let mut plan = plan_reflow_from_doc(&host.core().view(), page_index, block_index, req)?;
    let kind = CommandKind::ReflowBlock {
        lines_before: plan.report.lines_before,
        lines_after: plan.report.lines_after,
    };
    let (command, decoupled) = text_edit_command(
        host.core_mut(),
        kind,
        content_id,
        page,
        plan.new_content,
        Vec::new(),
        &mut plan.report.disclosures,
    )
    .map_err(|e| {
        RErr::Unsupported(UnsupportedCause::CommitFailed {
            detail: e.to_string(),
        })
    })?;
    if let Some(d) = decoupled {
        plan.report.content_object = d.content_object;
        plan.report.extra_objects_emptied = d.emptied;
    }
    apply::commit(host, command);
    Ok(plan.report)
}
