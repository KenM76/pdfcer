//! Editing a widget's appearance properties on [`FormsMut`].

use super::prelude::*;
use super::{FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
    /// Change one widget's **widget-scope** properties — geometry, border,
    /// visibility, caption (`Pass 134.0`).
    ///
    /// The field half is [`Self::edit_field`]. `index` is into
    /// [`forms::Field::widgets`], the order `list-fields` prints, so the
    /// operator can see what they are choosing between before choosing —
    /// the same addressing [`Self::delete_widget`] and [`Self::move_widget`]
    /// use.
    ///
    /// # WHY THIS EXISTS BESIDE `move_widget` RATHER THAN REPLACING IT
    ///
    /// [`Self::move_widget`] takes a **delta** and deliberately regenerates
    /// nothing: §12.5.5 step b derives its matrix **A** from the appearance
    /// box's corners and the `/Rect` corners, so a translation that does not
    /// change the extent makes **A** a pure translation and the baked artwork
    /// moves with it, exact and free.
    ///
    /// **A resize is a different operation wearing the same clothes.** The
    /// same algorithm SCALES the appearance into the new rectangle — so a
    /// text field dragged twice as wide would render its text twice as wide
    /// rather than gaining room for more text, and a comb field's cells would
    /// stretch instead of widening. That is not a bug in §12.5.5; it is what
    /// the clause is for, and it is the wrong answer for a form field.
    ///
    /// So this verb compares the EXTENT, not the corners: unchanged width and
    /// height take `move_widget`'s cheap exact path, and a changed extent
    /// rebuilds the appearance through the one §12.7.3.3 engine (R49).
    /// [`WidgetEditOutcome::resized`] reports which happened.
    ///
    /// # A widget is not a field, and the sibling count says so
    ///
    /// A field may own widgets on several pages — every radio group does, and
    /// so does any field placed twice. Changing this one's border leaves the
    /// others alone, which is correct (Acrobat's own scripting model makes
    /// border, background, position and visibility per-widget) and is exactly
    /// the partial result that reads as a bug later unless it is said out
    /// loud. [`WidgetEditOutcome::siblings_untouched`] is that disclosure.
    ///
    /// # Errors
    ///
    /// `EditError::FieldNotFound`; `EditError::WidgetIndexOutOfRange`;
    /// `EditError::WidgetRectMissing` when a geometry edit is asked of a
    /// widget that has no usable `/Rect` to change (§12.5.2 requires one, and
    /// inventing coordinates for a broken annotation would be fabricating
    /// geometry the file never had); `EditError::FieldRectDegenerate` for a
    /// zero-or-negative-area rectangle; plus the encryption and **strict**
    /// certification guards.
    pub fn edit_widget(
        &mut self,
        fqn: &str,
        index: usize,
        edit: &WidgetEdit,
    ) -> Result<WidgetEditOutcome, H::Error> {
        Ok(crate::verbs::widget_edit::edit_widget(
            self.session,
            fqn,
            index,
            edit,
        )?)
    }
}
