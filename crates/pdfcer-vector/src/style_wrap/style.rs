//! The style prefixes and merges `set_object_stroke_style` and its hairline
//! and form-paint callers wrap page objects in.
#![allow(clippy::arithmetic_side_effects)] // moved from core unchanged (decision 230): baselined debt

use super::alpha::{AlphaAction, plan};
use super::merge::{StyleOp, bare_wrapper, merge};
use crate::{PlannedEdit, StrokeStyle, StrokeUnits, VectorEditError, VectorObject};
use pdfcer_model::content::ContentStream;

/// The `/ExtGState` resource-name prefix pdfcer binds alphas under.
pub const GS_PREFIX: &str = "pdfcerGS";

/// Whether `set_object_stroke_style` changes `obj`: any path, or an image or
/// form whose paint reads one of the alphas set.
pub fn takes_style(obj: &VectorObject, style: &StrokeStyle) -> bool {
    match obj {
        VectorObject::Path(_) => true,
        VectorObject::Image(img) => style.fades(img.source),
        VectorObject::Text(_) => false,
    }
}

/// Wrap paths in the full style prefix and images or forms in the alpha one.
/// Wrap each of `objs` in its prefix; `scales[k]` is the page
/// [`PathObject::stroke_scale`](crate::PathObject::stroke_scale) of
/// `objs[k]`, which a [`StrokeUnits::Page`](StrokeUnits::Page)
/// style divides its lengths by.
pub fn wrap_styled(
    stream: &ContentStream,
    objs: &[&VectorObject],
    style: &StrokeStyle,
    gs_name: Option<&[u8]>,
    scales: &[f64],
) -> Result<PlannedEdit, VectorEditError> {
    let prefixes = style_prefixes(objs, style, gs_name, scales);
    // No resources here to tell an engine state, so every `gs` is kept.
    let actions: Vec<_> = objs
        .iter()
        .map(|&o| match (o, bare_wrapper(stream, o)) {
            (VectorObject::Path(_) | VectorObject::Image(_), Some(groups)) => {
                let path = matches!(o, VectorObject::Path(_));
                AlphaAction::Merge(merge(stream, o, &groups, |g| match g.op {
                    StyleOp::Width => path && style.width.is_some(),
                    StyleOp::Dash => path && style.dash.is_some(),
                    StyleOp::State => false,
                }))
            }
            _ => AlphaAction::Wrap,
        })
        .collect();
    plan(stream, objs, &actions, &prefixes, gs_name)
}

/// The `q …` prefix each of `objs` is wrapped in: the full style for a path,
/// the alpha alone for an image or form.
pub fn style_prefixes(
    objs: &[&VectorObject],
    style: &StrokeStyle,
    gs_name: Option<&[u8]>,
    scales: &[f64],
) -> Vec<Vec<u8>> {
    let alpha = StrokeStyle::alpha_prefix(gs_name);
    objs.iter()
        .enumerate()
        .map(|(k, &o)| match o {
            VectorObject::Path(_) => {
                let scale = scales.get(k).copied().unwrap_or(1.0);
                style.in_user_space(scale).prefix(gs_name)
            }
            _ => alpha.clone(),
        })
        .collect()
}

/// Each object's page stroke scale (1 for a non-path), with the
/// non-uniform-scale disclosure pushed when a
/// [`StrokeUnits::Page`](StrokeUnits::Page) style meets a path
/// whose width in points varies with direction.
pub fn page_scales(
    page_objs: &[&VectorObject],
    style: &StrokeStyle,
    disclosures: &mut Vec<String>,
) -> Vec<f64> {
    let mut skewed = 0usize;
    let scales = page_objs
        .iter()
        .map(|o| match o {
            VectorObject::Path(p) => {
                skewed += usize::from(!p.stroke_scale_is_uniform());
                p.stroke_scale()
            }
            _ => 1.0,
        })
        .collect();
    let in_points = style.units == StrokeUnits::Page;
    if in_points && skewed > 0 && (style.width.is_some() || style.dash.is_some()) {
        disclosures.push(format!(
            "stroke style: {skewed} path(s) are drawn under a scale that differs by direction; \
             their width and dash in points are the geometric mean of the two axes"
        ));
    }
    scales
}
