//! The text-editing feature handle: page-content text edits (replace, add,
//! place, restyle, reflow, block text, run surgery, find), reached as
//! `session.text()` (queries and previews) or `session.text_mut()` (edits).
//! FreeText annotations stay on [`Annotations`].
//! The accessors are `text`/`text_mut` because no existing `EditSession`
//! method uses either name, so no forwarder shadows an accessor.
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`], deleted when `pdfcer-gui` reports the migration
//! (decision 234 item 3a).

mod add;
mod error;
mod find;
mod format;
mod host;
mod in_form;
mod preview;
mod replace;
mod runs;
#[cfg(test)]
mod span_tests;

pub use format::set_format;

use crate::edit::*;

/// Read-only text queries and previews on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::text`].
#[derive(Debug, Clone, Copy)]
pub struct TextEdits<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Text edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::text_mut`].
#[derive(Debug)]
pub struct TextEditsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The text queries and previews of this session.
    pub fn text(&self) -> TextEdits<'_> {
        TextEdits { session: self }
    }

    /// The text edits of this session.
    pub fn text_mut(&mut self) -> TextEditsMut<'_> {
        TextEditsMut { session: self }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`TextEditsMut::edit_text`].
    #[deprecated(since = "0.194.0", note = "use `text_mut().edit_text`; forwarder: gui")]
    pub fn edit_text(
        &mut self,
        req: &crate::text_edit::EditRequest,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::EditReport, crate::text_edit::EditError> {
        self.text_mut().edit_text(req, opts)
    }

    /// Forwarder for [`TextEdits::edit_text_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().edit_text_preview`; forwarder: gui"
    )]
    pub fn edit_text_preview(
        &self,
        req: &crate::text_edit::EditRequest,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::TextEditPreview, crate::text_edit::EditError> {
        self.text().edit_text_preview(req, opts)
    }

    /// Forwarder for [`TextEdits::edit_capability`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().edit_capability`; forwarder: gui"
    )]
    pub fn edit_capability(
        &self,
        page_index: usize,
        span: crate::span::ByteSpan,
    ) -> Result<(), crate::text_edit::EditError> {
        self.text().edit_capability(page_index, span)
    }

    /// Forwarder for [`TextEditsMut::format_text`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().format_text`; forwarder: gui"
    )]
    pub fn format_text(
        &mut self,
        req: &crate::text_edit::FormatRequest,
        opts: &crate::text_edit::FormatOptions,
    ) -> Result<crate::text_edit::FormatReport, crate::text_edit::FormatError> {
        self.text_mut().format_text(req, opts)
    }

    /// Forwarder for [`TextEdits::preview_style_resolution`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().preview_style_resolution`; forwarder: gui"
    )]
    pub fn preview_style_resolution(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
        want: crate::text_edit::StyleSynthesis,
    ) -> Result<crate::text_edit::StyleResolution, crate::text_edit::FormatError> {
        self.text()
            .preview_style_resolution(page_index, find, pinned_span, want)
    }

    /// Forwarder for [`TextEdits::preview_style_ladder`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().preview_style_ladder`; forwarder: gui"
    )]
    pub fn preview_style_ladder(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
        want: impl Into<crate::text_edit::StyleTarget>,
        options: &crate::text_edit::FormatOptions,
    ) -> Result<crate::text_edit::StyleLadder, crate::text_edit::FormatError> {
        self.text()
            .preview_style_ladder(page_index, find, pinned_span, want, options)
    }

    /// Forwarder for [`TextEdits::preview_style_ladder_with_donors`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().preview_style_ladder_with_donors`; forwarder: gui"
    )]
    pub fn preview_style_ladder_with_donors(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
        want: impl Into<crate::text_edit::StyleTarget>,
        options: &crate::text_edit::FormatOptions,
        donors: &[crate::font_embed::FontEmbedPlan],
    ) -> Result<crate::text_edit::StyleLadder, crate::text_edit::FormatError> {
        self.text().preview_style_ladder_with_donors(
            page_index,
            find,
            pinned_span,
            want,
            options,
            donors,
        )
    }

    /// Forwarder for [`TextEdits::preview_font_resources`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().preview_font_resources`; forwarder: gui"
    )]
    pub fn preview_font_resources(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
    ) -> Result<crate::text_edit::FontPreflight, crate::text_edit::FormatError> {
        self.text()
            .preview_font_resources(page_index, find, pinned_span)
    }

    /// Forwarder for [`TextEdits::preview_font_resources_for`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().preview_font_resources_for`; forwarder: gui"
    )]
    pub fn preview_font_resources_for(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
        candidate: &str,
    ) -> Result<crate::text_edit::FontPreflight, crate::text_edit::FormatError> {
        self.text()
            .preview_font_resources_for(page_index, find, pinned_span, candidate)
    }

    /// Forwarder for [`TextEdits::run_repertoire`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().run_repertoire`; forwarder: gui"
    )]
    pub fn run_repertoire(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
    ) -> Result<crate::text_edit::RunRepertoire, crate::text_edit::FormatError> {
        self.text().run_repertoire(page_index, find, pinned_span)
    }

    /// Forwarder for [`TextEdits::run_repertoire_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().run_repertoire_with`; forwarder: gui"
    )]
    pub fn run_repertoire_with(
        &self,
        page_index: usize,
        find: &str,
        pinned_span: Option<crate::span::ByteSpan>,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::RunRepertoire, crate::text_edit::FormatError> {
        self.text()
            .run_repertoire_with(page_index, find, pinned_span, opts)
    }

    /// Forwarder for [`TextEditsMut::reflow_block`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().reflow_block`; forwarder: gui"
    )]
    pub fn reflow_block(
        &mut self,
        page_index: usize,
        block_index: usize,
        req: &crate::text_edit::ReflowRequest,
    ) -> Result<crate::text_edit::ReflowApplyReport, crate::text_edit::ReflowApplyError> {
        self.text_mut().reflow_block(page_index, block_index, req)
    }

    /// Forwarder for [`TextEditsMut::add_text`].
    #[deprecated(since = "0.194.0", note = "use `text_mut().add_text`; forwarder: gui")]
    pub fn add_text(
        &mut self,
        req: &crate::text_edit::AddTextRequest,
    ) -> Result<crate::text_edit::AddTextReport, crate::text_edit::AddTextError> {
        self.text_mut().add_text(req)
    }

    /// Forwarder for [`TextEditsMut::place_text`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().place_text`; forwarder: gui"
    )]
    pub fn place_text(
        &mut self,
        text: &str,
        template: &crate::text_edit::PageTemplate,
        position: crate::pageops::InsertPosition,
    ) -> Result<crate::text_edit::PlaceTextReport, crate::text_edit::PlaceTextError> {
        self.text_mut().place_text(text, template, position)
    }

    /// Forwarder for [`TextEditsMut::delete_text_run`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().delete_text_run`; forwarder: gui"
    )]
    pub fn delete_text_run(
        &mut self,
        page_index: usize,
        object_index: usize,
        run_index: usize,
    ) -> Result<Vec<String>, EditError> {
        self.text_mut()
            .delete_text_run(page_index, object_index, run_index)
    }

    /// Forwarder for [`TextEditsMut::split_text_object`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().split_text_object`; forwarder: gui"
    )]
    pub fn split_text_object(
        &mut self,
        page_index: usize,
        object_index: usize,
        before_runs: &[usize],
    ) -> Result<Vec<String>, EditError> {
        self.text_mut()
            .split_text_object(page_index, object_index, before_runs)
    }

    /// Forwarder for [`TextEditsMut::text_object_split_refusal`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().text_object_split_refusal`; forwarder: gui"
    )]
    pub fn text_object_split_refusal(
        &mut self,
        page_index: usize,
        object_index: usize,
        before_runs: &[usize],
    ) -> Result<Option<crate::vector::VectorEditError>, EditError> {
        self.text_mut()
            .text_object_split_refusal(page_index, object_index, before_runs)
    }

    /// Forwarder for [`TextEditsMut::text_object_split_plan`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().text_object_split_plan`; forwarder: gui"
    )]
    pub fn text_object_split_plan(
        &mut self,
        page_index: usize,
        object_index: usize,
        granularity: crate::vector::SplitGranularity,
    ) -> Result<(Vec<usize>, Vec<String>), EditError> {
        self.text_mut()
            .text_object_split_plan(page_index, object_index, granularity)
    }

    /// Forwarder for [`TextEditsMut::move_text_run`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().move_text_run`; forwarder: gui"
    )]
    pub fn move_text_run(
        &mut self,
        page_index: usize,
        object_index: usize,
        run_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        self.text_mut()
            .move_text_run(page_index, object_index, run_index, dx, dy)
    }

    /// Forwarder for [`TextEditsMut::set_text_run_width`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().set_text_run_width`; forwarder: gui"
    )]
    pub fn set_text_run_width(
        &mut self,
        page_index: usize,
        object_index: usize,
        run_index: usize,
        width_pts: f64,
    ) -> Result<crate::text_edit::FormatReport, crate::text_edit::FormatError> {
        self.text_mut()
            .set_text_run_width(page_index, object_index, run_index, width_pts)
    }

    /// Forwarder for [`TextEditsMut::merge_text_runs`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().merge_text_runs`; forwarder: gui"
    )]
    pub fn merge_text_runs(
        &mut self,
        page_index: usize,
        object_index: usize,
        runs: &[usize],
        opts: &crate::text_edit::MergeOptions,
    ) -> Result<crate::text_edit::MergeReport, crate::text_edit::FormatError> {
        self.text_mut()
            .merge_text_runs(page_index, object_index, runs, opts)
    }

    /// Forwarder for [`TextEditsMut::move_text_runs`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().move_text_runs`; forwarder: gui"
    )]
    pub fn move_text_runs(
        &mut self,
        page_index: usize,
        object_index: usize,
        runs: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        self.text_mut()
            .move_text_runs(page_index, object_index, runs, dx, dy)
    }

    /// Forwarder for [`TextEditsMut::move_text_run_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().move_text_run_in_form`; forwarder: gui"
    )]
    pub fn move_text_run_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        run_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.text_mut()
            .move_text_run_in_form(page_index, leaf_index, run_index, dx, dy)
    }

    /// Forwarder for [`TextEditsMut::move_text_runs_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().move_text_runs_in_form`; forwarder: gui"
    )]
    pub fn move_text_runs_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        runs: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.text_mut()
            .move_text_runs_in_form(page_index, leaf_index, runs, dx, dy)
    }

    /// Forwarder for [`TextEditsMut::delete_text_run_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().delete_text_run_in_form`; forwarder: gui"
    )]
    pub fn delete_text_run_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        run_index: usize,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.text_mut()
            .delete_text_run_in_form(page_index, leaf_index, run_index)
    }

    /// Forwarder for [`TextEditsMut::find_text`].
    #[deprecated(since = "0.194.0", note = "use `text_mut().find_text`; forwarder: gui")]
    pub fn find_text(&mut self, needle: &str, case_insensitive: bool) -> Vec<TextMatch> {
        self.text_mut().find_text(needle, case_insensitive)
    }

    /// Forwarder for [`TextEditsMut::find_text_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().find_text_with`; forwarder: gui"
    )]
    pub fn find_text_with(&mut self, needle: &str, options: &TextSearchOptions) -> Vec<TextMatch> {
        self.text_mut().find_text_with(needle, options)
    }

    /// Forwarder for [`TextEditsMut::search_text`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().search_text`; forwarder: gui"
    )]
    pub fn search_text(&mut self, needle: &str, options: &TextSearchOptions) -> TextSearch {
        self.text_mut().search_text(needle, options)
    }

    /// Forwarder for [`TextEditsMut::edit_block_text`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().edit_block_text`; forwarder: gui"
    )]
    pub fn edit_block_text(
        &mut self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &crate::text_edit::BlockEditOptions,
    ) -> Result<crate::text_edit::BlockEditReport, crate::text_edit::BlockEditError> {
        self.text_mut()
            .edit_block_text(page_index, block_index, text, opts)
    }

    /// Forwarder for [`TextEdits::edit_block_text_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().edit_block_text_preview`; forwarder: gui"
    )]
    pub fn edit_block_text_preview(
        &self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &crate::text_edit::BlockEditOptions,
    ) -> Result<crate::text_edit::BlockEditPreview, crate::text_edit::BlockEditError> {
        self.text()
            .edit_block_text_preview(page_index, block_index, text, opts)
    }

    /// Forwarder for [`TextEdits::block_at_point`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().block_at_point`; forwarder: gui"
    )]
    pub fn block_at_point(
        &self,
        page_index: usize,
        x: f64,
        y: f64,
    ) -> Result<Option<crate::text_edit::BlockHit>, crate::text_edit::BlockEditError> {
        self.text().block_at_point(page_index, x, y)
    }

    /// Forwarder for [`TextEditsMut::format_texts`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().format_texts`; forwarder: gui"
    )]
    pub fn format_texts(
        &mut self,
        reqs: &[crate::text_edit::FormatRequest],
        opts: &crate::text_edit::FormatOptions,
    ) -> Result<crate::text_edit::FormatBatch, crate::text_edit::FormatBatchError> {
        self.text_mut().format_texts(reqs, opts)
    }

    /// Forwarder for [`TextEdits::recognised_block_at_point`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().recognised_block_at_point`; forwarder: gui"
    )]
    pub fn recognised_block_at_point(
        &self,
        page_index: usize,
        x: f64,
        y: f64,
    ) -> Result<Option<crate::text_edit::RecognisedBlockHit>, crate::text_edit::BlockEditError>
    {
        self.text().recognised_block_at_point(page_index, x, y)
    }

    /// Forwarder for [`TextEditsMut::edit_recognised_block_text`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().edit_recognised_block_text`; forwarder: gui"
    )]
    pub fn edit_recognised_block_text(
        &mut self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::RecognisedBlockEditReport, crate::text_edit::BlockEditError> {
        self.text_mut()
            .edit_recognised_block_text(page_index, block_index, text, opts)
    }

    /// Forwarder for [`TextEdits::edit_recognised_block_text_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().edit_recognised_block_text_preview`; forwarder: gui"
    )]
    pub fn edit_recognised_block_text_preview(
        &self,
        page_index: usize,
        block_index: usize,
        text: &str,
        opts: &crate::text_edit::EditOptions,
    ) -> Result<crate::text_edit::RecognisedBlockEditPreview, crate::text_edit::BlockEditError>
    {
        self.text()
            .edit_recognised_block_text_preview(page_index, block_index, text, opts)
    }

    /// Forwarder for [`TextEdits::edit_capability_for`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text().edit_capability_for`; forwarder: gui"
    )]
    pub fn edit_capability_for(
        &self,
        page_index: usize,
        span: ByteSpan,
        target: crate::text_edit::EditTarget,
    ) -> Result<(), crate::text_edit::EditError> {
        self.text().edit_capability_for(page_index, span, target)
    }

    /// Forwarder for [`TextEditsMut::set_text_run_width_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().set_text_run_width_in_form`; forwarder: gui"
    )]
    pub fn set_text_run_width_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        run_index: usize,
        width_pts: f64,
    ) -> Result<FormTextOutcome<crate::text_edit::FormatReport>, crate::text_edit::FormatError>
    {
        self.text_mut()
            .set_text_run_width_in_form(page_index, leaf_index, run_index, width_pts)
    }

    /// Forwarder for [`TextEditsMut::merge_text_runs_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().merge_text_runs_in_form`; forwarder: gui"
    )]
    pub fn merge_text_runs_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        runs: &[usize],
        opts: &crate::text_edit::MergeOptions,
    ) -> Result<FormTextOutcome<crate::text_edit::MergeReport>, crate::text_edit::FormatError> {
        self.text_mut()
            .merge_text_runs_in_form(page_index, leaf_index, runs, opts)
    }

    /// Forwarder for [`TextEditsMut::split_text_object_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().split_text_object_in_form`; forwarder: gui"
    )]
    pub fn split_text_object_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        before_runs: &[usize],
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.text_mut()
            .split_text_object_in_form(page_index, leaf_index, before_runs)
    }

    /// Forwarder for [`TextEditsMut::text_object_split_plan_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `text_mut().text_object_split_plan_in_form`; forwarder: gui"
    )]
    pub fn text_object_split_plan_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
        granularity: crate::vector::SplitGranularity,
    ) -> Result<(Vec<usize>, Vec<String>), EditError> {
        self.text_mut()
            .text_object_split_plan_in_form(page_index, leaf_index, granularity)
    }
}
