//! `FormsMut::move_widget_to_field`: the body is `pdfcer_forms::verbs::regroup`.

use super::{EditError, FormsMut};
pub use pdfcer_forms::verbs::regroup::WidgetRegroup;

impl FormsMut<'_> {
    /// **Move one radio button into another radio group** as one undoable
    /// command.
    ///
    /// Widget `index` of radio field `fqn` (numbered as
    /// [`pdfcer_forms::forms::Field::widgets`] lists them) becomes a member of radio field
    /// `target_fqn`. The widget keeps its object number and its place in its
    /// page's `/Annots`; only its `/Parent` and the two fields' member lists
    /// change.
    ///
    /// - Its on-state is kept unless a member of the target already exports
    ///   it; then it is renamed to the lowest free `stem` + `n` throughout
    ///   its `/AP` (`/N`, `/D`, `/R`), copying a shared appearance
    ///   dictionary inline rather than renaming it for its other users.
    /// - It shows selected only if the target's `/V` is its on-state.
    /// - A source left with no buttons is removed from the form, as
    ///   `Self::delete_field` would remove it; a source that survives and
    ///   was selected on this button becomes unselected.
    /// - A target that is one merged field+widget is first split into a
    ///   field with one kid, as a paste into it would.
    /// - A `target_fqn` that names no field (nor a grouping node) becomes a
    ///   new radio group with this button its only member
    ///   ([`WidgetRegroup::target_created`]): it takes the source's `/Ff`
    ///   (radio bits, read-only, required), and is selected on the button
    ///   when the source was. Its grouping nodes are created as
    ///   `Self::add_radio_button` would create them.
    ///
    /// # Errors
    ///
    /// - [`EditError::FieldNotFound`] when `fqn` is not a field.
    /// - `NameIsGroupingNode` or `FieldPathCrossesTerminal` (as a
    ///   [`pdfcer_forms::forms_author::FormAuthorError`]) when `target_fqn` names no field
    ///   and cannot become one.
    /// - [`EditError::NotARadioGroup`] when either is not a radio group.
    /// - [`EditError::WidgetAlreadyInField`] when they are the same field.
    /// - [`EditError::RadioGroupUsesPositionalOpt`] when either carries
    ///   `/Opt`, whose entries the on-states index (§12.7.4.2.4).
    /// - [`EditError::WidgetIndexOutOfRange`] for a bad `index`.
    /// - The encryption and strict certification guards.
    pub fn move_widget_to_field(
        &mut self,
        fqn: &str,
        index: usize,
        target_fqn: &str,
    ) -> Result<WidgetRegroup, EditError> {
        pdfcer_forms::verbs::regroup::move_widget_to_field(self.session, fqn, index, target_fqn)
            .map_err(EditError::from)
    }
}
