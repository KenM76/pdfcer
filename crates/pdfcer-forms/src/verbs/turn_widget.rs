//! A form widget turned to any angle (pdfcer-gui request G160).
//!
//! `/MK /R` can only state a multiple of 90 (ISO 32000-1 §12.5.6.19 Table
//! 189), so a free angle lives in the appearance stream's `/Matrix` (§8.10.1
//! Table 95) on top of the quarter turn, and `/Rect` becomes the upright bound
//! of the turned artwork (§12.5.5). The angle is read back from that
//! `/Matrix`, so no private key records it.

use pdfcer_annot::verbs::geometry::transformed_box_bound;
use pdfcer_annot::widget_frame::{ANGLE_EPS, is_quarter, normalise};
use pdfcer_geom::geometry::{Matrix, Point};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;

use super::turn::free_turn;
use super::turn_plan::{plan_turn, write_turn};
use super::{FormEditError, WidgetRefusal, deletion_preflight};
use crate::forms;

/// What a widget turn changed.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct WidgetTurn {
    /// The field's fully-qualified name, echoed.
    pub name: String,
    /// The widget index, echoed.
    pub index: usize,
    /// The free angle before, counterclockwise degrees in (-180, 180], on top
    /// of `/MK /R`. `0.0` for a widget never turned.
    pub was: f64,
    /// The free angle now, the same convention.
    pub now: f64,
    /// `/Rect` before.
    pub rect_before: Option<Rect>,
    /// `/Rect` after: the upright bound of the turned appearance, centred
    /// where the old one was.
    pub rect_after: Option<Rect>,
    /// `false` when the widget was already at the asked angle and nothing was
    /// written (no undo entry either).
    pub changed: bool,
    /// Off-canvas disclosures: what a regenerating viewer drops, an
    /// appearance that cannot be redrawn turned, a shared stream copied.
    pub disclosures: Vec<String>,
}

/// Turn widget `index` of field `fqn` to `degrees` counterclockwise on top of
/// its `/MK /R` quarter turn, as one undoable command.
///
/// # Errors
///
/// A non-finite or quarter-turn angle, a missing `/Rect`, an appearance that
/// cannot be turned, a missing field or widget, and the encryption and
/// certification guards.
pub fn turn_widget<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    index: usize,
    degrees: f64,
) -> Result<WidgetTurn, FormEditError> {
    if !degrees.is_finite() {
        return Err(FormEditError::ResizeFactorInvalid {
            axis: "degrees",
            value: degrees,
        });
    }
    let now = normalise(degrees);
    if is_quarter(now) && now.abs() > ANGLE_EPS {
        return Err(FormEditError::WidgetTurnIsQuarterTurn { degrees });
    }
    let now = if now.abs() <= ANGLE_EPS { 0.0 } else { now };
    let field = deletion_preflight(host.core(), fqn)?;
    let (widget, rect) = pick_widget(&field, fqn, index)?;
    let was = free_turn(host.core(), &widget).map_or(0.0, |t| t.degrees);
    let mut out = WidgetTurn {
        name: fqn.to_owned(),
        index,
        was,
        now,
        rect_before: Some(rect),
        rect_after: Some(rect),
        changed: false,
        disclosures: Vec::new(),
    };
    let pivot = Point::new((rect.llx + rect.urx) / 2.0, (rect.lly + rect.ury) / 2.0);
    let turn = Matrix::rotate((now - was).to_radians()).about(pivot);
    let plan = plan_turn(host.core(), &widget, rect, turn, fqn, index)?;
    if (now - was).abs() <= ANGLE_EPS {
        return Ok(out);
    }
    let Some(bound) = plan.first().and_then(|t| {
        let (bbox, placed) = t.frame();
        transformed_box_bound(bbox, placed)
    }) else {
        return Err(FormEditError::WidgetTurnNeedsAppearance {
            name: fqn.to_owned(),
            index,
        });
    };
    let rect_after = Rect::from_corners(bound[0], bound[1], bound[2], bound[3]);
    let objects = write_turn(
        host.core_mut(),
        &widget,
        plan,
        rect_after,
        &mut out.disclosures,
    )?;
    apply::commit(
        host,
        Command {
            kind: CommandKind::TurnWidget,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    if now != 0.0 {
        out.disclosures.push(
            "a viewer or tool that regenerates this field's appearance from /MK keeps only \
             the quarter-turn /MK /R; the free angle is in the appearance /Matrix and such a \
             regeneration drops it"
                .to_owned(),
        );
    }
    out.rect_after = Some(rect_after);
    out.changed = true;
    Ok(out)
}

/// Widget `index` of `field` with its `/Rect`.
fn pick_widget(
    field: &forms::Field,
    fqn: &str,
    index: usize,
) -> Result<(forms::Widget, Rect), FormEditError> {
    let name = || fqn.to_owned();
    let widget =
        field
            .widgets
            .get(index)
            .cloned()
            .ok_or_else(|| FormEditError::WidgetIndexOutOfRange {
                name: name(),
                index,
                widgets: field.widgets.len(),
            })?;
    let rect = widget
        .rect
        .ok_or(FormEditError::Widget(WidgetRefusal::RectMissing {
            name: name(),
            index,
        }))?;
    Ok((widget, rect))
}
