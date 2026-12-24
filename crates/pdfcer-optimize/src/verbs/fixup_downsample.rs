//! The downsample fixup step: plan and apply an image resample over the
//! images a preflight fixup reaches, reporting into the fixup's step.

use pdfcer_preflight::FixupStep;
use pdfcer_preflight::verbs::fixup_plan::Reach;
use pdfcer_samples::ResampleMethod;

use super::run::{OptimizeHost, apply_optimize, plan_optimize};
use crate::{ImagePatch, OptimizeSettings, StreamAction};

/// Resample the images `reach` names (every image when it names none) to
/// `to` ppi where they are drawn above `above` ppi, reporting into `step`.
/// One undo entry through [`apply_optimize`]; a refusal or failure is
/// reported in the step, never raised.
pub fn step_downsample<H: OptimizeHost>(
    host: &mut H,
    step: FixupStep,
    reach: &Reach,
    (above, to): (u16, u16),
    method: ResampleMethod,
) -> FixupStep {
    let mut patch = ImagePatch::new();
    patch.ppi = Some(to);
    patch.above = Some(above.max(to));
    patch.method = Some(method);
    let mut settings = OptimizeSettings::new();
    let mut step = step;
    let targets = match &reach.images {
        None => {
            settings.images = patch;
            None
        }
        Some((ids, not_done)) => {
            step.not_done.extend(not_done.iter().cloned());
            if ids.is_empty() {
                return step.unavailable("Not run: the scope points at no image object.");
            }
            for id in ids {
                settings.objects.insert(*id, StreamAction::Image(patch));
            }
            Some(ids)
        }
    };
    let plan = match plan_optimize(host.core(), &settings) {
        Ok(p) => p,
        Err(e) => return step.failed(e.to_string()),
    };
    let resized: Vec<_> = plan
        .changes
        .iter()
        .filter_map(|c| c.image.as_ref().map(|i| (c.id, i)))
        .filter(|(_, i)| i.size_before != i.size_after)
        .collect();
    for s in &plan.skipped {
        step.not_done.push(format!("Image {}: {}", s.id, s.reason));
    }
    if let Some(ids) = targets {
        for id in ids {
            let planned = plan.changes.iter().any(|c| c.id == *id);
            let skipped = plan.skipped.iter().any(|s| s.id == *id);
            if !planned && !skipped {
                step.not_done.push(format!(
                    "Image {id}: not resampled; it is drawn at or below {above} ppi where it is drawn largest."
                ));
            }
        }
    }
    if plan.changes.is_empty() {
        return step;
    }
    match apply_optimize(host, &plan) {
        Ok(_) => {
            for (id, i) in resized {
                step.wrote(
                    1,
                    format!(
                        "Resampled image {id} from {} x {} to {} x {} pixels.",
                        i.size_before.0, i.size_before.1, i.size_after.0, i.size_after.1
                    ),
                );
            }
            step.disclosures.extend(plan.notes);
            step
        }
        Err(e) => step.failed(e.to_string()),
    }
}
