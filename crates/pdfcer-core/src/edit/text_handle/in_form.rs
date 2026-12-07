//! Text-run surgery inside a form XObject.

use super::TextEditsMut;
use crate::edit::*;

impl TextEditsMut<'_> {
    /// **Move one text run inside a form XObject** — the form-scoped twin of
    /// [`Self::move_text_run`].
    ///
    /// **On a SolidWorks set the title block IS a form**, drawn on every
    /// sheet, so the container the whole request is about is precisely the one
    /// where a page-only verb would not reach. A page-scoped
    /// [`Self::move_text_run`] alone would have answered the request
    /// everywhere except where it was asked.
    ///
    /// Note what one call does: the form's stream is shared, so moving a run
    /// in it moves that run on **every page the form is drawn on**.
    /// [`FormSurgeryOutcome::invocations`] is the count that says how many,
    /// and a shell should show it.
    ///
    /// `dx`/`dy` are a **page-space** delta.
    ///
    /// # Errors
    ///
    /// As [`EditSession::move_node_in_form`], plus every refusal
    /// [`Self::move_text_run`] raises.
    pub fn move_text_run_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        run_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::MoveTextRun,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let text = EditSession::leaf_as_text(model, object_index)?;
                Ok(crate::vector::plan_move_text_run(
                    stream, text, run_index, dx, dy,
                )?)
            },
        )
    }

    /// [`Self::move_text_runs`] for a text object inside a form XObject — the
    /// set twin of [`Self::move_text_run_in_form`], with the same shared-stream
    /// reach reported in the outcome.
    ///
    /// # Errors
    ///
    /// As [`Self::move_text_runs`] and [`Self::move_text_run_in_form`].
    pub fn move_text_runs_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        runs: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::MoveTextRun,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let text = EditSession::leaf_as_text(model, object_index)?;
                Ok(crate::vector::plan_move_text_runs(
                    stream, text, runs, dx, dy,
                )?)
            },
        )
    }

    /// **Delete one text run inside a form XObject** — the form-scoped twin of
    /// [`Self::delete_text_run`].
    ///
    /// # Why this arrives with a MOVE verb rather than with its own
    ///
    /// The crate shipped six `*_in_form` verbs and they were five moves plus
    /// one whole-object delete, so inside a form the Part and Node rungs could
    /// **move and not delete** while on the page they could do both. The shell
    /// declined both gestures and pointed at the whole-shape escape.
    ///
    /// An asymmetry in one direction is a gap; an asymmetry that runs the
    /// opposite way inside a different container is a trap, because the
    /// operator learns a rule on page content and it stops being true when the
    /// same content is inside a title block (`R245`).
    ///
    /// Deleting inside a shared form removes the run from **every page the
    /// form is drawn on** — see [`EditSession::delete_objects_in_form`] for why that
    /// is the one to put a count in front of.
    ///
    /// # Errors
    ///
    /// As [`EditSession::move_node_in_form`], plus every refusal
    /// [`Self::delete_text_run`] raises.
    pub fn delete_text_run_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        run_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        let this = &mut *self.session;
        this.form_surgery_inner(
            CommandKind::DeleteTextRun,
            page_index,
            leaf_index,
            |stream, model, object_index| {
                let text = EditSession::leaf_as_text(model, object_index)?;
                Ok(crate::vector::plan_delete_text_run(
                    stream, text, run_index,
                )?)
            },
        )
    }
}
