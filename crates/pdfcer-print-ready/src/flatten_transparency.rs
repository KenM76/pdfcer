//! Replace a page's transparent painting with an opaque drawing of how it
//! composites (ISO 32000-2 §11).
//!
//! The drawing comes from an injected [`TransparencyFlattener`]; this file
//! writes it. In [`FlattenMode::Overlay`] the page keeps its content and
//! the transparency that content selects is switched off copy-on-write: an
//! `ExtGState` becomes a direct opaque copy, an image a copy without its
//! soft mask, a form a copy without its `/Group`, so an object another page
//! shares is never changed under it.

use std::collections::BTreeSet;

use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot, PageTreeError};
use pdfcer_preflight::transparency::{
    self, FlattenMode, FlattenOptions, FlattenTransparencyReport, FlattenedPage, PageFlattenReport,
    TransparencyFlattener, TransparencyUse,
};
use pdfcer_preflight::verbs::flatten::{self, Neutral};
use pdfcer_preflight::verbs::{Claims, ObjectNumbersExhausted};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::page_overlay;

/// Why a flatten refused, one for one with the
/// `pdfcer_core::edit::EditError` variants of the same name.
#[derive(Debug, Clone, PartialEq)]
pub enum FlattenFault {
    /// `raster_ppi` is outside [`FlattenOptions::MIN_PPI`]`..=`[`FlattenOptions::MAX_PPI`].
    PpiOutOfRange {
        /// The value asked for.
        ppi: f64,
        /// The smallest accepted.
        min: f64,
        /// The largest accepted.
        max: f64,
    },
    /// A page index past the last page.
    PageOutOfRange {
        /// The index asked for.
        index: usize,
        /// The page count.
        count: usize,
    },
    /// The flattener failed, or named a raster patch the page already uses.
    Failed {
        /// The page index.
        page: usize,
        /// One sentence.
        reason: String,
    },
    /// An object that must be a dictionary is not one.
    NotADictionary {
        /// The object.
        id: ObjId,
        /// The key being written.
        key: &'static str,
    },
    /// The object-number space is full.
    ObjectNumbersExhausted,
    /// The page tree could not be walked.
    PageTree(PageTreeError),
}

impl From<ObjectNumbersExhausted> for FlattenFault {
    fn from(_: ObjectNumbersExhausted) -> Self {
        Self::ObjectNumbersExhausted
    }
}

impl From<PageTreeError> for FlattenFault {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

/// A session transparency flattening runs on.
pub trait FlattenHost: SessionHost + Sized {
    /// The host's error; [`FlattenFault`] converts into it.
    type Error: From<FlattenFault>;

    /// The refusals every document-wide flatten shares: encryption,
    /// certification, and suppressed objects an new object would expose.
    ///
    /// # Errors
    ///
    /// The host's refusal.
    fn flatten_guards(&self) -> Result<(), Self::Error>;
}

/// One page to write: index, page object, the scan, the drawing.
type Plan = (usize, ObjId, TransparencyUse, FlattenedPage);

/// Flatten transparency on `pages` (0-based) as one undo entry,
/// [`CommandKind::FlattenTransparency`]. A page whose content uses none is
/// untouched and reported with `mode: None`; every page is read and
/// flattened before the first write, so a failure writes nothing.
///
/// # Errors
///
/// [`FlattenHost::flatten_guards`]' refusals and every [`FlattenFault`].
pub fn flatten_transparency<H: FlattenHost>(
    host: &mut H,
    pages: &[usize],
    options: &FlattenOptions,
    flattener: &dyn TransparencyFlattener,
) -> Result<FlattenTransparencyReport, H::Error> {
    host.flatten_guards()?;
    let ppi = options.raster_ppi;
    if !(FlattenOptions::MIN_PPI..=FlattenOptions::MAX_PPI).contains(&ppi) {
        return Err(FlattenFault::PpiOutOfRange {
            ppi,
            min: FlattenOptions::MIN_PPI,
            max: FlattenOptions::MAX_PPI,
        }
        .into());
    }
    let slots = page_tree::page_slots(host.core()).map_err(FlattenFault::from)?;
    let (plans, mut report) = plan_flatten(host.core(), pages, options, flattener, &slots)?;
    if plans.is_empty() {
        report.disclosures = flatten::disclosures(&report, ppi);
        return Ok(report);
    }
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut memo = Neutral::default();
    let mut wrap = None;
    let count = plans.len();
    for (index, page_id, found, flat) in plans {
        write_flattened(
            host,
            page_id,
            &slots,
            &flat,
            &mut memo,
            &mut wrap,
            &mut objects,
        )?;
        report.pages.push(flatten::page_report(index, found, flat));
    }
    report.pages.sort_by_key(|p| {
        pages
            .iter()
            .position(|&i| i == p.page)
            .unwrap_or(usize::MAX)
    });
    report.changed = true;
    report.disclosures = flatten::disclosures(&report, ppi);
    apply::commit(
        host,
        Command {
            kind: CommandKind::FlattenTransparency { pages: count },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(report)
}

/// The read phase: scan each page asked for once, and flatten those whose
/// content uses transparency.
fn plan_flatten(
    core: &pdfcer_session::session::SessionCore,
    pages: &[usize],
    options: &FlattenOptions,
    flattener: &dyn TransparencyFlattener,
    slots: &[PageSlot],
) -> Result<(Vec<Plan>, FlattenTransparencyReport), FlattenFault> {
    let all = page_tree::pages_in(core)?;
    let mut seen = BTreeSet::new();
    let mut wanted = Vec::new();
    for &index in pages {
        let page = all.get(index).ok_or(FlattenFault::PageOutOfRange {
            index,
            count: all.len(),
        })?;
        if seen.insert(index) {
            wanted.push((index, page));
        }
    }
    let mut report = FlattenTransparencyReport::default();
    let mut plans = Vec::new();
    for (index, page) in wanted {
        let found = transparency::scan_page(core, page);
        if !found.in_page_content() {
            report
                .pages
                .push(PageFlattenReport::untouched(index, found));
            continue;
        }
        let failed = |reason: String| FlattenFault::Failed {
            page: index,
            reason,
        };
        let flat = flattener
            .flatten_page(&core.view(), index, options)
            .map_err(|e| failed(e.to_string()))?;
        if let Some(name) = taken_patch_name(core, page.id, slots, &flat) {
            return Err(failed(format!("the raster name /{name} is already in use")));
        }
        plans.push((index, page.id, found, flat));
    }
    Ok((plans, report))
}

/// A raster patch name an overlay would shadow in the page's `/XObject`
/// resources.
fn taken_patch_name(
    core: &pdfcer_session::session::SessionCore,
    page_id: ObjId,
    slots: &[PageSlot],
    flat: &FlattenedPage,
) -> Option<String> {
    if flat.mode != FlattenMode::Overlay {
        return None;
    }
    let res = page_overlay::effective_resources(core, page_id, slots);
    let xobj = res
        .get(b"XObject")
        .map(|o| core.resolve(o))
        .and_then(Object::as_dict)?;
    flat.images
        .iter()
        .find(|p| xobj.get(p.name.as_bytes()).is_some())
        .map(|p| p.name.clone())
}

/// Write one page's drawing: the content stream, its raster patches, and
/// the page dictionary without `/Group`.
fn write_flattened<H: SessionHost + ?Sized>(
    host: &mut H,
    page_id: ObjId,
    slots: &[PageSlot],
    flat: &FlattenedPage,
    memo: &mut Neutral,
    wrap: &mut Option<page_tree::WrapStreams>,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), FlattenFault> {
    let Some(Object::Dict(page_dict)) = host.core().value(page_id).cloned() else {
        return Err(FlattenFault::NotADictionary {
            id: page_id,
            key: "Contents",
        });
    };
    let mut updated = page_dict;
    updated.remove(b"Group");
    let mut xobjects = Vec::new();
    for patch in &flat.images {
        let id = Claims::new(host).write_patch(patch, objects)?;
        xobjects.push((patch.name.as_bytes().to_vec(), id));
    }
    let content = Claims::new(host).flate_stream(Dict::new(), &flat.content, objects)?;
    match flat.mode {
        FlattenMode::Rebuilt => {
            updated.insert(Name::from(b"Contents"), Object::Reference(content));
            updated.insert(Name::from(b"Resources"), Object::Dict(Dict::new()));
        }
        _ => {
            let core = host.core();
            let res = updated
                .get(b"Resources")
                .map(|o| core.resolve(o))
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_else(|| page_overlay::effective_resources(core, page_id, slots));
            let res = Claims::new(host)
                .neutral_resources(&res, memo, 0, objects)?
                .unwrap_or(res);
            updated.insert(Name::from(b"Resources"), Object::Dict(res));
            page_overlay::append_page_content(
                host.core_mut(),
                &mut updated,
                content,
                wrap,
                objects,
            )
            .ok_or(FlattenFault::ObjectNumbersExhausted)?;
        }
    }
    if !xobjects.is_empty() {
        page_overlay::add_page_xobjects(host.core(), &mut updated, page_id, &xobjects, slots);
    }
    objects.push(host.core().dict_write(page_id, updated));
    Ok(())
}
