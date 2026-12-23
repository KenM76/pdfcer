//! Widening hairlines: every stroke below a minimum printed width is raised,
//! in its own user space, to exactly the minimum (ISO 32000-2 §8.4.3.2).

use pdfcer_model::page_tree;
use pdfcer_session::apply;
use pdfcer_session::kind::CommandKind;
use pdfcer_vector::outcome::{FormExtras, FormSurgeryOutcome};
use pdfcer_vector::verbs::ObjectEditError;
use pdfcer_vector::verbs::form_paint::wrap_leaves;
use pdfcer_vector::verbs::host::ObjectHost;
use pdfcer_vector::verbs::surgery::{guard, page_objects};
use pdfcer_vector::{StrokeStyle, StrokeUnits, VectorEditError, VectorObject};

use super::conversion_txn::UndoGroupHost;
use crate::FindingTarget;
use crate::hairlines::{HAIRLINES_NOT_COVERED, Hairline, hairlines_in};

/// What a hairline fix changed.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct HairlineFixReport {
    /// Strokes widened: page objects plus form leaves, a form's stroke counted
    /// once per invocation it was widened through.
    pub changed: usize,
    /// How many of [`Self::changed`] had line width 0.
    pub zero_width: usize,
    /// `(page index, strokes widened)` for each page with a change, 0-based.
    pub per_page: Vec<(usize, usize)>,
    /// Each form XObject rewritten and how far that one edit reaches.
    pub forms: Vec<FormSurgeryOutcome>,
    /// `(page index, reason)` for each page whose content could not be read
    /// or rewritten; nothing on it changed.
    pub skipped: Vec<(usize, String)>,
    /// What a shell must show: always [`HAIRLINES_NOT_COVERED`], and, when
    /// anything changed, that the widened strokes' lineweights moved.
    pub disclosures: Vec<String>,
}

/// The session a hairline fix runs on; its error renders a skipped page's
/// reason.
pub trait HairlineFixHost: ObjectHost + UndoGroupHost {
    /// The session's error; the object verbs' refusals convert into it.
    type Error: From<ObjectEditError> + std::fmt::Display;
}

/// Widen every stroke on `pages` (0-based; duplicates ignored) that prints
/// thinner than `min_width_pt` points along its thinnest axis, or has line
/// width 0, so it prints exactly `min_width_pt` wide. The whole run is one
/// undo step.
///
/// # Errors
///
/// An invalid minimum, a page out of range, or a refused encryption or
/// certification gate. A page whose content cannot be read is reported in
/// [`HairlineFixReport::skipped`] instead.
pub fn fix_hairlines<H: HairlineFixHost>(
    host: &mut H,
    pages: &[usize],
    min_width_pt: f64,
) -> Result<HairlineFixReport, H::Error> {
    if !(min_width_pt.is_finite() && min_width_pt > 0.0) {
        return Err(ObjectEditError::from(VectorEditError::InvalidStrokeStyle {
            reason: "the minimum width must be a positive number of points",
        })
        .into());
    }
    guard(host.core())?;
    let count = page_tree::pages_in(host.core())
        .map_err(ObjectEditError::from)?
        .len();
    let mut wanted: Vec<usize> = pages.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    if let Some(&index) = wanted.iter().find(|&&p| p >= count) {
        return Err(ObjectEditError::PageOutOfRange { index, count }.into());
    }
    let mut report = HairlineFixReport::default();
    host.grouped(CommandKind::FixHairlines, |s| {
        for &page in &wanted {
            match fix_page_hairlines(s, page, min_width_pt, &mut report) {
                Ok(0) => {}
                Ok(n) => report.per_page.push((page, n)),
                Err(ObjectEditError::VectorEditNoContents { .. }) => {}
                Err(e) => report.skipped.push((page, H::Error::from(e).to_string())),
            }
        }
    });
    report.disclosures.push(HAIRLINES_NOT_COVERED.to_owned());
    if report.changed > 0 {
        report.disclosures.push(format!(
            "{} stroke(s) widened to {min_width_pt} pt ({} of width 0); any pdf \
             dimensions among them now print at the new lineweight",
            report.changed, report.zero_width
        ));
    }
    Ok(report)
}

/// Widen one page's hairlines: its own objects in one command, then each
/// form invocation in one command each. Returns how many strokes changed.
fn fix_page_hairlines<H: HairlineFixHost>(
    host: &mut H,
    page_index: usize,
    min: f64,
    report: &mut HairlineFixReport,
) -> Result<usize, ObjectEditError> {
    let objs = page_objects::<H, ObjectEditError>(host, page_index)?;
    let top: Vec<Hairline> = hairlines_in(&objs, min)
        .into_iter()
        .filter(|h| matches!(h.target, FindingTarget::PageObject(_)))
        .collect();
    let mut changed: usize = 0;
    if !top.is_empty() {
        widen_page_objects(host, page_index, &top, min, report)?;
        changed = changed.saturating_add(top.len());
    }
    // Every pass widens one invocation, so it cannot be thin again; the
    // bound guards a planner that leaves a stroke unchanged.
    let bound =
        invocation_count(&*page_objects::<H, ObjectEditError>(host, page_index)?).saturating_add(1);
    for _ in 0..bound {
        let objs = page_objects::<H, ObjectEditError>(host, page_index)?;
        let group = first_thin_invocation(&objs, min);
        if group.is_empty() {
            break;
        }
        let leaves: Vec<usize> = group.iter().map(|(i, _)| *i).collect();
        let scales: Vec<f64> = group.iter().map(|(_, h)| h.axis_scale).collect();
        let outcome = wrap_leaves::<H, ObjectEditError>(
            host,
            CommandKind::FixHairlines,
            page_index,
            &leaves,
            FormExtras::default(),
            |stream, objs| {
                pdfcer_vector::style_wrap::style::wrap_styled(
                    stream,
                    objs,
                    &style(min),
                    None,
                    &scales,
                )
            },
        )?;
        report.zero_width = report
            .zero_width
            .saturating_add(group.iter().filter(|(_, h)| h.zero_width).count());
        report.changed = report.changed.saturating_add(group.len());
        changed = changed.saturating_add(group.len());
        report.forms.push(outcome);
    }
    Ok(changed)
}

/// Wrap the page's own thin strokes, as one command.
fn widen_page_objects<H: HairlineFixHost>(
    host: &mut H,
    page_index: usize,
    thin: &[Hairline],
    min: f64,
    report: &mut HairlineFixReport,
) -> Result<(), ObjectEditError> {
    let pages = page_tree::pages_in(host.core())?;
    let count = pages.len();
    let page = pages
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count,
        })?;
    let content_id = *page
        .contents
        .first()
        .ok_or(ObjectEditError::VectorEditNoContents { page_index })?;
    let (stream, model) = host
        .page_content_and_objects(page)
        .map_err(ObjectEditError::VectorEditContent)?;
    let objs: Vec<&VectorObject> = thin
        .iter()
        .filter_map(|h| match h.target {
            FindingTarget::PageObject(i) => model.objects.get(i),
            _ => None,
        })
        .collect();
    let scales: Vec<f64> = thin.iter().map(|h| h.axis_scale).collect();
    let planned =
        pdfcer_vector::style_wrap::style::wrap_styled(&stream, &objs, &style(min), None, &scales)?;
    let mut disclosures = Vec::new();
    let command = host.page_edit_command(
        CommandKind::FixHairlines,
        content_id,
        page,
        planned.content,
        &mut disclosures,
    )?;
    apply::commit(host, command);
    report.changed = report.changed.saturating_add(thin.len());
    report.zero_width = report
        .zero_width
        .saturating_add(thin.iter().filter(|h| h.zero_width).count());
    report.disclosures.extend(disclosures);
    Ok(())
}

/// A width of `min` points along the axis each stroke's scale names.
fn style(min: f64) -> StrokeStyle {
    StrokeStyle {
        width: Some(min),
        units: StrokeUnits::Page,
        ..StrokeStyle::default()
    }
}

/// How many distinct `(form, placement)` invocations the page's leaves hold.
fn invocation_count(objs: &pdfcer_vector::PageObjects) -> usize {
    let mut keys: Vec<_> = objs
        .leaves
        .iter()
        .filter_map(|l| l.containment.last().map(|f| (*f, l.placement)))
        .collect();
    keys.dedup();
    keys.len()
}

/// The thin leaves of the first invocation that has any, as
/// `(leaf index, hairline)`.
fn first_thin_invocation(objs: &pdfcer_vector::PageObjects, min: f64) -> Vec<(usize, Hairline)> {
    let mut key = None;
    let mut out = Vec::new();
    for h in hairlines_in(objs, min) {
        let FindingTarget::FormLeaf(i) = h.target else {
            continue;
        };
        let Some(leaf) = objs.leaves.get(i) else {
            continue;
        };
        let Some(&form) = leaf.containment.last() else {
            continue;
        };
        let k = (form, leaf.placement);
        if *key.get_or_insert(k) == k {
            out.push((i, h));
        }
    }
    out
}
