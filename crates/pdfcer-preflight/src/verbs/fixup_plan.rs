//! Read-only planning for the preflight fix-up verbs: what a fixup reaches
//! under a scope, and which fixups a profile's findings call for. Nothing
//! here writes; `pdfcer_core::edit::EditSession` runs the steps.

use std::collections::{BTreeMap, BTreeSet};

use crate::vector::{self, ImageSource, Matrix, VectorObject};
use crate::{Finding, FindingTarget, Fixup, FixupScope, FixupStep, PreflightReport, Profile};
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::pages_in;
use pdfcer_model::view::DocumentView;

/// What a fixup reaches, resolved before anything is written (a later
/// write can shift the object indices findings carry).
pub struct Reach {
    /// 0-based pages for a page-scoped verb; `Err` when the scope holds
    /// nothing a fixup can answer.
    pub pages: Result<Vec<usize>, String>,
    /// For a narrowed downsample: the image XObjects the findings point at,
    /// and what they pointed at that cannot be resampled. `None`: every image.
    pub images: Option<(BTreeSet<ObjId>, Vec<String>)>,
    /// Whether the scope is narrower than the whole document.
    pub narrowed: bool,
}

/// One planned profile fixup: the fixup, its reach, and the rules that asked
/// for it.
pub type PlannedFixup = (Fixup, Reach, Vec<String>);

/// Resolve what `fixup` reaches under `scope`, reading only.
pub fn fixup_reach(view: &DocumentView<'_>, fixup: &Fixup, scope: &FixupScope<'_>) -> Reach {
    let all = pages_in(view.graph()).map_or(0, |p| p.len());
    let Some(findings) = scope.findings() else {
        return Reach {
            pages: Ok((0..all).collect()),
            images: None,
            narrowed: false,
        };
    };
    if findings.is_empty() {
        return Reach {
            pages: Err("the scope holds no violation a fixup can answer".into()),
            images: None,
            narrowed: true,
        };
    }
    let pages = if findings.iter().any(|f| f.page.is_none()) {
        (0..all).collect()
    } else {
        let set: BTreeSet<usize> = findings
            .iter()
            .filter_map(|f| f.page)
            .map(|p| p - 1)
            .collect();
        set.into_iter().collect()
    };
    let images =
        matches!(fixup, Fixup::DownsampleImages { .. }).then(|| finding_images(view, &findings));
    Reach {
        pages: Ok(pages),
        images,
        narrowed: true,
    }
}

/// The fixups of every rule of `profile` that has a violation in `report`,
/// in profile order, each with its reach and the rules that asked for it; and
/// an unavailable `none` step for each rule with violations and no fixup.
/// `reach` resolves one fixup's reach, called once per distinct fixup.
pub fn plan_profile_fixups(
    profile: &Profile,
    report: &PreflightReport,
    suggest: bool,
    mut reach: impl FnMut(&Fixup, &FixupScope<'_>) -> Reach,
) -> (Vec<PlannedFixup>, Vec<FixupStep>) {
    let mut planned: Vec<PlannedFixup> = Vec::new();
    let mut none = Vec::new();
    for rule in &profile.rules {
        let scope = FixupScope::Rule {
            rule_id: &rule.id,
            findings: &report.findings,
        };
        let hits = scope.findings().map_or(0, |f| f.len());
        if hits == 0 {
            continue;
        }
        let mut fixups = rule.fixups.clone();
        if fixups.is_empty() && suggest {
            fixups.extend(Fixup::suggested(&rule.check));
        }
        if fixups.is_empty() {
            none.push(FixupStep::new("none", Some(&rule.id)).unavailable(format!(
                "{hits} violation(s) of rule {} were not fixed: it names no fixup{}.",
                rule.id,
                if suggest {
                    " and pdfcer suggests none"
                } else {
                    ""
                }
            )));
            continue;
        }
        for fixup in fixups {
            if let Some(p) = planned.iter_mut().find(|p| p.0 == fixup) {
                p.2.push(rule.id.clone());
                continue;
            }
            let r = reach(&fixup, &scope);
            planned.push((fixup, r, vec![rule.id.clone()]));
        }
    }
    (planned, none)
}

/// The image XObjects `findings` point at, and a sentence for each one
/// that points at something a downsample cannot reach.
fn finding_images(
    view: &DocumentView<'_>,
    findings: &[&Finding],
) -> (BTreeSet<ObjId>, Vec<String>) {
    let pages = pages_in(view.graph()).unwrap_or_default();
    let mut decomposed = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let mut not_done = Vec::new();
    for f in findings {
        let index = match f.target {
            FindingTarget::Image(id) => {
                ids.insert(id);
                continue;
            }
            FindingTarget::PageObject(i) => (i, false),
            FindingTarget::FormLeaf(i) => (i, true),
            _ => {
                not_done.push(format!("{}: it is not about an image.", where_(f)));
                continue;
            }
        };
        let Some((n, page)) = f
            .page
            .and_then(|n| Some((n, pages.get(n.checked_sub(1)?)?)))
        else {
            not_done.push(format!("{}: its page could not be found.", where_(f)));
            continue;
        };
        let objs = decomposed
            .entry(n)
            .or_insert_with(|| vector::decompose_page(view, page, Matrix::IDENTITY));
        let object = objs.as_ref().ok().and_then(|o| match index {
            (i, false) => o.objects.get(i),
            (i, true) => o.leaves.get(i).map(|l| &l.object),
        });
        match object {
            Some(VectorObject::Image(img)) if img.source == ImageSource::XObject => {
                match img.xobject {
                    Some(id) => {
                        ids.insert(id);
                    }
                    None => not_done.push(format!(
                        "{}: the image is a direct stream with no object of its own.",
                        where_(f)
                    )),
                }
            }
            Some(VectorObject::Image(img)) if img.source == ImageSource::Inline => not_done.push(
                format!("{}: an inline image cannot be resampled.", where_(f)),
            ),
            _ => not_done.push(format!(
                "{}: the image it points at is no longer there.",
                where_(f)
            )),
        }
    }
    (ids, not_done)
}

/// `Page 3 (rule-id)` for a finding.
fn where_(f: &Finding) -> String {
    match f.page {
        Some(n) => format!("Page {n} ({})", f.rule_id),
        None => format!("Document ({})", f.rule_id),
    }
}
