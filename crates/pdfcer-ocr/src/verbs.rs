//! The OCR-layer session verbs over the session base (decision 230):
//! guards, per-page planning, the per-page writes and the layer removal.
//!
//! Workspace-internal: `pdfcer_core::edit::TextEditsMut::add_ocr_layer` and
//! `remove_ocr_layer` are one-line delegators onto these, taking any
//! [`SessionHost`](pdfcer_session::apply::SessionHost) so the wrapper's commit hooks run as they always did.
//! The one-commit-per-command rule holds: each verb commits exactly once,
//! after every refusal is behind it.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::authoring::make_raw_stream;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, WrapStreams};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use crate::OcrPage;
use crate::editable::{ImageTarget, OcrOutput};
use crate::layer::{
    OcrLayerError, OcrLayerOptions, OcrLayerPrep, OcrLayerRemoval, OcrLayerReport,
    RegionLayerRemoval, existing_layer_strip, plan_ocr_layer,
};
use crate::marker::{
    LayerStrip, OcrLayerRef, content_stream_ids, contents_without, page_ocr_layers, plan_strip,
};

/// One page's recognised words, as `(page index, words)`.
pub type PageWords<'a> = (usize, &'a OcrPage);

/// The refusals every OCR write makes before any work: encryption,
/// certification, then `/Size`-hidden objects.
fn structural_guards(core: &SessionCore) -> Result<(), OcrLayerError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(OcrLayerError::Encrypted);
    }
    if let Some(permission) = census(&*core.base).structural_refusal() {
        return Err(OcrLayerError::CertificationForbidsChange { permission });
    }
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(OcrLayerError::HiddenObjects { count: suppressed });
    }
    Ok(())
}

/// The structural guards, then a page named twice.
fn layer_guards(core: &SessionCore, pages: &[PageWords<'_>]) -> Result<(), OcrLayerError> {
    structural_guards(core)?;
    let mut seen = BTreeSet::new();
    match pages.iter().find(|(index, _)| !seen.insert(*index)) {
        Some((page_index, _)) => Err(OcrLayerError::DuplicatePage {
            page_index: *page_index,
        }),
        None => Ok(()),
    }
}

type Plans = (Vec<OcrLayerPrep>, Vec<(usize, LayerStrip)>);

/// Plan every page, allocating nothing, so a refusal on any page leaves no
/// burnt numbers or orphaned staged bytes.
fn plan_ocr_pages(
    core: &SessionCore,
    pages: &[PageWords<'_>],
    opts: &OcrLayerOptions,
) -> Result<Plans, OcrLayerError> {
    let page_list = page_tree::pages_in(core).map_err(OcrLayerError::PageTree)?;
    let uses = match opts.output {
        OcrOutput::EditableText(_) => {
            let base_pages = page_tree::pages(&core.base)?;
            crate::redact_image::image_use_census(&core.base, &base_pages)
        }
        _ => BTreeMap::new(),
    };
    let view = core.view();
    let mut preps = Vec::with_capacity(pages.len());
    let mut strips = Vec::with_capacity(pages.len());
    for (page_index, recognised) in pages {
        let page = page_list
            .get(*page_index)
            .ok_or(OcrLayerError::PageIndex(*page_index))?;
        let strip = existing_layer_strip(&view, page, *page_index, opts)?;
        preps.push(plan_ocr_layer(
            page, recognised, opts, &strip, &view, &uses,
        )?);
        strips.push((*page_index, strip));
    }
    Ok((preps, strips))
}

/// Allocate, stage and record one page's writes; the report gains the object
/// numbers.
fn write_ocr_prep(
    core: &mut SessionCore,
    prep: &OcrLayerPrep,
    wrap: &mut Option<WrapStreams>,
    objects: &mut Vec<ObjectWrite>,
) -> Result<OcrLayerReport, OcrLayerError> {
    let content_num = core
        .alloc_number()
        .ok_or(OcrLayerError::ObjectNumbersExhausted)?;
    let font_num = core
        .alloc_number()
        .ok_or(OcrLayerError::ObjectNumbersExhausted)?;
    let content_id = ObjId::new(content_num, 0);
    let font_id = ObjId::new(font_num, 0);
    let mut report = prep.report.clone();
    let clones = write_ocr_images(core, prep, &mut report, objects)?;

    let contents = core
        .finish_overlay(&prep.append, content_id, wrap, objects)
        .ok_or(OcrLayerError::ObjectNumbersExhausted)?;
    let new_page = prep.build_page_dict(contents, font_id, &clones);
    let span = core.stage_bytes(&prep.content_data);
    let page_before = core.value(prep.page_id).cloned();
    objects.push(ObjectWrite {
        id: content_id,
        before: None,
        after: Some(make_raw_stream(span, prep.content_data.len())),
    });
    objects.push(ObjectWrite {
        id: font_id,
        before: None,
        after: Some(prep.font_dict.clone()),
    });
    objects.push(ObjectWrite {
        id: prep.page_id,
        before: page_before,
        after: Some(Object::Dict(new_page)),
    });
    report.content_object = content_num;
    report.font_object = font_num;
    Ok(report)
}

/// Stage each rewritten image: in place, or as a new object when the source
/// is shared. Returns the clones' ids in [`OcrLayerPrep::images`] order.
fn write_ocr_images(
    core: &mut SessionCore,
    prep: &OcrLayerPrep,
    report: &mut OcrLayerReport,
    objects: &mut Vec<ObjectWrite>,
) -> Result<Vec<ObjId>, OcrLayerError> {
    let mut clones = Vec::new();
    for (k, image) in prep.images.iter().enumerate() {
        let (id, before) = match image.target {
            ImageTarget::InPlace(id) => (id, core.value(id).cloned()),
            ImageTarget::Clone => {
                let num = core
                    .alloc_number()
                    .ok_or(OcrLayerError::ObjectNumbersExhausted)?;
                let id = ObjId::new(num, 0);
                clones.push(id);
                (id, None)
            }
        };
        if let Some(r) = report.images_rewritten.get_mut(k) {
            r.image = id.num;
        }
        let span = core.stage_bytes(&image.data);
        objects.push(ObjectWrite {
            id,
            before,
            after: Some(image.staged(span.start)),
        });
    }
    Ok(clones)
}

/// Workspace-internal body of `TextEditsMut::add_ocr_layer`: one
/// `AddOcrLayer` command for every page, committed after every refusal.
///
/// # Errors
///
/// As that verb.
pub fn add_ocr_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    pages: &[PageWords<'_>],
    opts: &OcrLayerOptions,
) -> Result<Vec<OcrLayerReport>, OcrLayerError> {
    if pages.is_empty() {
        return Ok(Vec::new());
    }
    layer_guards(host.core(), pages)?;
    let (preps, strips) = plan_ocr_pages(host.core(), pages, opts)?;
    let removals = ocr_strip_removals(host.core(), &strips)?;

    // Past planning nothing fails except an exhausted object-number space,
    // checked per allocation.
    let mut objects = Vec::with_capacity(preps.len().saturating_mul(3));
    let mut wrap = None;
    let mut reports = Vec::with_capacity(preps.len());
    for prep in &preps {
        reports.push(write_ocr_prep(
            host.core_mut(),
            prep,
            &mut wrap,
            &mut objects,
        )?);
    }

    // THE ONE COMMIT. Outside the loop, deliberately
    // (`tools/check-one-commit-per-command.py`).
    apply::commit(
        host,
        Command {
            kind: CommandKind::AddOcrLayer,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(reports)
}

/// Workspace-internal body of `TextEditsMut::remove_ocr_layer`.
///
/// # Errors
///
/// As that verb.
pub fn remove_ocr_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    layer: &OcrLayerRef,
) -> Result<OcrLayerRemoval, OcrLayerError> {
    structural_guards(host.core())?;
    let (page_id, new_page, strip, (found_group, region_groups)) =
        ocr_layer_stripped_page(host.core(), layer)?;
    let removals = ocr_strip_removals(host.core(), &[(layer.page_index, strip)])?;
    let before = host.core().value(page_id).cloned();
    apply::commit(
        host,
        Command {
            kind: CommandKind::RemoveOcrLayer,
            objects: vec![ObjectWrite {
                id: page_id,
                before,
                after: Some(Object::Dict(new_page)),
            }],
            removals,
            trailer: None,
        },
    );
    let view = host.core().view();
    let emptied = |g: ObjId| !crate::group::group_in_use(&view, g);
    Ok(OcrLayerRemoval::new(
        found_group,
        found_group.is_some_and(emptied),
        region_groups
            .into_iter()
            .map(|group| RegionLayerRemoval::new(group, emptied(group)))
            .collect(),
    ))
}

/// The page dictionary with `layer` stripped, the strip, and the groups the
/// layer's text was on (whole layer, region groups).
type StrippedPage = (ObjId, Dict, LayerStrip, (Option<ObjId>, Vec<ObjId>));

fn ocr_layer_stripped_page(
    core: &SessionCore,
    layer: &OcrLayerRef,
) -> Result<StrippedPage, OcrLayerError> {
    let not_found = || OcrLayerError::LayerNotFound {
        page_index: layer.page_index,
        content: layer.content,
    };
    let page_list = page_tree::pages_in(core).map_err(OcrLayerError::PageTree)?;
    let page = page_list.get(layer.page_index).ok_or_else(not_found)?;
    let view = core.view();
    let found = page_ocr_layers(&view, page, layer.page_index)
        .into_iter()
        .find(|l| l.content == layer.content)
        .ok_or_else(not_found)?;
    if found.editable {
        return Err(OcrLayerError::EditableLayerPresent {
            page_index: layer.page_index,
        });
    }
    let strip = plan_strip(&view, page, std::slice::from_ref(&found));
    let mut new_page = core.resolved(page.id).as_dict().cloned().ok_or_else(|| {
        OcrLayerError::Unsupported("the page object is not a dictionary".to_owned())
    })?;
    match contents_without(&view, new_page.get(b"Contents"), &strip.contents) {
        Some(c) => new_page.insert(Name::from(b"Contents"), c),
        None => {
            new_page.remove(b"Contents");
        }
    };
    if !strip.font_names.is_empty() {
        // Same §7.7.3.4 recipe as the add: the page's EFFECTIVE resources,
        // written as its own, so an inherited dict is not edited for every
        // sibling page.
        let mut fonts = match page.resources.get(b"Font") {
            Some(o) => core.resolve(o).as_dict().cloned().unwrap_or_default(),
            None => Dict::new(),
        };
        for name in &strip.font_names {
            fonts.remove(name);
        }
        let mut resources = (*page.resources).clone();
        resources.insert(Name::from(b"Font"), Object::Dict(fonts));
        new_page.insert(Name::from(b"Resources"), Object::Dict(resources));
    }
    let groups = crate::group::layer_groups(&view, page, found.content);
    Ok((page.id, new_page, strip, groups))
}

/// The objects a set of layer strips leaves unreferenced: each stripped
/// content stream no *other* page draws, and each stripped font object no
/// other page's `/Font` names. Anything still referenced elsewhere is kept.
fn ocr_strip_removals(
    core: &SessionCore,
    strips: &[(usize, LayerStrip)],
) -> Result<Vec<Removal>, OcrLayerError> {
    if strips.iter().all(|(_, s)| s.is_empty()) {
        return Ok(Vec::new());
    }
    let page_list = page_tree::pages_in(core).map_err(OcrLayerError::PageTree)?;
    let view = core.view();
    let mut candidates: Vec<ObjId> = Vec::new();
    for (page_index, strip) in strips {
        candidates.extend(strip.contents.iter().copied());
        if let Some(page) = page_list.get(*page_index) {
            let fonts = page
                .resources
                .get(b"Font")
                .and_then(|o| core.resolve(o).as_dict());
            for name in &strip.font_names {
                if let Some(Object::Reference(id)) = fonts.and_then(|d| d.get(name)) {
                    candidates.push(*id);
                }
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    let mut in_use: BTreeSet<ObjId> = BTreeSet::new();
    for (i, page) in page_list.iter().enumerate() {
        // A stripped page still holds whatever the strip did not take.
        let strip = strips.iter().find(|(p, _)| *p == i).map(|(_, s)| s);
        in_use.extend(
            content_stream_ids(&view, page)
                .into_iter()
                .filter(|id| strip.is_none_or(|s| !s.contents.contains(id))),
        );
        let fonts = page
            .resources
            .get(b"Font")
            .and_then(|o| core.resolve(o).as_dict());
        if let Some(d) = fonts {
            for (name, v) in d.iter() {
                if let Object::Reference(id) = v
                    && strip.is_none_or(|s| !s.font_names.iter().any(|n| n == name.as_bytes()))
                {
                    in_use.insert(*id);
                }
            }
        }
    }
    Ok(candidates
        .into_iter()
        .filter(|id| !in_use.contains(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect())
}
