//! Per-dimension display and label edits on [`DimensionsMut`].

use super::DimensionsMut;
use crate::edit::*;

impl DimensionsMut<'_> {
    /// **Set one end's extension-line gap on a linear ce dimension** — the
    /// space between the picked point and where its extension line starts —
    /// as one undoable command (`Pass 369.0`). `None` clears it back to the
    /// drafting standard's gap
    /// ([`DimensionStyle::extension_metrics`](crate::dimension::DimensionStyle::extension_metrics)).
    ///
    /// The gap is stored on the kind beside the placement scalars, so
    /// [`crate::edit::DimensionsMut::place_dimension`], a vertex move, a group restyle and a
    /// sidecar round-trip all keep it. A later edit that brings the
    /// dimension line within `gap + overshoot` of the point omits that
    /// extension line, exactly as the standard gap does.
    /// [`DimensionKind::extension_segments`] reports where each extension
    /// line is drawn, for a handle; [`DimensionKind::extension_reach`] gives
    /// the bound checked here.
    ///
    /// Setting the value it already has still commits (see
    /// [`crate::edit::DimensionsMut::set_dimension_display`]).
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`]; [`EditError::NoExtensionLines`] for a
    /// ce dimension that is not linear;
    /// [`EditError::ExtensionGapOutOfRange`] for a negative or non-finite
    /// gap, or one leaving no extension line to draw; plus the encryption,
    /// enforced-certification and newer-sidecar guards.
    pub fn set_dimension_extension_gap(
        &mut self,
        dimension: DimensionId,
        end: crate::dimension::DimensionEnd,
        gap: Option<f64>,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::set_dimension_extension_gap(
            self.session,
            dimension,
            end,
            gap,
        )?)
    }

    /// **Set a placed ce dimension's radius-versus-diameter display** — as one
    /// undoable command (Pass 34.2).
    ///
    /// # The gap this closes, in the operator's own words
    ///
    /// > *"the ce dimensions i add need to be editable as well."*
    ///
    /// Before this verb, radius-versus-diameter existed **only as a tool
    /// setting read at draw time**: the measure tool's property bar carried the
    /// toggle, [`crate::edit::DimensionsMut::add_dimension`] baked the operator's choice into
    /// [`DimensionKind::Circular::show_diameter`], and nothing could ever
    /// change it again. An operator who placed a radius and wanted a diameter
    /// had exactly one route: delete the ce dimension and draw it a second
    /// time — which also loses its group membership, its placement, and its
    /// id. That is not an editing model, it is a redraw.
    ///
    /// # Value-preserving by construction, like `place_dimension`
    ///
    /// The stored [`FitCircle`](crate::dimension::FitCircle) is not touched:
    /// same centre, same radius, same fit residual. Only the flag that decides
    /// whether the label prints `r` or `2r` moves. So this cannot silently
    /// re-measure anything — the same structural guarantee
    /// [`crate::edit::DimensionsMut::place_dimension`] gets from writing only fields the value
    /// function does not read, and the reason decision 022 §4.2's
    /// anti-silent-re-measure argument does not bite here.
    ///
    /// # Exactly ONE `/AP` regenerates (R92)
    ///
    /// Unlike [`crate::edit::DimensionsMut::set_group_scale`] and [`crate::edit::DimensionsMut::set_group_standard`],
    /// which are group-wide and regenerate every member, this is a
    /// per-ce-dimension property, so the regeneration is handed a
    /// single-element slice. It goes through that one shared regeneration path
    /// rather than a second appearance builder (R92) — a second one is how the
    /// baked `/AP` and the `/Contents` string start disagreeing about what the
    /// same ce dimension says.
    ///
    /// # Setting it to what it already is still commits
    ///
    /// Deliberate, and stated because the alternative looks tidier: an
    /// early-return on `show_diameter == current` would make an undo stack that
    /// sometimes gains an entry from a control press and sometimes does not,
    /// with nothing on screen to distinguish the two. Callers that want to
    /// suppress a no-op press should compare before calling — the GUI's
    /// selectable pair does exactly that, and can, because it already reads the
    /// current value to show which half is selected.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id;
    /// [`EditError::NotACircularDimension`] for a linear target (which has no
    /// circle, so neither reading exists); plus the encryption,
    /// enforced-certification and newer-sidecar guards every ce-dimension
    /// mutation carries.
    pub fn set_dimension_display(
        &mut self,
        dimension: DimensionId,
        show_diameter: bool,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::set_dimension_display(
            self.session,
            dimension,
            show_diameter,
        )?)
    }

    /// **Switch a closed perimeter ce dimension between reporting its
    /// perimeter and its enclosed area**, regenerating its `/AP`, `/Contents`
    /// and `/Measure` as ONE undoable command.
    ///
    /// The vertices are untouched; only the measured quantity changes, so this
    /// is a display property like [`crate::edit::DimensionsMut::set_dimension_display`], and like it
    /// commits even when `area` already has the requested value.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id;
    /// [`EditError::DimensionHasNoVertices`] for a linear, circular or angular
    /// target; with `area: true`, [`EditError::AreaNeedsClosedOutline`] for an
    /// open path and [`EditError::AreaNeedsThreeVertices`] for fewer than
    /// three vertices; plus the encryption, enforced-certification and
    /// newer-sidecar guards every ce-dimension mutation carries. A refusal
    /// stages nothing.
    pub fn set_dimension_area(
        &mut self,
        dimension: DimensionId,
        area: bool,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::set_dimension_area(
            self.session,
            dimension,
            area,
        )?)
    }

    /// **Set ONE ce dimension's style overrides** and regenerate just it, as
    /// one undoable command (Pass 69.0). Returns how many properties it
    /// overrides afterwards.
    ///
    /// Passing `StyleOverrides::default` clears every override and returns
    /// the ce dimension to full inheritance — that is the "untick every box"
    /// operation, and it deliberately needs no separate method. See
    /// [`crate::edit::DimensionsMut::set_group_style`] for why the API takes the whole struct.
    ///
    /// # Scope: exactly one ce dimension
    ///
    /// Unlike a group-level change this regenerates a single member, which is
    /// worth stating because the ce-dimension mutations differ in cost by two
    /// orders of magnitude and a caller batching per-member overrides in a
    /// loop should know it is not paying the group-wide price each time.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id;
    /// [`EditError::InvalidTolerance`] for a tolerance that cannot be drawn;
    /// [`EditError::MarkupOpacityOutOfRange`] for an `opacity` outside
    /// `0.0..=1.0` or not finite;
    /// [`EditError::LineTypeScaleOutOfRange`] for a `line_type_scale` that
    /// is not finite and positive;
    /// plus the encryption, enforced-certification and newer-sidecar guards.
    pub fn set_dimension_style(
        &mut self,
        dimension: DimensionId,
        style: crate::dimension::StyleOverrides,
    ) -> Result<usize, EditError> {
        Ok(pdfcer_dimension::verbs::set_dimension_style(
            self.session,
            dimension,
            style,
        )?)
    }

    /// **Set or clear ONE ce dimension's text override**, as one undoable
    /// command (`Pass 175.0`, decision 097 branch 1).
    ///
    /// `Some(text)` makes the ce dimension print `text` instead of its
    /// measurement; `None` clears the override and restores the measured
    /// caption **exactly, with no re-measurement**.
    ///
    /// # The measurement is SHADOWED, never replaced — this is the point
    ///
    /// The operator's own words for this feature (2026-08-29): *"dimension
    /// text override should be an option if it can be selected to be
    /// overridden or not so the override can be undone."* The condition in
    /// that sentence is load-bearing and is a requirement about the
    /// reversibility of the OVERRIDE, distinct from ordinary command-level
    /// undo — an override that were merely undoable would be reversible only
    /// until the next edit, exactly like every other command.
    ///
    /// So: [`crate::dimension::DimensionKind`] keeps the measured geometry,
    /// the group keeps its scale and format, the annotation keeps its
    /// `/Measure` dict, and the override is stored beside them in the
    /// `/PieceInfo` sidecar as `/LabelOverride`. It survives save-and-reopen,
    /// and so does the measurement underneath it, so clearing it a week later
    /// restores exactly what was there.
    ///
    /// # `<DIM>` keeps the measurement in the printed caption
    ///
    /// `text` may contain [`crate::dimension::DIM_PLACEHOLDER`] (`<DIM>`),
    /// which is replaced at bake time by the measured caption — prefix, value
    /// and tolerance. `set_dimension_label(id, Some("2X <DIM> TYP"))` on a
    /// 25 mm feature prints `2X 25.00 mm TYP` and **keeps tracking the
    /// geometry**: re-scale the group and the printed number follows, because
    /// the substitution happens on every regeneration rather than once here.
    /// A bare override such as `55 5/8` tracks nothing, which is the operator
    /// saying so explicitly.
    ///
    /// # What comes back, and why it is not `()`
    ///
    /// [`DimensionLabelChange`] carries the measured caption, the caption that
    /// will now print, and what the override was before. A shell owes the
    /// operator a disclosure whenever a dimension's caption diverges from its
    /// measurement (`CLAUDE.md` rule 4 — the disclosure lives off-canvas, and
    /// the page draws the override exactly as a saved-and-reopened file will
    /// draw it, with no provisional marking). That disclosure needs both
    /// captions, and a shell that recomputed the measured one would be a
    /// second derivation of a display value — the defect `Pass 68.0` shipped.
    ///
    /// # Setting the same override twice is a no-op
    ///
    /// If the requested state equals the current one, nothing is committed and
    /// no undo entry is pushed. An empty command on the undo stack is a press
    /// of Ctrl+Z that appears to do nothing, which reads as a broken undo.
    /// [`DimensionLabelChange::changed`] reports which happened.
    ///
    /// # Errors
    ///
    /// - [`EditError::DimensionNotFound`] for an unknown id.
    /// - [`EditError::DimensionLabelEmpty`] for an override that is empty or
    ///   all whitespace — pass `None` to restore the measurement instead.
    /// - [`EditError::DimensionLabelUnprintable`] for a character the baked
    ///   caption cannot draw, which would silently print as a question mark:
    ///   anything outside `WinAnsiEncoding` and outside the drafting symbols
    ///   drawn as paths ([`crate::dimension::caption_symbols::can_draw`]). A line break (LF, or CRLF) is
    ///   not refused: it starts a new caption line, each centred on the
    ///   widest, stacked at 1.2x the label size. A caption above the
    ///   dimension line grows upward from it; one centred on the line stays
    ///   centred as a block. The newline counts towards the length cap.
    /// - [`EditError::DimensionLabelTooLong`] past
    ///   [`EditSession::MAX_DIMENSION_LABEL`].
    /// - Plus the encryption, enforced-certification and newer-sidecar guards
    ///   every ce-dimension mutation owes.
    ///
    /// Every refusal happens before any mutation (rule 4).
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let mut session: pdfcer_core::edit::EditSession = unimplemented!();
    /// # let id: pdfcer_core::dimension::DimensionId = unimplemented!();
    /// // Override the caption, keeping the measurement underneath.
    /// let set = session.dimensions_mut().set_dimension_label(id, Some("2X <DIM> TYP"))?;
    /// assert!(set.changed);
    /// // ... and put it back, with no re-measurement.
    /// let cleared = session.dimensions_mut().set_dimension_label(id, None)?;
    /// assert_eq!(cleared.printed, cleared.measured);
    /// # Ok(()) }
    /// ```
    pub fn set_dimension_label(
        &mut self,
        dimension: DimensionId,
        label: Option<&str>,
    ) -> Result<DimensionLabelChange, EditError> {
        Ok(pdfcer_dimension::verbs::set_dimension_label(
            self.session,
            dimension,
            label,
        )?)
    }
}
