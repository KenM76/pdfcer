//! A form widget turned to any angle (pdfcer-gui request G160), and a
//! widget's constant opacity `/CA`.
//!
//! `/MK /R` can only state a multiple of 90 (ISO 32000-1 §12.5.6.19 Table
//! 189), so a free angle lives in the appearance stream's `/Matrix` (§8.10.1
//! Table 95) on top of the quarter turn, and `/Rect` becomes the upright bound
//! of the turned artwork (§12.5.5). The angle is read back from that
//! `/Matrix`, so no private key records it.

use super::FormsMut;
use super::{CommandKind, EditError, transformed_box_bound};
use crate::page_tree;
use crate::vector::geometry::{Matrix, Point};
use pdfcer_annot::widget_frame::{ANGLE_EPS, is_quarter, normalise};
use pdfcer_forms::verbs::turn::free_turn;
use pdfcer_forms::verbs::turn_plan::{plan_turn, write_turn};

/// What [`FormsMut::turn_widget`] changed.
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
    pub rect_before: Option<page_tree::Rect>,
    /// `/Rect` after: the upright bound of the turned appearance, centred
    /// where the old one was.
    pub rect_after: Option<page_tree::Rect>,
    /// `false` when the widget was already at the asked angle and nothing was
    /// written (no undo entry either).
    pub changed: bool,
    /// Off-canvas disclosures: what a regenerating viewer drops, an
    /// appearance that cannot be redrawn turned, a shared stream copied.
    pub disclosures: Vec<String>,
}

impl FormsMut<'_> {
    /// Turn one widget to `degrees` counterclockwise on top of its `/MK /R`
    /// quarter turn (pdfcer-gui request G160).
    ///
    /// `degrees` is ABSOLUTE: `turn_widget(.., 30.0)` twice leaves the widget
    /// at 30, and `0.0` stands it back up. Reduced into (-180, 180].
    ///
    /// Every appearance stream (`/N`, `/R`, `/D`, each state) gets the turn
    /// composed into its `/Matrix`, and `/Rect` becomes the upright bound of
    /// the turned normal appearance, centred where the old box was
    /// (§12.5.5). Nothing is redrawn, so a foreign appearance turns too. A
    /// stream another annotation shares is copied first so the other one
    /// stays put. Later redraws (fill, restyle, a caption) keep the angle.
    ///
    /// # Disclosures
    ///
    /// A viewer that regenerates appearances from `/MK` keeps only the
    /// quarter turn; an appearance fitted to its box by a non-uniform scale
    /// is turned exactly but a later pdfcer redraw stands it upright; a
    /// shared stream was copied.
    ///
    /// # Errors
    ///
    /// - [`EditError::ResizeFactorInvalid`] — `degrees` not finite.
    /// - [`EditError::WidgetTurnIsQuarterTurn`] — a non-zero multiple of 90:
    ///   that is [`Self::rotate_widget`]'s `/MK /R`.
    /// - [`EditError::WidgetRectMissing`], [`EditError::WidgetTurnNeedsAppearance`].
    /// - [`EditError::WidgetTurnSharedAppearance`] — a shared stream in an
    ///   encrypted file, which cannot be copied under a new object number.
    /// - [`EditError::FieldNotFound`] / [`EditError::WidgetIndexOutOfRange`],
    ///   and the encryption and certification guards.
    ///
    /// ```
    /// # use pdfcer_core::edit::{EditError, EditSession};
    /// # fn turn(s: &mut EditSession) -> Result<(), EditError> {
    /// let turn = s.forms_mut().turn_widget("Name", 0, 30.0)?;
    /// for note in &turn.disclosures {
    ///     eprintln!("{note}");
    /// }
    /// # Ok(()) }
    /// ```
    pub fn turn_widget(
        &mut self,
        fqn: &str,
        index: usize,
        degrees: f64,
    ) -> Result<WidgetTurn, EditError> {
        if !degrees.is_finite() {
            return Err(EditError::ResizeFactorInvalid {
                axis: "degrees",
                value: degrees,
            });
        }
        let now = normalise(degrees);
        if is_quarter(now) && now.abs() > ANGLE_EPS {
            return Err(EditError::WidgetTurnIsQuarterTurn { degrees });
        }
        let now = if now.abs() <= ANGLE_EPS { 0.0 } else { now };
        let (field, ()) = self.session.deletion_preflight(fqn)?;
        let (widget, rect) = pick_widget(&field, fqn, index)?;
        let was = free_turn(&self.session.core, &widget).map_or(0.0, |t| t.degrees);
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
        let plan = plan_turn(&self.session.core, &widget, rect, turn, fqn, index)?;
        if (now - was).abs() <= ANGLE_EPS {
            return Ok(out);
        }
        let Some(bound) = plan.first().and_then(|t| {
            let (bbox, placed) = t.frame();
            transformed_box_bound(bbox, placed)
        }) else {
            return Err(EditError::WidgetTurnNeedsAppearance {
                name: fqn.to_owned(),
                index,
            });
        };
        let rect_after = page_tree::Rect::from_corners(bound[0], bound[1], bound[2], bound[3]);
        let objects = write_turn(
            &mut self.session.core,
            &widget,
            plan,
            rect_after,
            &mut out.disclosures,
        )?;
        self.session.commit(super::Command {
            kind: CommandKind::TurnWidget,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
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
}

/// Widget `index` of `field` with its `/Rect`.
fn pick_widget(
    field: &crate::forms::Field,
    fqn: &str,
    index: usize,
) -> Result<(crate::forms::Widget, page_tree::Rect), EditError> {
    let name = || fqn.to_owned();
    let widget =
        field
            .widgets
            .get(index)
            .cloned()
            .ok_or_else(|| EditError::WidgetIndexOutOfRange {
                name: name(),
                index,
                widgets: field.widgets.len(),
            })?;
    let rect = widget.rect.ok_or_else(|| EditError::WidgetRectMissing {
        name: name(),
        index,
    })?;
    Ok((widget, rect))
}
