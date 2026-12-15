//! Adding new text to a page, and placing text on new pages.

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::document::Document;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_session::apply;
use pdfcer_session::fold;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::host::TextHost;
use crate::addtext::{
    AddTextError, AddTextPrep, AddTextReport, AddTextRequest, embedded_font_objects, plan_add_text,
    refuse_if_certification_forbids, with_file_unique_tag,
};
use crate::placetext::{self, PagePlan, PageTemplate, PlaceTextError, PlaceTextReport};

/// Add a NEW single-line text run to a page as one `AddText` command.
///
/// Plans against the session's current page dict and resources through the
/// shared planner, then writes the new content stream, the font objects and
/// the modified page dict as one undo entry. The marks the request carries
/// (layer, hand signature, OCR layer) wrap the new content after the commit.
///
/// # Errors
///
/// An [`AddTextError`] for each refusal the planner or a guard names; nothing
/// is written when one is returned before the commit.
pub fn add_text<H: TextHost>(
    host: &mut H,
    req: &AddTextRequest,
) -> Result<AddTextReport, AddTextError> {
    // Guards mirror the free function and `add_markup`, in the SAME order
    // (encryption → certification → /Size-hides-objects): each is a named
    // refusal made before any work.
    refuse_unaddable(host.core())?;

    // Plan against the SESSION overlay (session-aware page dict + resources),
    // then drop the immutable graph borrow before mutating.
    let retagged = with_file_unique_tag(req, &host.core().view());
    let req = retagged.as_ref().unwrap_or(req);
    let prep = plan_on_session(host.core(), req)?;

    let marked = host.snapshot_marks(req)?;
    let (objects, content_num, font_num) = stage_writes(host.core_mut(), &prep)?;
    apply::commit(
        host,
        Command {
            kind: CommandKind::AddText,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    if let Some(snapshot) = &marked {
        host.apply_marks(req, snapshot)?;
    }

    let mut report = prep.report;
    report.content_object = content_num;
    report.font_object = font_num;
    Ok(report)
}

fn refuse_unaddable(core: &SessionCore) -> Result<(), AddTextError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(AddTextError::Encrypted);
    }
    // An enforced-DocMDP certification forbids adding page content
    // (ISO 32000-1 §12.8.4 Table 258). The shared guard keeps the GUI and CLI
    // paths in lockstep, so neither entry can add page content to an
    // enforced-certified document unguarded.
    refuse_if_certification_forbids(core)?;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AddTextError::HiddenObjects { count: suppressed });
    }
    Ok(())
}

fn plan_on_session(core: &SessionCore, req: &AddTextRequest) -> Result<AddTextPrep, AddTextError> {
    let pages = page_tree::pages_in(core)?;
    let page = pages
        .get(req.page_index)
        .ok_or(AddTextError::PageIndex(req.page_index))?;
    plan_add_text(req, page, &core.view())
}

/// The command's writes: the new content stream, the font objects and the
/// modified page dict, with the object numbers they were given.
fn stage_writes(
    core: &mut SessionCore,
    prep: &AddTextPrep,
) -> Result<(Vec<ObjectWrite>, u32, u32), AddTextError> {
    let content_num = core
        .alloc_number()
        .ok_or(AddTextError::ObjectNumbersExhausted)?;
    let font_num = core
        .alloc_number()
        .ok_or(AddTextError::ObjectNumbersExhausted)?;
    let content_id = ObjId::new(content_num, 0);
    let font_id = ObjId::new(font_num, 0);

    let content_len = prep.content_data.len();
    let span = core.stage_bytes(&prep.content_data);
    let content_stream = pdfcer_model::authoring::make_raw_stream(span, content_len);
    let page_before = core.value(prep.page_id).cloned();

    let font_objects = match prep.embed.as_ref() {
        None => vec![(font_id, prep.font_dict.clone())],
        Some(plan) => {
            // An embedded face is five objects, not one: the content's
            // two-byte CIDs only address the right glyphs under the `/Type0`
            // subset. After the embed's four numbers, which must follow
            // `font_id`.
            for _ in 0..4 {
                core.alloc_number()
                    .ok_or(AddTextError::ObjectNumbersExhausted)?;
            }
            embedded_font_objects(plan, font_id, |bytes| core.stage_bytes(bytes))?
        }
    };
    let mut objects = vec![ObjectWrite {
        id: content_id,
        before: None,
        after: Some(content_stream),
    }];
    let contents = core
        .finish_overlay(&prep.append, content_id, &mut None, &mut objects)
        .ok_or(AddTextError::ObjectNumbersExhausted)?;
    let new_page = prep.build_page_dict(contents, font_id);
    objects.extend(font_objects.into_iter().map(|(id, obj)| ObjectWrite {
        id,
        before: None,
        after: Some(obj),
    }));
    objects.push(ObjectWrite {
        id: prep.page_id,
        before: page_before,
        after: Some(Object::Dict(new_page)),
    });
    Ok((objects, content_num, font_num))
}

/// Create as many pages as `text` needs, pour it into them, and land the
/// whole thing as one undo entry.
///
/// `resolve` returns the document's current page count and the slot the insert
/// position resolves to against it; `insert` adds the scaffold's pages to the
/// document there. Both are the caller's because the position type and the
/// page-tree error mapping live above this crate.
///
/// # Errors
///
/// A [`PlaceTextError`] naming the refusal. Everything that can refuse does so
/// while planning, before any page exists.
pub fn place_text<H: TextHost>(
    host: &mut H,
    text: &str,
    template: &PageTemplate,
    resolve: impl FnOnce(&H) -> Result<(usize, usize), PlaceTextError>,
    insert: impl FnOnce(&mut H, &Document, &[usize]) -> Result<(), PlaceTextError>,
) -> Result<PlaceTextReport, PlaceTextError> {
    // Plan FIRST. Everything that can refuse refuses here, with nothing
    // created — a refusal after a partial write is not a refusal, and an
    // import is exactly the operation where a partial one is worst.
    let plan = placetext::plan(text, template)?;
    let page_count = plan.pages.len();

    // BEFORE the insert: the slot is defined against the pre-insert document,
    // and `insert_pages` does not return the new ids.
    let (existing, first) = resolve(host)?;
    if existing == 0 {
        return Err(PlaceTextError::NoPageToInsertBeside);
    }

    let scaffold = placetext::blank_document(template.media_box, page_count)?;
    let source_pages: Vec<usize> = (0..page_count).collect();
    insert(host, &scaffold, &source_pages)?;

    let mut report = plan.report;
    report.first_page_index = first;
    // The insert is command #1 of the group. Counted here, incremented per
    // successful `add_text`, and handed to the fold — which counts commands
    // THIS session just pushed and cannot check a miscount, so the number has
    // to come from the loop that made them, never from `page_count`.
    let (commands, overflow) = pour_pages(
        host,
        template,
        &plan.pages,
        (plan.column, plan.leading),
        first,
        &mut report,
    )?;

    report.coalesced = fold::coalesce(host, commands, CommandKind::PlaceText { pages: page_count });
    report.undo_entries = if report.coalesced { 1 } else { commands };
    report_disclosures(&mut report, commands, overflow);
    Ok(report)
}

/// Add each planned page's text; returns the commands pushed so far (the
/// insert included) and the extra disclosures, which `report` does not yet
/// hold.
fn pour_pages<H: TextHost>(
    host: &mut H,
    template: &PageTemplate,
    pages: &[PagePlan],
    (column, leading): (Rect, f64),
    first: usize,
    report: &mut PlaceTextReport,
) -> Result<(usize, Overflow), PlaceTextError> {
    let mut commands = 1usize;
    let mut overflow = Overflow::default();
    for (k, page) in pages.iter().enumerate() {
        // A deliberately blank page: `add_text` would refuse it as
        // `NoWordsToWrap`, and the page is meant to be there.
        if page.text.is_empty() {
            continue;
        }
        // The RESOLVED leading, never `None`. Passing `None` would make the
        // boxed path derive `1.2 x size` per page and disclose that
        // derivation N times; the derivation is one fact about the import,
        // disclosed once, by `plan`.
        let req = AddTextRequest::new(first + k, (0.0, 0.0), page.text.clone())
            .with_font(template.face)
            .with_size(template.size)
            .with_color(template.color)
            .with_box(column.llx, column.lly, column.width(), column.height())
            .with_alignment(template.alignment)
            .with_leading(Some(leading));
        let page_report = add_text(host, &req)?;
        commands += 1;
        report.box_overflow_lines += page_report.box_overflow_lines;
        overflow.page_pt += page_report.page_overflow_pt;
        for d in page_report.disclosures {
            // Deduplicated, and the per-page LAYOUT recap dropped.
            //
            // The face/tagging/resources lines are IDENTICAL on every page, so
            // printing "this run uses a bundled Standard-14 face" eleven times
            // teaches the reader to skip the block that also holds the line
            // that matters — `contains` handles those.
            //
            // The `"boxed add: …"` family is worse than repetitive: it is
            // per-page and therefore reads as CONTRADICTING the import's own
            // totals. A two-page import printed "wrapped to 33 line(s)" and
            // "wrapped to 24 line(s)" beside its own `lines_placed=81`, which
            // an operator has no way to reconcile (the per-page numbers omit
            // blank lines; the import's does not). Every member of that family
            // — the wrap recap, the estimated space, the overlong words, the
            // box and page overflow — is already reported document-level, with
            // correct totals, by `plan` and by the this-check below.
            //
            // The risk this takes, stated rather than hidden: a `"boxed
            // add: "` disclosure added to `addtext` LATER, describing
            // something this report does not cover, would be swallowed here.
            // The guard is `place_text_covers_everything_the_boxed_add_would_say`
            // in `tests/place_text.rs`, which drives the conditions that
            // produce each member of the family and asserts this report says
            // so itself.
            if d.starts_with("boxed add: ") {
                continue;
            }
            if !report.disclosures.contains(&d) && !overflow.extra.contains(&d) {
                overflow.extra.push(d);
            }
        }
    }
    Ok((commands, overflow))
}

/// What the per-page adds left for the import's own disclosures.
#[derive(Default)]
struct Overflow {
    /// Points a page ran past its column, summed over the pages.
    page_pt: f64,
    /// Per-page disclosures the import report does not already carry.
    extra: Vec<String>,
}

fn report_disclosures(report: &mut PlaceTextReport, commands: usize, overflow: Overflow) {
    let Overflow { page_pt, mut extra } = overflow;
    // The this-check, surfaced rather than trusted. The pagination exists to
    // make this impossible; if it ever fires, this module's line-fitting
    // arithmetic and the boxed placement's have diverged, and the operator is
    // the first to find out rather than the last.
    if report.box_overflow_lines > 0 || page_pt > 0.0 {
        extra.push(format!(
            "★ pdfcer's pagination and its text placement disagree: {} line(s) fell outside \
             the column they were paginated into ({page_pt:.2}pt past a page). Every \
             line is still EMITTED as real page content (R76), but the page count is wrong \
             for this input — please report it",
            report.box_overflow_lines
        ));
    }
    if !report.coalesced {
        extra.push(format!(
            "this import is {commands} undo entries, not one: it needed more commands than \
             the {}-deep undo history can group. Every page was still placed — \
             only the grouping failed, so undoing it takes {commands} steps",
            apply::MAX_UNDO_DEPTH
        ));
    }
    report.disclosures.extend(extra);
}
