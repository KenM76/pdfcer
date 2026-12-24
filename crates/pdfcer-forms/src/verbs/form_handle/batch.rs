//! Batch widget verbs on [`FormsMut`]: several widgets moved or deleted as
//! ONE undo entry, all-or-nothing.

use super::prelude::*;
use super::{FormsHost, FormsMut};
use pdfcer_session::batch::all_or_nothing;
use std::collections::BTreeSet;

impl<H: FormsHost> FormsMut<'_, H> {
    /// **Move several form-field widgets**, each by its own page-space
    /// `(dx, dy)`, as ONE undo entry.
    ///
    /// Each entry is `(fqn, index, dx, dy)` with [`Self::move_widget`]'s
    /// meaning. Results are in input order. A widget named twice moves by
    /// the sum of its deltas.
    ///
    /// [`WidgetMove::siblings_left_behind`] counts only widgets of the field
    /// that are **not** in this batch, so moving every box of a field
    /// together discloses none left behind.
    ///
    /// # Errors
    ///
    /// Any [`Self::move_widget`] refusal, for the first target that refuses;
    /// nothing is moved. A selection of more than
    /// [`MAX_UNDO_DEPTH`](pdfcer_session::apply::MAX_UNDO_DEPTH) entries is
    /// refused before anything runs.
    pub fn move_widgets_each(
        &mut self,
        moves: &[(&str, usize, f64, f64)],
    ) -> Result<Vec<WidgetMove>, H::Error> {
        let mut moved: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for &(fqn, index, _, _) in moves {
            moved.entry(fqn).or_default().insert(index);
        }
        all_or_nothing(
            self.session,
            moves,
            CommandKind::MoveWidget,
            |s, &(fqn, index, dx, dy)| {
                let mut m = crate::verbs::widget_place::move_widget(s, fqn, index, dx, dy)?;
                let also_moving = moved.get(fqn).map_or(0, |set| set.len() - 1);
                m.siblings_left_behind = m.siblings_left_behind.saturating_sub(also_moving);
                Ok::<_, FormEditError>(Some(m))
            },
        )
        .map_err(|e| FormEditError::from(e).into())
    }

    /// **Delete several form-field boxes**, across fields, as ONE undo
    /// entry, all-or-nothing.
    ///
    /// Each entry is `(fqn, index)` with the index **as the caller selected
    /// it**, before any deletion: the verb deletes each field's boxes
    /// highest index first, so [`Self::delete_widget`]'s renumbering of later
    /// boxes never shifts a target. A box named twice is deleted once. The
    /// result has one [`FieldDeletion`] per distinct box, in input order;
    /// deleting a field's last box removes the field, as
    /// [`Self::delete_widget`] does.
    ///
    /// # Errors
    ///
    /// [`FormEditError::FieldNotFound`] or
    /// [`FormEditError::WidgetIndexOutOfRange`] for any entry, checked before
    /// anything is deleted; otherwise any [`Self::delete_widget`] refusal,
    /// with nothing deleted. A selection of more than
    /// [`MAX_UNDO_DEPTH`](pdfcer_session::apply::MAX_UNDO_DEPTH) boxes is
    /// refused.
    pub fn delete_widgets(
        &mut self,
        boxes: &[(&str, usize)],
    ) -> Result<Vec<FieldDeletion>, H::Error> {
        let mut distinct: Vec<(&str, usize)> = Vec::with_capacity(boxes.len());
        for &b in boxes {
            if !distinct.contains(&b) {
                distinct.push(b);
            }
        }
        for &(fqn, index) in &distinct {
            let widgets = deletion_preflight(self.session.core(), fqn)?.widgets.len();
            if index >= widgets {
                return Err(FormEditError::WidgetIndexOutOfRange {
                    name: fqn.to_owned(),
                    index,
                    widgets,
                }
                .into());
            }
        }
        let mut order = distinct.clone();
        order.sort_by(|a, b| a.0.cmp(b.0).then(b.1.cmp(&a.1)));
        let done = all_or_nothing(
            self.session,
            &order,
            CommandKind::DeleteFormField,
            |s, &(fqn, i)| {
                crate::verbs::delete_widget(s, fqn, i).map(|d| Some(((fqn, i), d)))
            },
        )
        .map_err(FormEditError::from)?;
        let by_box: BTreeMap<(&str, usize), FieldDeletion> = done.into_iter().collect();
        Ok(distinct
            .iter()
            .filter_map(|b| by_box.get(b).copied())
            .collect())
    }
}
