//! The error type of every render entry point.

use super::*;

/// Rasterization errors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RenderError {
    /// The page's content streams failed to decode or tokenize.
    #[error(transparent)]
    Content(#[from] pdfcer_model::content::ContentError),
    /// The caller asked for this render to stop
    /// ([`cancel::RenderCancel`]).
    ///
    /// **Not a failure.** It means the answer stopped being wanted —
    /// the operator zoomed again, edited, or closed the document — and
    /// a caller should discard it silently rather than surfacing it. It
    /// is an error variant only because a cancelled render has no
    /// pixmap to return, and inventing a half-painted one would be
    /// worse than saying so.
    #[error("render cancelled by the caller")]
    Cancelled,
    /// `CropBox × scale` exceeds [`MAX_PIXMAP_EDGE`] or is empty.
    #[error("requested raster size {width}x{height} is empty or exceeds MAX_PIXMAP_EDGE")]
    BadRasterSize {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// A [`DisplayList::replay_rows`] band edge is not on the lattice.
    #[error("band rows {start}..{end} do not start and end on multiples of {lattice}")]
    BandNotAligned {
        /// First requested row.
        start: u32,
        /// One past the last requested row.
        end: u32,
        /// [`BAND_ROW_LATTICE`].
        lattice: u32,
    },
    /// The page uses an operator that has no recordable formulation, so
    /// [`display_list::record_page`] refused rather than returning a list
    /// that would render the page **nearly** right.
    ///
    /// **This is not a rendering failure.** The page renders correctly
    /// through [`render_page_region`]; it simply cannot be cached. A caller
    /// that sees this should fall back, once, and remember not to retry the
    /// recording for that `(page, epoch)`.
    #[error("page cannot be recorded as a display list: {reason}", reason = reason.as_str())]
    PageNotRecordable {
        /// Which operator class refused — see [`PoisonReason`].
        reason: display_list::PoisonReason,
    },
    /// A [`DisplayList`] was replayed with a key it was not recorded for.
    ///
    /// # Why this exists rather than a silent re-render
    ///
    /// Because `pdfcer-render` cannot observe a shell's edit epoch, and a
    /// display list that renders a document's **previous state** while
    /// reporting success is strictly worse than no cache at all. The
    /// mismatch is therefore refused by name, with both keys in the
    /// message, so a log line says which half drifted.
    // ONE LINE, no backslash continuation. The continuation form was used
    // here and shipped ten literal spaces into the message (6af5655):
    // `rustfmt` and patch tooling both eat the backslash, and nothing but
    // reading the RENDERED string catches it. `rustfmt` leaves a long
    // literal alone, so the long line IS the safe form.
    #[error(
        "display list is for epoch {recorded_epoch} at scale {recorded_scale}, but was replayed as epoch {expected_epoch} at scale {expected_scale}"
    )]
    DisplayListStale {
        /// The epoch the caller believed it held.
        expected_epoch: u64,
        /// The epoch the list was recorded at.
        recorded_epoch: u64,
        /// The scale the caller believed it held.
        expected_scale: f32,
        /// The scale the list was recorded at.
        recorded_scale: f32,
    },
    /// The rasteriser panicked, and the render was **stopped and refused**
    /// rather than allowed to unwind the caller's thread (`Pass 296.0`).
    ///
    /// A backstop. Its known cause — device coordinates past `tiny_skia`'s
    /// fixed-point range at deep zoom, reported as
    ///
    /// ```text
    /// range start index 442613758592 out of range for slice of length 1088737
    /// ```
    ///
    /// — is removed by pre-clipping such geometry to the target, and
    /// `examples/region_panic_ceiling.rs` finds no panic up to 10^9 on six
    /// page geometries. The catch stays because a panic on a worker thread
    /// leaves a live window over a dead renderer, which nothing outside can
    /// see. [`MAX_GUARANTEED_REGION_SCALE`] is the measured-exact floor.
    ///
    /// # For the caller
    ///
    /// Treat it exactly as a refusal: keep the previous raster on screen and
    /// disclose it off-canvas. Nothing is wrong with the document, and
    /// retrying the same call will fail the same way — change the scale.
    /// `panic_message` is carried for a log, never for a parser.
    ///
    /// # The `Display` form deliberately OMITS `panic_message`
    ///
    /// It did not, for about an hour, and the consuming shell reported what
    /// that cost — as a workaround it had written rather than as a request,
    /// which under decision 058 makes it a finding about this boundary.
    ///
    /// Its generic arm routes an error's `Display` onto the page, on purpose:
    /// *"requested raster size 115200x86400 exceeds MAX_PIXMAP_EDGE"* is worth
    /// more to an operator than "an error occurred". With the panic text in
    /// the message, the default path painted
    ///
    /// ```text
    /// This page could not be drawn. the rasterizer cannot work at scale
    /// 8053069: range start index 442613758592 out of range for slice of
    /// length 1088737
    /// ```
    ///
    /// across a site plan. **A string no program may parse is not a string an
    /// operator should have to read off his drawing** — and this crate had
    /// said, in the same breath, both "here it is in the message" and "do not
    /// match on it".
    ///
    /// The shape is the one `Object`'s `Display` was given a week's thought
    /// over, arriving from the other side: **the safe rendering must be the
    /// DEFAULT one.** A variant that is only safe for a consumer who writes a
    /// named arm is a variant that is unsafe for every consumer who has not
    /// read this doc comment. The field is still here, and a caller that wants
    /// the diagnosis reads it deliberately.
    #[error("the rasterizer cannot work at scale {scale}")]
    RasterizerLimit {
        /// The scale that was asked for.
        scale: f32,
        /// What the rasteriser said on its way down.
        ///
        /// Verbatim, for a trace line. **Not a contract**: it is a third
        /// party's panic text and it will change when that crate changes.
        /// Deliberately absent from [`Display`](std::fmt::Display) — see the
        /// variant's own note.
        panic_message: String,
    },
}
