//! A form widget turned to any angle (pdfcer-gui request G160), and a
//! widget's constant opacity `/CA`.
//!
//! `/MK /R` can only state a multiple of 90 (ISO 32000-1 §12.5.6.19 Table
//! 189), so a free angle lives in the appearance stream's `/Matrix` (§8.10.1
//! Table 95) on top of the quarter turn, and `/Rect` becomes the upright bound
//! of the turned artwork (§12.5.5). The angle is read back from that
//! `/Matrix`, so no private key records it.

use super::{EditError, FormsMut};

pub use pdfcer_forms::verbs::turn_widget::WidgetTurn;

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
        Ok(pdfcer_forms::verbs::turn_widget::turn_widget(
            self.session,
            fqn,
            index,
            degrees,
        )?)
    }
}
