//! The annotation `/F` flags word (§12.5.3, Table 165).

/// Decoded `/F` annotation flags (ISO 32000-1 §12.5.3, Table 165).
///
/// Bit positions are numbered from the low-order bit as **bit 1**, so
/// bit *N* has integer value `2^(N-1)` (§12.5.3 verbatim). Getting this
/// off by one silently mis-reads every flag, so the bit constants below
/// are named against Table 165 and pinned by a test. Default `/F` is `0`
/// (no flags; Table 164).
///
/// Only the display-relevant flags get accessors here — Pass 6.0 is a
/// display Pass. ReadOnly/Locked/ToggleNoView/LockedContents have **no
/// display consequence** (they govern interaction/editing) and are
/// deliberately not surfaced, so they cannot accidentally gate rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnnotFlags(pub u32);

impl AnnotFlags {
    /// Bit 1 (value 1) — Invisible: suppress an *unknown* subtype that
    /// has no handler and no `/AP`. A near-noop for pdfcer (R43 paints
    /// strictly from `/AP`), so an unknown subtype with an `/AP` is
    /// painted regardless.
    pub const INVISIBLE: u32 = 1 << 0;
    /// Bit 2 (value 2) — Hidden: *"do not display or print … regardless
    /// of annotation type or handler."* The strongest suppression —
    /// gone from both screen and print.
    pub const HIDDEN: u32 = 1 << 1;
    /// Bit 3 (value 4) — Print: print when the page is printed; clear
    /// means a screen-only annotation. No on-screen consequence.
    pub const PRINT: u32 = 1 << 2;
    /// Bit 4 (value 8) — NoZoom: do not scale the appearance to the page
    /// magnification. Feeds the §12.5.5 post-placement transform.
    pub const NO_ZOOM: u32 = 1 << 3;
    /// Bit 5 (value 16) — NoRotate: do not rotate the appearance to the
    /// page rotation. Feeds the §12.5.5 post-placement transform.
    pub const NO_ROTATE: u32 = 1 << 4;
    /// Bit 6 (value 32) — NoView: suppress on **screen** but allow
    /// **print** (if Print is set). The inverse of a screen-only
    /// annotation, and a document-forensics vector when paired with
    /// Print.
    pub const NO_VIEW: u32 = 1 << 5;
    /// Bit 8 (value 128) — **Locked**: *"If set, do not allow the
    /// annotation to be **deleted** or its properties (including position
    /// and size) to be modified by the user."*
    ///
    /// # The only editing gate the standard puts on an annotation
    ///
    /// Added by `Pass 38.5`, and it is the exception to this type's own
    /// "display flags only" scope note directly above — deliberately, and
    /// with the reason: `Locked` is the one Table 165 bit that constrains
    /// an operation pdfcer performs. Every other non-display flag governs
    /// interaction pdfcer has no surface for.
    ///
    /// **It has NO display consequence and must never gate rendering.**
    /// A locked annotation paints exactly like an unlocked one; the flag
    /// is about who may change it.
    ///
    /// **Not to be confused with bit 10, `LockedContents`**, whose own
    /// Table 165 text says it *"does not restrict deletion"* — it locks
    /// the *contents* of the annotation, not its existence. Treating the
    /// two as one would refuse deletions the standard permits; treating
    /// `Locked` as cosmetic would perform deletions it forbids. Hence a
    /// named constant for exactly one of them.
    pub const LOCKED: u32 = 1 << 7;
    /// Table 165 bit 10, `LockedContents` (PDF 1.7): *"do not allow the
    /// contents of the annotation to be modified by the user"*. The
    /// standard's 1-based, low-order-first bit numbering makes bit 10
    /// the value **512** (`1 << 9`) — not 1024, which a reader counting
    /// from bit 1 = value 1 and doubling *ten* times arrives at by
    /// mistake.
    ///
    /// **This is the flag reshape does NOT check** (`Pass 255.0`). A
    /// vertex move, insert or remove changes the annotation's
    /// *position/size*, which is `Locked`'s domain; `LockedContents`
    /// guards the *contents* — the `/Contents` / `/RC` text — and its
    /// own Table 165 row says it *"does not restrict deletion or
    /// modification of other annotation properties"*. Reading it as a
    /// blanket lock would refuse a reshape the standard permits; ignoring
    /// `Locked` would perform one it forbids. Two flags, two gates.
    /// Bit 9 (value 256) — **ToggleNoView**: invert [`Self::NO_VIEW`]'s
    /// meaning for certain events.
    ///
    /// ISO 32000-2 §12.5.3 Table 167 replaces 1.7's vague *"for certain
    /// events"* with a named pair — *"annotation selection and mouse
    /// hovering"* — and **annotation selection is what tabbing to an
    /// annotation does**. That is why this bit is modelled at all: it is the
    /// one pattern under which a `NoView` annotation still belongs in a tab
    /// sequence, because being tabbed to is precisely the event that reveals
    /// it. See `crate::edit::TabExclusion::NoView`.
    ///
    /// **No display consequence on its own** — pdfcer paints from `/AP`
    /// (R43) and has no hover or selection state to invert against.
    pub const TOGGLE_NO_VIEW: u32 = 1 << 8;
    pub const LOCKED_CONTENTS: u32 = 1 << 9;

    /// Whether the Hidden flag (Table 165 bit 2) is set.
    #[must_use]
    pub const fn hidden(self) -> bool {
        self.0 & Self::HIDDEN != 0
    }

    /// Whether the NoView flag (Table 165 bit 6) is set.
    #[must_use]
    pub const fn no_view(self) -> bool {
        self.0 & Self::NO_VIEW != 0
    }

    /// Whether bit 9 [`Self::TOGGLE_NO_VIEW`] is set.
    #[must_use]
    pub const fn toggle_no_view(self) -> bool {
        self.0 & Self::TOGGLE_NO_VIEW != 0
    }

    /// Whether the Print flag (Table 165 bit 3) is set (for the future
    /// print path; no screen consequence).
    #[must_use]
    pub const fn print(self) -> bool {
        self.0 & Self::PRINT != 0
    }

    /// Whether the Invisible flag (Table 165 bit 1) is set.
    #[must_use]
    pub const fn invisible(self) -> bool {
        self.0 & Self::INVISIBLE != 0
    }

    /// Whether the NoZoom flag (Table 165 bit 4) is set.
    #[must_use]
    pub const fn no_zoom(self) -> bool {
        self.0 & Self::NO_ZOOM != 0
    }

    /// Whether the NoRotate flag (Table 165 bit 5) is set.
    #[must_use]
    pub const fn no_rotate(self) -> bool {
        self.0 & Self::NO_ROTATE != 0
    }

    /// Whether the **Locked** flag (Table 165 bit 8) is set — the
    /// annotation may not be deleted, moved or resized by the user.
    ///
    /// See [`Self::LOCKED`] for why this one non-display flag has an
    /// accessor when the other three do not, and for the
    /// `LockedContents` trap.
    #[must_use]
    pub const fn locked(self) -> bool {
        self.0 & Self::LOCKED != 0
    }

    /// Whether the LockedContents flag (Table 165 bit 10, value 512) is
    /// set. See [`Self::LOCKED_CONTENTS`] for why it is a separate gate
    /// from [`Self::locked`] and why geometry edits do not consult it.
    #[must_use]
    pub const fn locked_contents(self) -> bool {
        self.0 & Self::LOCKED_CONTENTS != 0
    }

    /// Whether this annotation is suppressed from **on-screen** display,
    /// i.e. Hidden **or** NoView (§12.5.3, Table 165).
    ///
    /// This is the render path's screen-suppression predicate. Per R50 a
    /// suppressed annotation is *honoured AND counted* — never silently
    /// dropped — because *"a page carrying content the operator cannot
    /// see is a fact they are entitled to know"* (hidden annotations are
    /// a recognised document-forensics vector).
    #[must_use]
    pub const fn suppressed_on_screen(self) -> bool {
        self.hidden() || self.no_view()
    }
}
