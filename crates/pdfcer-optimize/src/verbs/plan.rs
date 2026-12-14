//! The session-reading planning and writing steps of an optimize run: plan
//! every stream among a set of ids, and turn a plan's stream rewrites into
//! writes against the session as it stands.

use std::collections::{BTreeMap, BTreeSet};

use super::{copies, matte, may_round, plan_stream, starts};
use crate::space_audit::ObjectSpace;
use crate::streams::{self, Rewrite};
use crate::{OptimizePlan, OptimizeSettings, content, image};
use pdfcer_model::object::{ObjId, Object, Stream};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Plan every stream among `ids`; `/Matte` soft masks after their
/// parents, so they can follow a parent's resample. Under
/// `merge_duplicates`, byte-identical images are measured over every
/// copy's placements (see `optimize_copies`).
pub fn plan_streams(
    core: &SessionCore,
    plan: &mut OptimizePlan,
    settings: &OptimizeSettings,
    ids: &BTreeSet<ObjId>,
    rows: &BTreeMap<ObjId, &ObjectSpace>,
) {
    let view = core.view();
    let pdfa = matches!(
        pdfcer_fontsub::font_unembed::detect_pdfa(&view),
        pdfcer_fontsub::font_unembed::PdfaClaim::Identified { .. }
    );
    let soft_masks = matte::soft_mask_targets(core, ids);
    let pairs = matte::matte_pairs(core, ids);
    let copies = if settings.structure.merge_duplicates {
        copies::image_copies(core, ids)
    } else {
        BTreeMap::new()
    };
    let starts = if may_round(settings) {
        starts::content_starts(core)
    } else {
        BTreeMap::new()
    };
    let wide = copies::widened(rows, &copies);
    let rows: &BTreeMap<ObjId, &ObjectSpace> = &rows
        .iter()
        .map(|(id, r)| (*id, wide.get(id).unwrap_or(r)))
        .collect();
    for &id in ids {
        if pairs.contains_key(&id) {
            continue;
        }
        let Some(Object::Stream(stream)) = core.value(id) else {
            continue;
        };
        let Some(raw) = view.slice(stream.data_span) else {
            continue;
        };
        let row = rows.get(&id).copied();
        let smask = match stream.dict.get(b"SMask") {
            Some(Object::Reference(r)) => match core.value(*r) {
                Some(Object::Stream(s)) => Some(&s.dict),
                _ => None,
            },
            _ => None,
        };
        let ctx = image::pipeline::Context {
            view: &view,
            blocker: image::pipeline::mask_blocker(
                &stream.dict,
                smask,
                pairs.values().any(|p| *p == id),
            ),
            convert_blocker: image::pipeline::convert_blocker(
                &stream.dict,
                smask,
                soft_masks.contains(&id),
            ),
            lockstep: None,
            pdfa,
            start: starts.get(&id).copied().flatten(),
            compatibility: settings.compatibility,
        };
        plan_stream(plan, settings, (id, stream, raw), row, &ctx);
    }
    for (&mask, &parent) in &pairs {
        matte::plan_matte_mask(core, plan, settings, (mask, parent), rows, (&view, pdfa));
    }
    copies::disclose(plan, &copies);
}

/// The planned stream rewrites as writes against the session now. A
/// stream an earlier step of the run rewrote (a layer flattened out of
/// a page's content) gets its action redone on the new value, so the
/// planned bytes never overwrite that step; one it removed is skipped.
pub fn stream_writes(core: &mut SessionCore, writes: &[Rewrite]) -> Vec<ObjectWrite> {
    let mut objects = Vec::with_capacity(writes.len());
    for w in writes {
        let (dict, data) = if core.value(w.id) == Some(&w.before) {
            (w.dict.clone(), w.data.clone())
        } else {
            let view = core.view();
            let redone = match core.value(w.id) {
                Some(Object::Stream(s))
                    if !core.deleted.contains(&w.id) && streams::protected(&s.dict).is_none() =>
                {
                    view.slice(s.data_span)
                        .and_then(|raw| match (&w.image, w.content) {
                            (Some(job), _) => image::encode::run(job, &view, &s.dict, raw)
                                .ok()
                                .map(|w| (w.dict, w.data)),
                            (None, Some(rc)) => content::apply(rc, &s.dict, raw)
                                .ok()
                                .map(|(d, b, _)| (d, b)),
                            (None, None) => streams::apply(w.action, &s.dict, raw).ok().flatten(),
                        })
                }
                _ => None,
            };
            let Some(redone) = redone else {
                continue;
            };
            redone
        };
        let data_span = core.stage_bytes(&data);
        objects.push(ObjectWrite {
            id: w.id,
            before: core.state.get(&w.id).cloned(),
            after: Some(Object::Stream(Stream { dict, data_span })),
        });
    }
    let written: BTreeSet<ObjId> = objects.iter().map(|o| o.id).collect();
    let orphaned: BTreeSet<ObjId> = writes
        .iter()
        .filter(|w| w.partner.is_some_and(|p| !written.contains(&p)))
        .map(|w| w.id)
        .collect();
    objects.retain(|o| !orphaned.contains(&o.id));
    objects
}
