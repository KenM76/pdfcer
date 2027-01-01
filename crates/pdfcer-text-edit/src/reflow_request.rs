//! The inputs to a within-block reflow.

use pdfcer_model::page_tree::Rect;

use super::reflow::BlockAlignment;

/// What a reflow does with the block's existing line breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum LineBreaks {
    /// Re-wrap the words to the wrap width and place each new line by the
    /// alignment.
    #[default]
    Refill,
    /// Keep every source line's words and every word's x position; only the
    /// baselines move, to the leading. No alignment is detected or applied.
    ///
    /// A request that also sets an alignment or a wrap width is refused
    /// ([`ReflowError::KeepWithAlignment`](super::ReflowError::KeepWithAlignment),
    /// [`ReflowError::KeepWithWrapWidth`](super::ReflowError::KeepWithWrapWidth)):
    /// neither can be honoured without moving a word sideways.
    Keep,
}

impl LineBreaks {
    /// The stable lower-case keyword (`refill` / `keep`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Refill => "refill",
            Self::Keep => "keep",
        }
    }
}

/// Operator-adjustable inputs to a preview (decision 015 §3.4): each
/// `None` field takes its default (block box width / auto-detected
/// alignment / measured leading). `page_cropbox` enables the overflow
/// disclosure (§3.5) — supply the page's cropbox to have overflow computed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct ReflowRequest {
    /// Wrap width override; default = the block box width.
    pub wrap_width: Option<f64>,
    /// Alignment override; default = auto-detected (§3.6).
    pub alignment: Option<BlockAlignment>,
    /// Leading override; default = the block's measured baseline gap. A
    /// value that is not positive and finite is refused
    /// ([`ReflowError::BadLeading`](super::ReflowError::BadLeading)).
    pub leading: Option<f64>,
    /// Whether the source line breaks are re-filled or kept.
    pub line_breaks: LineBreaks,
    /// The page cropbox, for overflow disclosure (§3.5). `None` = no
    /// overflow check.
    pub page_cropbox: Option<Rect>,
}

impl ReflowRequest {
    /// A request that takes every default (block box width, auto-detected
    /// alignment, measured leading, no overflow check).
    ///
    /// The struct is `#[non_exhaustive]`, so callers outside `pdfcer-core`
    /// build one through these chainable setters rather than a struct
    /// literal — which keeps adding a future input a non-breaking change.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_text_edit::{BlockAlignment, ReflowRequest};
    ///
    /// let req = ReflowRequest::new()
    ///     .with_wrap_width(180.0)
    ///     .with_alignment(BlockAlignment::Justified);
    /// assert_eq!(req.wrap_width, Some(180.0));
    /// assert_eq!(req.alignment, Some(BlockAlignment::Justified));
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Override the wrap width (points).
    #[must_use]
    pub const fn with_wrap_width(mut self, width: f64) -> Self {
        self.wrap_width = Some(width);
        self
    }

    /// Override the alignment (else it is auto-detected).
    #[must_use]
    pub const fn with_alignment(mut self, alignment: BlockAlignment) -> Self {
        self.alignment = Some(alignment);
        self
    }

    /// Override the leading (points, positive and finite).
    #[must_use]
    pub const fn with_leading(mut self, leading: f64) -> Self {
        self.leading = Some(leading);
        self
    }

    /// Choose what happens to the source line breaks (default
    /// [`LineBreaks::Refill`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_text_edit::{LineBreaks, ReflowRequest};
    ///
    /// let req = ReflowRequest::new()
    ///     .with_leading(18.0)
    ///     .with_line_breaks(LineBreaks::Keep);
    /// assert_eq!(req.line_breaks, LineBreaks::Keep);
    /// ```
    #[must_use]
    pub const fn with_line_breaks(mut self, line_breaks: LineBreaks) -> Self {
        self.line_breaks = line_breaks;
        self
    }

    /// Supply the page cropbox so page-bottom overflow is disclosed (§3.5).
    #[must_use]
    pub const fn with_page_cropbox(mut self, cropbox: Rect) -> Self {
        self.page_cropbox = Some(cropbox);
        self
    }

    /// Set the wrap width from an optional value (a no-op when `None`) — the
    /// shape a CLI/GUI with optional flags wants.
    #[must_use]
    pub const fn with_wrap_width_opt(mut self, width: Option<f64>) -> Self {
        self.wrap_width = width;
        self
    }

    /// Set the alignment from an optional override (a no-op when `None`).
    #[must_use]
    pub const fn with_alignment_opt(mut self, alignment: Option<BlockAlignment>) -> Self {
        self.alignment = alignment;
        self
    }

    /// Set the leading from an optional value (a no-op when `None`).
    #[must_use]
    pub const fn with_leading_opt(mut self, leading: Option<f64>) -> Self {
        self.leading = leading;
        self
    }
}
