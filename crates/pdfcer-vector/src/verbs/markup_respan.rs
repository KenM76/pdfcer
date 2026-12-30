//! Replace a text markup's `/QuadPoints` and re-bake its appearance: the
//! drag-an-end-grip gesture on a Highlight, Underline, StrikeOut or Squiggly.

use pdfcer_annot::options::QuadPointOrder;
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation, locate_annotation};
use pdfcer_forms::annot_author::{self, MarkupSpec, Quad};
use pdfcer_forms::verbs::markup_ap;
use pdfcer_forms::verbs::markup_rebake_keys::{Rewrites, keep_markup_source_keys};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::markup_regen::{commit_regenerated_markup, regenerate_markup_appearance};
use super::markup_reshape::ReshapeError;
use super::markup_style::dropped_properties;
use crate::annot_outcome::{AppearanceWrite, DroppedProperty};

/// What `EditSession::respan_text_markup` did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextMarkupRespan {
    /// The annotation, unchanged in identity.
    pub annot_id: ObjId,
    /// Its `/Subtype`: `Highlight`, `Underline`, `StrikeOut` or `Squiggly`.
    pub subtype: String,
    /// Quadrilaterals before the call.
    pub quads_before: usize,
    /// Quadrilaterals after the call.
    pub quads_after: usize,
    /// The `/Rect` before, when the file had a readable one.
    pub rect_before: Option<Rect>,
    /// The `/Rect` after: the bound of the new quads.
    pub rect_after: Rect,
    /// How the appearance stream was written.
    pub appearance: AppearanceWrite,
    /// Properties the re-baked appearance does not reproduce. A foreign
    /// appearance (one pdfcer would not have drawn from the old quads) is
    /// always named here.
    pub dropped: Vec<DroppedProperty>,
    /// Whether `/M` was rewritten: only when the caller supplied a date.
    pub mod_date_written: bool,
}

/// Refuse an empty quad list or a corner that is not a finite coordinate.
fn check_quads(id: ObjId, quads: &[Quad]) -> Result<(), ReshapeError> {
    if quads.is_empty() {
        return Err(ReshapeError::EmptyGeometry);
    }
    for q in quads {
        for (x, y) in [q.ul, q.ur, q.ll, q.lr] {
            if !x.is_finite() || !y.is_finite() {
                return Err(ReshapeError::AnnotationVertexNotPlaceable { id, x, y });
            }
        }
    }
    Ok(())
}

/// Replace a text markup's `/QuadPoints` with `quads` and re-bake its
/// appearance, keeping colour, opacity, `/Contents`, replies and object
/// identity (ISO 32000-1 §12.5.6.10). One undo entry,
/// [`CommandKind::RespanTextMarkup`]. `/M` is rewritten only when `modified`
/// is `Some`.
///
/// # Errors
///
/// The [`ReshapeError`] twin of each refusal the session verb documents.
pub fn respan_text_markup<H: SessionHost + ?Sized>(
    host: &mut H,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    quads: &[Quad],
    modified: Option<&str>,
) -> Result<TextMarkupRespan, ReshapeError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    check_certification_for_annotation(host.core())?;
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = String::from_utf8_lossy(&target.subtype).into_owned();
    let Some(Object::Dict(current)) = host.core().value(annot_id) else {
        return Err(ReshapeError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        });
    };
    let current = current.clone();
    let original = annot_author::spec_from_dict(host.core(), &current)?;
    let MarkupSpec::TextMarkup {
        kind,
        quads: old,
        color,
    } = &original
    else {
        return Err(ReshapeError::TextMarkupVerbOnOther {
            id: annot_id,
            subtype,
        });
    };
    if target.flags.locked() {
        return Err(ReshapeError::AnnotationLocked {
            id: annot_id,
            subtype,
        });
    }
    check_quads(annot_id, quads)?;

    let options = annot_author::AppearanceOptions::new(quad_point_order, None, false);
    let was_pdfces = markup_ap::appearance_matches(
        host.core(),
        &current,
        &annot_author::build_appearance_opts(&original, &options).ap_content,
    );
    let respanned = MarkupSpec::TextMarkup {
        kind: *kind,
        quads: quads.to_vec(),
        color: *color,
    };
    let quads_before = old.len();
    let authored = annot_author::build_appearance_opts(&respanned, &options);
    let mut regen = regenerate_markup_appearance(host, annot_id, &current, authored)?;
    keep_markup_source_keys(
        host.core(),
        &current,
        &mut regen.updated,
        &Rewrites::default(),
    );
    if let Some(m) = modified {
        regen
            .updated
            .insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
    }
    let report = TextMarkupRespan {
        annot_id,
        subtype,
        quads_before,
        quads_after: quads.len(),
        rect_before: target.rect,
        rect_after: regen.rect_after,
        appearance: regen.appearance,
        dropped: dropped_properties(host.core(), &current, was_pdfces, false),
        mod_date_written: modified.is_some(),
    };
    commit_regenerated_markup(host, annot_id, regen, CommandKind::RespanTextMarkup)?;
    Ok(report)
}
