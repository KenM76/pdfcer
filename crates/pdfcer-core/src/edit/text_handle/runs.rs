//! Text-run surgery: delete, split, move, resize and merge runs.

use super::TextEditsMut;
use crate::edit::*;

impl TextEditsMut<'_> {
    /// **Delete ONE text run** — one show operator — out of a text object,
    /// leaving every other run inside the same `BT`…`ET` byte-verbatim. A CAD
    /// exporter may put every label on a sheet in one text object, so
    /// object-granular deletion cannot remove "a label".
    ///
    /// `run_index` is into [`TextObject::runs`](crate::vector::TextObject::runs)
    /// in content order — the same numbering the hit test returns.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] — including
    /// [`TextRunOutOfRange`](crate::vector::VectorEditError::TextRunOutOfRange)
    /// and
    /// [`DeleteWouldMoveNextRun`](crate::vector::VectorEditError::DeleteWouldMoveNextRun),
    /// the §9.4.2 guard: a following run with no positioning operator of its own
    /// starts where this one ends, so removing this one would slide it (remedy:
    /// delete the later run first) — plus the non-text-target refusal,
    /// [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    /// [`EditError::VectorEditContent`], [`EditError::DocumentEncrypted`],
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens before
    /// any mutation (rule 4).
    pub fn delete_text_run(
        &mut self,
        page_index: usize,
        object_index: usize,
        run_index: usize,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::DeleteTextRun, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let text = vector_object_as_text(obj, object_index)?;
            Ok(crate::vector::plan_delete_text_run(
                stream, text, run_index,
            )?)
        })
    }

    /// **Cut the text object at `object_index` into several**, so each piece
    /// can be moved, styled, reflowed and edited without disturbing its
    /// neighbours. A CAD exporter may put a whole sheet in one `BT`…`ET` with a
    /// chain of relative `Td` steps, leaving no handle for one line and coupling
    /// every run to its predecessor.
    ///
    /// `before_runs` names the runs to start a new text object AT, indexed into
    /// [`TextObject::runs`](crate::vector::TextObject::runs) in content order;
    /// [`Self::text_object_split_plan`] computes them for the bulk granularities.
    ///
    /// `ET BT <the run's own Tm>` is inserted before each named run and nothing
    /// else changes: `BT` resets only the text and line matrices (§9.4.1 Table
    /// 107), and everything else a text object depends on is graphics state
    /// (§9.3). Reasoning on
    /// [`plan_split_text_object`](crate::vector::plan_split_text_object).
    ///
    /// **Indices shift:** a split at `n` points leaves the original at
    /// `object_index`, puts the pieces at `object_index + 1 ..= object_index + n`,
    /// and renumbers every later object by `+n`.
    ///
    /// The text on a CAD drawing is **pdf dimensions** (rule 15); this re-frames
    /// how it is stored and does not re-measure it.
    /// [`Self::text_object_split_refusal`] runs this verb's own planner without
    /// committing, so a shell can grey the command first (`R221`).
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping
    /// [`EmptySplit`](crate::vector::VectorEditError::EmptySplit),
    /// [`TextRunOutOfRange`](crate::vector::VectorEditError::TextRunOutOfRange),
    /// [`SplitAtObjectStart`](crate::vector::VectorEditError::SplitAtObjectStart),
    /// [`SplitRunInheritsPosition`](crate::vector::VectorEditError::SplitRunInheritsPosition),
    /// [`SplitAtLineShowOperator`](crate::vector::VectorEditError::SplitAtLineShowOperator)
    /// or
    /// [`SplitInsideMarkedContent`](crate::vector::VectorEditError::SplitInsideMarkedContent);
    /// plus the non-text-target refusal, [`EditError::PageOutOfRange`],
    /// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`],
    /// [`EditError::CertificationForbidsChange`]. The whole split is refused,
    /// before any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The [disclosures](crate::vector::PlannedEdit::disclosures) — empty: the
    /// surgery infers nothing. The line inference is disclosed by
    /// [`Self::text_object_split_plan`].
    pub fn split_text_object(
        &mut self,
        page_index: usize,
        object_index: usize,
        before_runs: &[usize],
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::SplitTextObject, page_index, |stream, model| {
            plan_text_split(stream, model, object_index, before_runs)
        })
    }

    /// Whether [`Self::split_text_object`] would refuse to cut before
    /// `before_runs`, and why — without mutating anything, so a shell can
    /// grey the command and show the reason before the press. Pass the cuts
    /// [`Self::text_object_split_plan`] returned to preflight a bulk split.
    ///
    /// Runs the split's own planner against the page's current content, so
    /// it answers every refusal the press would give, including the two that
    /// need the content stream:
    /// [`SplitAtLineShowOperator`](crate::vector::VectorEditError::SplitAtLineShowOperator)
    /// and
    /// [`SplitInsideMarkedContent`](crate::vector::VectorEditError::SplitInsideMarkedContent).
    /// No cuts at all answers
    /// [`EmptySplit`](crate::vector::VectorEditError::EmptySplit).
    ///
    /// # Returns
    ///
    /// `Ok(None)` when the split would succeed; `Ok(Some(refusal))` with the
    /// first refusal of these cuts, the same value the press would wrap in
    /// [`EditError::VectorEdit`].
    ///
    /// # Errors
    ///
    /// The document- and page-level refusals the press would also give, as
    /// errors rather than a refusal of the cuts: [`EditError::PageOutOfRange`],
    /// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`],
    /// [`EditError::CertificationForbidsChange`], and [`EditError::VectorEdit`]
    /// for an object index that names no object or a non-text object.
    pub fn text_object_split_refusal(
        &mut self,
        page_index: usize,
        object_index: usize,
        before_runs: &[usize],
    ) -> Result<Option<crate::vector::VectorEditError>, EditError> {
        let this = &mut *self.session;
        use crate::vector::VectorEditError as V;
        match this.vector_surgery_inner(None, page_index, |stream, model| {
            plan_text_split(stream, model, object_index, before_runs)
        }) {
            Ok(_) => Ok(None),
            Err(EditError::VectorEdit(e @ (V::ObjectOutOfRange { .. } | V::NotAPath { .. }))) => {
                Err(e.into())
            }
            Err(EditError::VectorEdit(refusal)) => Ok(Some(refusal)),
            Err(other) => Err(other),
        }
    }

    /// Where a bulk [`Self::split_text_object`] would cut, and what pdfcer
    /// inferred to get there — computed without mutating anything.
    ///
    /// Returns the ascending run indices to pass to
    /// [`Self::split_text_object`], paired with the disclosures owed.
    /// [`SplitGranularity::Line`](crate::vector::SplitGranularity::Line) is an
    /// **inference** — an untagged stream does not say where its lines are
    /// (§14.8), so runs are grouped by baseline — and is disclosed here, where
    /// the guess is made (rule 4).
    /// [`SplitGranularity::Run`](crate::vector::SplitGranularity::Run) infers
    /// nothing and discloses nothing.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    /// [`EditError::VectorEditContent`], or [`EditError::VectorEdit`] wrapping
    /// [`ObjectOutOfRange`](crate::vector::VectorEditError::ObjectOutOfRange)
    /// / the non-text-target refusal. Nothing is mutated on any path.
    pub fn text_object_split_plan(
        &mut self,
        page_index: usize,
        object_index: usize,
        granularity: crate::vector::SplitGranularity,
    ) -> Result<(Vec<usize>, Vec<String>), EditError> {
        let this = &mut *self.session;
        let model = this.objects_mut().page_objects(page_index)?;
        let count = model.objects.len();
        let obj = model.objects.get(object_index).ok_or(
            crate::vector::VectorEditError::ObjectOutOfRange {
                index: object_index,
                count,
            },
        )?;
        let text = vector_object_as_text(obj, object_index)?;
        Ok(split_plan_of(text, granularity))
    }

    /// **Move ONE text run** — one show operator — inside a text object by a
    /// page-space `(dx, dy)`, leaving every other run inside the same `BT`…`ET`
    /// byte-verbatim and in place.
    ///
    /// `run_index` is into [`TextObject::runs`](crate::vector::TextObject::runs)
    /// in content order — the numbering [`Self::delete_text_run`] and
    /// [`hit_test_text_runs`](crate::vector::hit_test_text_runs) use. Nothing
    /// renumbers. `dx`/`dy` are page-space, as for [`EditSession::move_subpath`];
    /// composing through the CTM and text matrix is this verb's job. Text on a CAD
    /// title block is **pdf dimensions** (rule 15): this moves it, never
    /// re-measures it. Pre-check with
    /// [`text_run_move_refusal`](crate::vector::text_run_move_refusal), the guard
    /// this verb runs (`R221`).
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] wrapping
    /// [`TextRunOutOfRange`](crate::vector::VectorEditError::TextRunOutOfRange),
    /// [`TextRunHasNoPositionOfItsOwn`](crate::vector::VectorEditError::TextRunHasNoPositionOfItsOwn)
    /// (the run's origin is the previous run's advance, §9.4.2),
    /// [`MoveWouldMoveNextRun`](crate::vector::VectorEditError::MoveWouldMoveNextRun)
    /// (the next run's is this one's),
    /// [`DegenerateCtm`](crate::vector::VectorEditError::DegenerateCtm) or
    /// [`DegenerateTextMatrix`](crate::vector::VectorEditError::DegenerateTextMatrix);
    /// plus the non-text-target refusal, [`EditError::PageOutOfRange`],
    /// [`EditError::VectorEditNoContents`], [`EditError::VectorEditContent`],
    /// [`EditError::DocumentEncrypted`],
    /// [`EditError::CertificationForbidsChange`]. Every refusal happens before
    /// any mutation (rule 4).
    ///
    /// # Returns
    ///
    /// The [disclosures](crate::vector::PlannedEdit::disclosures) owed — empty
    /// when existing operands could be adjusted, otherwise one sentence per
    /// inserted positioning operator. The caller must surface them (rule 4).
    pub fn move_text_run(
        &mut self,
        page_index: usize,
        object_index: usize,
        run_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveTextRun, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let text = vector_object_as_text(obj, object_index)?;
            Ok(crate::vector::plan_move_text_run(
                stream, text, run_index, dx, dy,
            )?)
        })
    }

    /// **Set a text run's width** on the page, in points, by adjusting its
    /// horizontal scaling (`Tz`, §9.3.4) — box resize on an OCR word.
    ///
    /// The run's origin stays where it is, and nothing after it moves: the
    /// change in advance is pinned with a compensating `TJ` number
    /// ([`FollowerDisposition::Pin`](crate::text_edit::FollowerDisposition::Pin)),
    /// so a successor that inherits its origin from this run's end is not
    /// dragged along. Every other text-state value, **including the render
    /// mode**, is left as it was, so an OCR word at `3 Tr` stays invisible.
    ///
    /// `object_index` / `run_index` are the numbering
    /// [`Self::move_text_run`] uses. `width_pts` is measured along the run's
    /// own baseline in page space — through its `Tm` and the object's CTM —
    /// so a rotated run is sized along its rotation.
    ///
    /// The scale is absolute, not relative: it is computed from the run's
    /// advance at `Tz 100` with its own font, size, `Tc` and `Tw`, so a `Tz`
    /// already on the run is replaced, never compounded.
    ///
    /// Pre-check with
    /// [`text_run_width_refusal`](crate::vector::text_run_width_refusal), the
    /// guard this verb runs first. One undo entry, `CommandKind::FormatText`.
    ///
    /// # Errors
    ///
    /// [`FormatError::BadTargetWidth`](crate::text_edit::FormatError::BadTargetWidth)
    /// for a width that is not a finite number above 0;
    /// [`FormatError::TextRun`](crate::text_edit::FormatError::TextRun) for an
    /// object or run out of range, a non-text object, or a run with no
    /// baseline length;
    /// [`FormatError::NoAdvanceWidth`](crate::text_edit::FormatError::NoAdvanceWidth)
    /// when the font gives the run no width to scale;
    /// [`FormatError::WidthFitKerned`](crate::text_edit::FormatError::WidthFitKerned)
    /// for a `TJ` with position adjustments; plus what
    /// [`Self::format_text`] raises. Every refusal happens before any
    /// mutation.
    ///
    /// # Returns
    ///
    /// The format report: `h_scale_change` carries the old and new
    /// percentages, and `disclosures` includes a sentence naming the width.
    pub fn set_text_run_width(
        &mut self,
        page_index: usize,
        object_index: usize,
        run_index: usize,
        width_pts: f64,
    ) -> Result<crate::text_edit::FormatReport, crate::text_edit::FormatError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(crate::text_edit::FormatError::Encrypted);
        }
        use crate::text_edit::FormatError as FmtError;
        if !(width_pts.is_finite() && width_pts > 0.0) {
            return Err(FmtError::BadTargetWidth(width_pts));
        }
        let model = this
            .objects_mut()
            .page_objects(page_index)
            .map_err(text_form_reshape::to_format_error)?;
        let count = model.objects.len();
        let obj = model.objects.get(object_index).ok_or(
            crate::vector::VectorEditError::ObjectOutOfRange {
                index: object_index,
                count,
            },
        )?;
        let text = vector_object_as_text(obj, object_index)?;
        let scale = crate::vector::edit::text_run_width_scale(text, run_index)?;
        let span = run_span(text, run_index)?;
        this.fit_run_to_width(
            page_index,
            crate::text_edit::EditTarget::PageContents,
            span,
            scale,
            width_pts,
        )
    }

    /// **Merge consecutive text runs** of one text object into a single show
    /// operator — so a word an OCR engine or a producer split across
    /// several operators (`Inv` + `oice`) becomes one run that edits, selects
    /// and searches as one.
    ///
    /// The first run's operator is replaced by one carrying every run's
    /// characters, with [`MergeOptions::separator`](crate::text_edit::MergeOptions::separator)
    /// between each pair; the other runs' operators are removed. The
    /// positioning and state operators between them stay, so nothing after
    /// the merge moves. The merged run keeps the first run's state, including
    /// its render mode (an OCR word stays invisible at `3 Tr`).
    ///
    /// Under [`MergeFit::Span`](crate::text_edit::MergeFit::Span), the default,
    /// `Tz` is set so the merged run reaches from the first run's origin to the
    /// last run's end; under [`MergeFit::Natural`](crate::text_edit::MergeFit::Natural)
    /// it keeps the first run's `Tz`.
    ///
    /// `object_index` and `runs` use [`Self::move_text_run`]'s numbering;
    /// `runs` must be consecutive and ascending. **Runs after the last merged
    /// run renumber down by `runs.len() - 1`.** Page objects only. Pre-check
    /// with [`text_merge_refusal`](crate::vector::text_merge_refusal). One
    /// undo entry, `CommandKind::MergeTextRuns`.
    ///
    /// # Errors
    ///
    /// [`FormatError::TextRun`](crate::text_edit::FormatError::TextRun) for
    /// the structural refusals (`MergeNeedsTwoRuns`, `TextRunOutOfRange`,
    /// `MergeRunsNotContiguous`, `MergeWouldMoveNextRun`, an object out of
    /// range or not text); `MergeStateDiffers`, `MergeLineShowOperator`,
    /// `MergeCrossesMarkedContent`, `MergeCompositeFont`,
    /// `MergeRunsOutOfOrder` and `MergePositionUnknown`;
    /// [`FormatError::Refused`](crate::text_edit::FormatError::Refused) when
    /// the font cannot show the separator. Every refusal happens before any
    /// mutation.
    pub fn merge_text_runs(
        &mut self,
        page_index: usize,
        object_index: usize,
        runs: &[usize],
        opts: &crate::text_edit::MergeOptions,
    ) -> Result<crate::text_edit::MergeReport, crate::text_edit::FormatError> {
        let this = &mut *self.session;
        use crate::text_edit::FormatError as FmtError;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(FmtError::Encrypted);
        }
        let model = this
            .objects_mut()
            .page_objects(page_index)
            .map_err(text_form_reshape::to_format_error)?;
        let count = model.objects.len();
        let obj = model.objects.get(object_index).ok_or(
            crate::vector::VectorEditError::ObjectOutOfRange {
                index: object_index,
                count,
            },
        )?;
        let text = vector_object_as_text(obj, object_index)?;
        if let Some(refusal) = crate::vector::text_merge_refusal(text, runs) {
            return Err(refusal.into());
        }
        let spans: Vec<crate::span::ByteSpan> = runs
            .iter()
            .filter_map(|&i| text.runs.get(i).map(|r| r.bytes))
            .collect();
        let pages = this.pages()?;
        let page = pages
            .get(page_index)
            .ok_or(FmtError::PageIndex(page_index))?
            .clone();
        let target =
            crate::text_edit::edit::EditPlanTarget::page(&page).map_err(FmtError::from_edit)?;
        let stream = this
            .current_page_content(&page)
            .map_err(FmtError::Content)?;
        let plan =
            crate::text_edit::merge::plan_merge(&this.view(), &target, &stream, &spans, opts)?;
        let mut plan = plan;
        let (command, _) = this
            .text_edit_command(
                CommandKind::MergeTextRuns,
                target.content_id,
                &page,
                plan.new_content,
                Vec::new(),
                &mut plan.report.disclosures,
            )
            .map_err(|e| crate::text_edit::FormatError::Unsupported(e.to_string()))?;
        this.commit(command);
        Ok(plan.report)
    }

    /// **Move a SET of text runs** inside one text object by one page-space
    /// `(dx, dy)`, as ONE undoable command.
    ///
    /// One visual line on a CAD sheet is several show operators, so moving a
    /// line is a set. Calling [`Self::move_text_run`] per run refuses any run
    /// whose successor inherits its position, even when that successor is in
    /// the same line; this verb sees the whole set, so it refuses only what
    /// would actually tear:
    ///
    /// - an `Inherited` run in the set is moved by the run before it, and is
    ///   refused only if that run is NOT in the set
    ///   ([`TextRunHasNoPositionOfItsOwn`](crate::vector::VectorEditError::TextRunHasNoPositionOfItsOwn));
    /// - [`MoveWouldMoveNextRun`](crate::vector::VectorEditError::MoveWouldMoveNextRun)
    ///   fires only when an `Inherited` successor is NOT in the set.
    ///
    /// `runs` are indices into
    /// [`TextObject::runs`](crate::vector::TextObject::runs), in any order;
    /// duplicates are ignored. Nothing renumbers. `dx`/`dy` are page-space.
    /// Pre-check with
    /// [`text_run_move_refusal_of_set`](crate::vector::text_run_move_refusal_of_set),
    /// the guard this verb runs.
    ///
    /// # Errors
    ///
    /// As [`Self::move_text_run`], plus
    /// [`EmptyTextRunMove`](crate::vector::VectorEditError::EmptyTextRunMove)
    /// for an empty set and
    /// [`MalformedOperand`](crate::vector::VectorEditError::MalformedOperand)
    /// for a wrong-arity `Tm` the move depends on. Every refusal happens
    /// before any mutation.
    ///
    /// # Returns
    ///
    /// The disclosures the surgery owes: empty when every adjusted run had an
    /// operand to rewrite, otherwise ONE sentence however many positioning
    /// operators were inserted.
    pub fn move_text_runs(
        &mut self,
        page_index: usize,
        object_index: usize,
        runs: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        let this = &mut *self.session;
        this.vector_surgery(CommandKind::MoveTextRun, page_index, |stream, model| {
            let count = model.objects.len();
            let obj = model.objects.get(object_index).ok_or(
                crate::vector::VectorEditError::ObjectOutOfRange {
                    index: object_index,
                    count,
                },
            )?;
            let text = vector_object_as_text(obj, object_index)?;
            Ok(crate::vector::plan_move_text_runs(
                stream, text, runs, dx, dy,
            )?)
        })
    }
}
