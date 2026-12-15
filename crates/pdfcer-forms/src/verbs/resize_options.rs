//! [`ResizeOptions`]: which properties travel with an annotation or widget resize.

/// Which properties travel with the geometry when an annotation is **resized**
/// (`Pass 151.0`) — pdfcer's equivalent of a drawing program's selector-bar companion
/// toggles.
///
/// # Why these are options rather than answers
///
/// Operator ruling, 2026-08-28, after a consuming project answered pdfcer's own
/// design question with *"stroke width does not scale"* and backed it with
/// three sound arguments:
///
/// > *"default should be what it said, but there should be an option that they
/// > do scale with resize. A drawing program has options for this and I want the same."*
///
/// The general form, worth keeping: **convergence among reference
/// implementations argues for a DEFAULT, not against an OPTION.** A drawing program puts
/// four of these on the selector tool's control bar; Illustrator ships *Scale
/// Strokes & Effects* **off** — which means Illustrator *has* the toggle. The
/// existence of the control is the industry answer; its default is a separate
/// question.
///
/// # The discriminator behind the two defaults, which look inconsistent
///
/// **Is the property a LENGTH IN THE SPACE BEING TRANSFORMED?**
///
/// - `/RD` is an inset — a length — so it scales **by default**.
/// - A border width is a **convention**: on a CAD drawing a line weight is a
///   drafting standard that means something to whoever reads the print. It does
///   **not** scale by default.
///
/// The same test explains why `EditSession::move_annotation` scales neither:
/// a translation changes no length at all.
/// # Why this carries builders as well as public fields
///
/// `#[non_exhaustive]` means a consumer **cannot** write
/// `ResizeOptions { scale_stroke_width: true, ..Default::default() }` — the
/// struct-expression form is refused outside the defining crate, `..` and all.
/// Without [`Self::with_scale_stroke_width`] and its siblings the flags would
/// be readable, documented, tested from inside this crate, and **unreachable
/// by the shells they exist for**.
///
/// That was not spotted by review. It was spotted by an out-of-crate
/// integration test failing to compile, because `#[non_exhaustive]` is inert
/// within the crate that defines it — every in-crate use compiles happily
/// while the consumer is locked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResizeOptions {
    /// Scale `/BS` `/W` (and `/Border`'s width element) by the same factor as
    /// the geometry. **Default `false`.**
    ///
    /// a drawing program's *Scale stroke width*; Illustrator's *Scale Strokes &
    /// Effects*. Both ship it off, and so does this.
    pub scale_stroke_width: bool,
    /// Leave `/RD` (rect differences) **unscaled**. Default `false`, i.e. `/RD`
    /// **does** scale.
    ///
    /// Spelled as an opt-OUT rather than an opt-in so that
    /// [`Self::default()`] is the correct behaviour for both fields — an inset
    /// is a length in the space being scaled, so leaving it fixed while the
    /// `/Rect` doubles changes the annotation's proportions.
    pub keep_rect_differences: bool,
    /// Proceed when the appearance cannot be rebuilt, accepting that the
    /// artwork will be **distorted** by §12.5.5's placement matrix. Default
    /// `false` — such a resize is **refused by name** instead.
    ///
    /// # The trap this exists for, and why pdfcer refuses where a drawing program does not
    ///
    /// An annotation's artwork is placed through §12.5.5's matrix **A**, which
    /// a resize makes a scale. That is a matrix applied *after* stroking, so
    /// the drawn stroke scales with it **whatever `/BS` `/W` says** — and under
    /// a non-uniform scale it becomes anisotropic, which no scalar stroke width
    /// can express. PDF has one `w`, not one per axis.
    ///
    /// This is not a pdfcer limitation. A drawing program hit the identical thing in SVG
    /// (Launchpad #1335376, closed **Invalid** — declared correct spec
    /// behaviour), and its actual response is to **silently produce a distorted
    /// stroke** (ux#339).
    ///
    /// pdfcer's answer is to **rebuild the appearance** from the scaled geometry
    /// wherever it drew that appearance itself, which makes both stroke-width
    /// states exactly satisfiable. Where it did not — a foreign `/AP` —
    /// rebuilding would replace somebody else's artwork with pdfcer's rendering
    /// of it, so it is not attempted.
    ///
    /// # What this flag is NOT needed for
    ///
    /// A **uniform** scale with [`Self::scale_stroke_width`] **on** is
    /// satisfied exactly by carrying the foreign appearance — the matrix
    /// scales the drawn stroke by exactly the requested factor. That case
    /// proceeds without this flag, because refusing it would refuse a resize
    /// that comes out right. The flag is for the two cases that genuinely
    /// cannot be satisfied: a uniform scale with stroke scaling **off**, and
    /// any **non-uniform** scale.
    ///
    /// Whichever branch ran is reported in
    /// [`AnnotationResize::appearance`].
    pub allow_appearance_distortion: bool,
}

impl ResizeOptions {
    /// The defaults: nothing that is not a length in the transformed space
    /// travels with the geometry, and an appearance pdfcer did not draw is not
    /// distorted without being asked.
    ///
    /// Identical to [`Self::default()`]; provided because a consumer reaching
    /// for `ResizeOptions::new().with_scale_stroke_width(true)` should not
    /// have to know which of the two spellings this crate happens to prefer.
    ///
    /// ```
    /// use pdfcer_forms::verbs::resize_options::ResizeOptions;
    /// assert_eq!(ResizeOptions::new(), ResizeOptions::default());
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scale `/BS` `/W` by the same factor as the geometry (default `false`).
    ///
    /// a drawing program's *Scale stroke width*; Illustrator's *Scale Strokes &
    /// Effects*. Both ship it off, and so does this.
    ///
    /// ```
    /// use pdfcer_forms::verbs::resize_options::ResizeOptions;
    /// let opts = ResizeOptions::new().with_scale_stroke_width(true);
    /// assert!(opts.scale_stroke_width);
    /// assert!(!opts.keep_rect_differences, "the other flags are untouched");
    /// ```
    #[must_use]
    pub fn with_scale_stroke_width(mut self, yes: bool) -> Self {
        self.scale_stroke_width = yes;
        self
    }

    /// Leave `/RD` unscaled (default `false`, i.e. `/RD` **does** scale).
    ///
    /// ```
    /// use pdfcer_forms::verbs::resize_options::ResizeOptions;
    /// assert!(ResizeOptions::new().with_keep_rect_differences(true).keep_rect_differences);
    /// ```
    #[must_use]
    pub fn with_keep_rect_differences(mut self, yes: bool) -> Self {
        self.keep_rect_differences = yes;
        self
    }

    /// Proceed when carrying a foreign appearance would contradict the other
    /// options, accepting the distortion (default `false` — refused by name).
    ///
    /// ```
    /// use pdfcer_forms::verbs::resize_options::ResizeOptions;
    /// let opts = ResizeOptions::new().with_allow_appearance_distortion(true);
    /// assert!(opts.allow_appearance_distortion);
    /// ```
    #[must_use]
    pub fn with_allow_appearance_distortion(mut self, yes: bool) -> Self {
        self.allow_appearance_distortion = yes;
        self
    }
}
