//! The pure per-stream planning step of an optimize run: decide one stream's
//! action, perform it in memory and record it in the plan. The session-bound
//! walk that calls it stays in `pdfcer-core`.

use crate::content::{self, ResolvedContent};
use crate::image::{
    self,
    pipeline::{ImageChange, Outcome},
};
use crate::select::ObjectFacts;
use crate::space_audit::{ImageSpace, ObjectSpace, SpaceCategory};
use crate::streams::{self, Rewrite};
use crate::{
    OptimizePlan, OptimizeSettings, PlannedChange, SkipReason, Skipped, StreamAction,
    VersionFeature,
};
use pdfcer_model::object::{Dict, ObjId, Object, Stream};

mod apply_steps;
pub mod budget_run;
pub mod catalog;
pub mod cleanup;
pub mod cleanup_session;
pub mod copies;
pub mod discard_items;
pub mod discard_objects;
pub mod fixup_downsample;
pub mod fold;
pub mod gate;
pub mod handle;
pub mod live;
pub mod matte;
pub mod merge_fragments;
pub mod plan;
pub mod resubset;
pub mod run;
pub mod starts;
pub mod unembed;

/// Whether object streams (ISO 32000-2 §7.5.7, PDF 1.5) fit under `target`.
pub fn packs_under(target: Option<pdfcer_model::PdfVersion>) -> bool {
    target.is_none_or(|t| t >= VersionFeature::ObjectStreams.introduced())
}

/// Why `action` is never applied to the stream under `dict`, if it is not.
fn refusal(
    dict: &Dict,
    action: StreamAction,
    ctx: &image::pipeline::Context<'_, '_>,
) -> Option<SkipReason> {
    if let Some(what) = streams::protected(dict) {
        return Some(SkipReason::Protected(what));
    }
    if !matches!(action, StreamAction::Brotli { .. }) {
        return None;
    }
    if ctx.pdfa {
        return Some(SkipReason::BrotliUnderPdfa);
    }
    let needs = VersionFeature::Brotli.introduced();
    ctx.compatibility
        .filter(|t| *t < needs)
        .map(|target| SkipReason::AboveCompatibility {
            what: "Brotli",
            needs,
            target,
        })
}

/// Decide and perform one stream's action, recording it in `plan`.
pub fn plan_stream(
    plan: &mut OptimizePlan,
    settings: &OptimizeSettings,
    (id, stream, raw): (ObjId, &Stream, &[u8]),
    row: Option<&ObjectSpace>,
    ctx: &image::pipeline::Context<'_, '_>,
) {
    let filters = streams::chain(&stream.dict);
    let facts = ObjectFacts {
        audit: row,
        stored_bytes: raw.len() as u64,
        filters: &filters,
    };
    let resolved = settings.resolve(id, &facts);
    if let Some(rc) = resolved.content
        && content::eligible(&stream.dict, row.map(|r| r.category))
        && plan_content(
            plan,
            rc,
            resolved.base,
            (id, stream, raw),
            row,
            ctx,
            &filters,
        )
    {
        return;
    }
    let image = ctx.lockstep.map_or(resolved.image, |l| Some(l.settings));
    let Some((action, mut job)) =
        stream_action(plan, image, resolved.base, (id, stream, raw), row, ctx)
    else {
        return;
    };
    let skip = |reason| Skipped::new(id, action, reason);
    if let Some(reason) = refusal(&stream.dict, action, ctx) {
        plan.skipped.push(skip(reason));
        return;
    }
    let result = match job.as_mut() {
        Some((job, change)) => {
            image::encode::run(job, ctx.view, &stream.dict, raw).map(|w| Some(change.record(w)))
        }
        None => streams::apply(action, &stream.dict, raw),
    };
    match result {
        Ok(None) => {}
        Ok(Some((dict, data))) => {
            let (job, change) = job.map_or((None, None), |(j, c)| (Some(j), Some(*c)));
            let mut planned = PlannedChange::new(
                id,
                row.map_or(SpaceCategory::OtherReferenced, |r| r.category),
                action,
                filters,
                raw.len() as u64,
                data.len() as u64,
            );
            planned.lossy = change.as_ref().is_some_and(ImageChange::is_lossy);
            planned.image = change;
            planned.content = None;
            plan.changes.push(planned);
            plan.writes.push(Rewrite {
                id,
                before: Object::Stream(stream.clone()),
                action,
                image: job,
                content: None,
                partner: ctx.lockstep.map(|l| l.parent),
                dict,
                data,
            });
        }
        Err(reason) => plan.skipped.push(skip(reason)),
    }
}

/// The action a non-content stream gets: an image's re-encode when `image`
/// applies to it, else `base`. `None` leaves the stream, recording any
/// refusal in `plan`.
fn stream_action(
    plan: &mut OptimizePlan,
    image: Option<image::ResolvedImage>,
    base: StreamAction,
    (id, stream, raw): (ObjId, &Stream, &[u8]),
    row: Option<&ObjectSpace>,
    ctx: &image::pipeline::Context<'_, '_>,
) -> Option<(StreamAction, Option<ImageJob>)> {
    let is_image =
        matches!(stream.dict.get(b"Subtype"), Some(Object::Name(n)) if n.as_bytes() == b"Image");
    let decided = match image {
        Some(img) if is_image => {
            let space = row.and_then(|r| r.image.as_ref());
            match image_action(&img, (stream, raw), space, ctx) {
                Ok(decided) => decided?,
                Err(reason) => {
                    let action = StreamAction::Image(img.to_patch());
                    plan.skipped.push(Skipped::new(id, action, reason));
                    return None;
                }
            }
        }
        _ => (base, None),
    };
    (decided.0 != StreamAction::Leave).then_some(decided)
}

/// The action an image stream gets under `img`; `None` leaves it as stored.
fn image_action(
    img: &image::ResolvedImage,
    (stream, raw): (&Stream, &[u8]),
    space: Option<&ImageSpace>,
    ctx: &image::pipeline::Context<'_, '_>,
) -> Result<Option<(StreamAction, Option<ImageJob>)>, SkipReason> {
    Ok(
        match image::pipeline::decide(img, &stream.dict, raw, space, ctx)? {
            Outcome::Unchanged => None,
            Outcome::Lossless(level) => Some((StreamAction::Recompress { level }, None)),
            Outcome::Rewrite(job, change) => {
                Some((StreamAction::Image(img.to_patch()), Some((job, change))))
            }
        },
    )
}

/// Whether any content setting in `settings` rounds.
pub fn may_round(settings: &OptimizeSettings) -> bool {
    let rounds = |a: &StreamAction| matches!(a, StreamAction::Content(_)) && a.is_lossy();
    settings
        .content
        .is_some_and(|p| rounds(&StreamAction::Content(p)))
        || settings.rules.iter().any(|r| rounds(&r.action))
        || settings.objects.values().any(rounds)
}

/// An image re-encode and the change it records.
type ImageJob = (image::pipeline::Job, Box<ImageChange>);

/// Compact one content stream under `rc`, recording it in `plan`, when the
/// result is smaller than what `base` alone would store. Returns whether it
/// was planned; when not, the refusal is in `plan.skipped` and the caller
/// gives the stream `base`.
fn plan_content(
    plan: &mut OptimizePlan,
    mut rc: ResolvedContent,
    base: StreamAction,
    (id, stream, raw): (ObjId, &Stream, &[u8]),
    row: Option<&ObjectSpace>,
    ctx: &image::pipeline::Context<'_, '_>,
    filters: &[String],
) -> bool {
    rc.start = ctx.start;
    rc.beat = match refusal(&stream.dict, base, ctx) {
        Some(_) => StreamAction::Leave,
        None => base,
    };
    let action = StreamAction::Content(rc.to_patch());
    let result = match refusal(&stream.dict, rc.encode, ctx) {
        Some(reason) => Err(reason),
        None => content::apply(rc, &stream.dict, raw),
    };
    let (dict, data, change) = match result {
        Ok(done) => done,
        Err(reason) => {
            plan.skipped.push(Skipped::new(id, action, reason));
            return false;
        }
    };
    let mut planned = PlannedChange::new(
        id,
        row.map_or(SpaceCategory::OtherReferenced, |r| r.category),
        action,
        filters.to_vec(),
        raw.len() as u64,
        data.len() as u64,
    );
    planned.lossy = change.numbers_rounded > 0;
    planned.image = None;
    planned.content = Some(change);
    plan.changes.push(planned);
    plan.writes.push(Rewrite {
        id,
        before: Object::Stream(stream.clone()),
        action,
        image: None,
        content: Some(rc),
        partner: None,
        dict,
        data,
    });
    true
}
