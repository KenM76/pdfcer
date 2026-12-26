//! Placing one carried ce dimension during a paste: its group, per-object
//! style, text override and carried dictionary.

use std::collections::BTreeMap;

use pdfcer_dimension::verbs::dimension_handle::DimensionHost;
use pdfcer_dimension::verbs::dimension_handle::{Dimensions, DimensionsMut};
use pdfcer_dimension::{Anchor, DimensionId, ScaleState, StyleOverrides};

use super::paste_annot::PasteAnnotError;
use super::paste_dimension_carry::overlay_pasted_dimension;
use crate::{ClipAnnotation, Matrix};

/// Place one carried ce dimension: find or create its group by name, apply
/// its per-object overrides, plant its carried dictionary
/// ([`overlay_pasted_dimension`]), and record its source id and anchors for
/// the anchor step that follows. Everything it commits is one undo entry.
///
/// The destination's own group wins over the clip's, and the difference is
/// disclosed: re-scaling an existing group would change the label of every
/// ce dimension already in it.
///
/// # Errors
///
/// The ce dimension verbs' refusals, and a carried object that cannot be
/// materialised.
pub fn paste_clip_dimension<H>(
    host: &mut H,
    page_index: usize,
    annotation: &ClipAnnotation,
    at: Matrix,
    disclosures: &mut Vec<String>,
    pasted_ids: &mut BTreeMap<DimensionId, DimensionId>,
    anchored: &mut Vec<(DimensionId, Vec<(usize, Anchor)>)>,
) -> Result<(), H::Error>
where
    H: DimensionHost,
    H::Error: From<PasteAnnotError> + std::fmt::Display,
{
    let ClipAnnotation::Dimension {
        group_name,
        format,
        scale,
        standard,
        style,
        kind,
        label_override,
        group_style,
        source,
        anchors,
        ..
    } = annotation
    else {
        return Ok(());
    };
    let mark = host.core().undo.last().map_or(0, |e| e.serial);
    let (group, adopted) = DimensionsMut::new(&mut *host).find_or_create_group_with(
        group_name,
        format,
        *scale,
        *standard,
        *group_style,
    )?;
    if !adopted
        && *scale
            != Dimensions::new(&*host)
                .dimension_model()
                .group(group)
                .map_or(ScaleState::NeverSet, |g| g.scale)
    {
        disclosures.push(format!(
            "paste: this document already has a dimension group called {group_name:?}, and ITS scale was kept. The pasted ce dimension is measured at this document's scale, so its label may read differently from the one it was copied from -- the alternative was to re-scale every ce dimension already in that group."
        ));
    }
    let moved = pdfcer_dimension::transform_kind(kind, at);
    let (_, id) = DimensionsMut::new(&mut *host).add_dimension(page_index, group, moved)?;
    if let Some(source) = source {
        pasted_ids.insert(*source, id);
    }
    if !anchors.is_empty() {
        anchored.push((id, anchors.clone()));
    }
    // The per-ce-dimension overrides are the bottom tier of the cascade and
    // belong to this object alone, so they apply whether the group was
    // created or matched.
    if style != &StyleOverrides::default() {
        DimensionsMut::new(&mut *host).set_dimension_style(id, *style)?;
    }
    if let Some(text) = label_override {
        paste_label(host, id, text, disclosures);
    }
    Ok(overlay_pasted_dimension(
        host,
        id,
        annotation,
        at,
        mark,
        disclosures,
    )?)
}

/// Apply a carried text override to the pasted ce dimension `id`, through
/// the verb so a clip read from disk gets the same printability check a
/// typed override does. An override that cannot be drawn is dropped and
/// disclosed rather than refusing the paste.
fn paste_label<H>(host: &mut H, id: DimensionId, text: &str, disclosures: &mut Vec<String>)
where
    H: DimensionHost,
    H::Error: std::fmt::Display,
{
    match DimensionsMut::new(host).set_dimension_label(id, Some(text)) {
        Ok(change) => {
            if change.applied.is_some() {
                disclosures.push(format!(
                    "paste: this ce dimension carries a TEXT OVERRIDE -- it prints {:?} rather than its measurement of {:?}.",
                    change.printed, change.measured
                ));
            }
        }
        Err(err) => disclosures.push(format!(
            "paste: this ce dimension's text override was DROPPED and it prints its measurement instead -- {err}"
        )),
    }
}
