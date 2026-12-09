//! The order a reader tabs through a page's annotations (§12.5.1).

use pdfcer_annot::annot_change::PageTabs;
use pdfcer_model::object::ObjId;

/// Why an annotation on the page is not in its [`TabSequence::order`].
///
/// Tab navigation reaches things an operator can act on. Four kinds of
/// annotation cannot be acted on, and the standard's authority for saying so
/// differs sharply between them — which is why this is an enum and not a
/// count. A shell writing an operator message can cite the first two; it
/// must present the last two as pdfcer's reading.
///
/// **`ReadOnly` is deliberately absent.** §12.5.3 Table 165 bit 7 says
/// `ReadOnly` *"shall be ignored for widget annotations; its function is
/// subsumed by the ReadOnly flag of the associated form field"*, so whether
/// a read-only **field** is tabbable is a `/Ff` question about the field,
/// not an `/F` question about the annotation. pdfcer does not answer it
/// here, and a caller that wants to skip read-only fields does it on the
/// field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabExclusion {
    /// `/F` bit 2, **Hidden** — §12.5.3 Table 165 (1.7) / Table 167 (2.0):
    /// *"do not display or print the annotation **or allow it to interact
    /// with the user**, regardless of its annotation type"*.
    ///
    /// **Sourced, not chosen.** The clause is an unqualified imperative
    /// addressed to the processor, and keyboard tab navigation is user
    /// interaction. §12.5.1 says nothing about this; cite §12.5.3.
    Hidden,
    /// `/F` bit 6, **NoView**, with `ToggleNoView` (bit 9) clear —
    /// §12.5.3: *"do not display the annotation on the screen **or allow it
    /// to interact with the user**"*.
    ///
    /// **Sourced, with one carve-out that is also sourced.** ISO 32000-2
    /// Table 167 defines `ToggleNoView` as inverting `NoView` *"for
    /// annotation selection and mouse hovering"*, and tabbing to an
    /// annotation **selects** it — so a `NoView + ToggleNoView` annotation
    /// is designed to appear at exactly the moment a tab reaches it, and
    /// stays in the sequence. (ISO 32000-1 says only *"for certain
    /// events"*, which would not support the carve-out on its own; the
    /// carve-out rests on 2.0's explicit list.)
    NoView,
    /// `/Subtype /TrapNet` — a two-clause derivation, and pdfcer's reading.
    ///
    /// §14.11.6.2 requires a trap network's `/F` to be *"present, with the
    /// Print and ReadOnly flags set and all others clear"* — a `shall`. And
    /// `ReadOnly`'s head sentence in §12.5.3 is *"do not allow the
    /// annotation to interact with the user"*. So a conforming trap network
    /// is always read-only, and a read-only annotation is not interacted
    /// with.
    ///
    /// **Weaker than [`Self::Hidden`], and the difference is worth keeping:**
    /// `ReadOnly`'s next sentence narrows its illustration to the mouse and
    /// drops to `should`, so excluding *keyboard* interaction is an
    /// inference from the head sentence rather than a stated rule. A trap
    /// network is prepress output for a RIP; nothing about it is for a
    /// person to tab to.
    TrapNet,
    /// `/Subtype /Popup` — **pdfcer's choice**, and nothing in the standard
    /// excludes it by name.
    ///
    /// The argument, from §12.5.6.14's own `shall`s: a popup *"shall have no
    /// appearance stream or associated actions of its own"*, so tabbing to
    /// one can trigger nothing and there is nothing to focus; it *"shall not
    /// appear alone"* but belongs to a parent markup annotation that is
    /// itself in the sequence, so giving it a position visits one logical
    /// object twice; and `/Open` defaults to `false`, so the common case is
    /// a popup that is not on screen at all. An off-screen thing that is
    /// nonetheless tabbed to is the invisible-inference failure rule 4
    /// exists to prevent.
    Popup,
}

/// Which rule produced a [`TabSequence`] — the honest answer to *"where did
/// this order come from?"*, and the field a disclosure should be written
/// from.
///
/// [`TabSequence::derived`] is a convenience over this and cannot say as
/// much: `false` is the right answer both for a sequence pdfcer **read out
/// of the file** and for one it **could not produce at all**, and a
/// disclosure that conflates those two tells the operator nothing. This is
/// the same reason [`PageTabs::array_order_governs`](pdfcer_annot::annot_change::PageTabs::array_order_governs) returns
/// [`ArrayOrderGoverns`](pdfcer_annot::annot_change::ArrayOrderGoverns) rather than a `bool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabOrderBasis {
    /// `/Tabs /A`: the `/Annots` array order **is** the tab order, and the
    /// file says so (ISO 32000-2 §12.5.1, `A` bullet). Nothing is inferred.
    StatedArrayOrder,
    /// `/Tabs /W`: widgets in `/Annots` order, then everything else.
    ///
    /// The first pass is stated. **What the second pass visits is
    /// contested inside ISO 32000-2 itself** — Table 31 says the same array
    /// ordering, §12.5.1 says row order (spec corpus `TAB-A1`) — so the
    /// tail is governed by [`pdfcer_settings::WidgetTabTail`] and disclosed
    /// in [`TabSequence::notes`], never silently chosen.
    StatedWidgetOrder,
    /// `/Tabs /R`: rows, computed from `/Rect` geometry.
    ComputedRowOrder,
    /// `/Tabs /C`: columns, computed from `/Rect` geometry.
    ComputedColumnOrder,
    /// `/Tabs` absent, or a name outside Table 30/31's closed set.
    ///
    /// The `/Annots` array order, used as a **reader convention** rather
    /// than as anything the file states. Neither edition names a fallback
    /// — neither even acknowledges that a tab order exists in this case
    /// (spec corpus `TAB-N1`) — so this basis is pdfcer choosing, and
    /// [`TabSequence::notes`] says so in words.
    ArrayOrderByConvention,
    /// `/Tabs /S`: structure order, which pdfcer cannot compute.
    ///
    /// [`TabSequence::order`] is **empty**, and that emptiness is the
    /// point: a silent fall back to `/Annots` order would hand the caller a
    /// sequence indistinguishable from a real one. §12.5.1 puts the visit
    /// order in the structure tree (§14.7); pdfcer has no structure-tree
    /// walker, and inventing one branch of it would be worse than saying so.
    NotDerivedStructure,
}

impl TabOrderBasis {
    /// Whether pdfcer **computed** this sequence rather than reading it out
    /// of the file — the value behind [`TabSequence::derived`].
    ///
    /// [`Self::NotDerivedStructure`] answers `false` because nothing was
    /// computed; [`Self::StatedArrayOrder`] answers `false` because nothing
    /// needed to be. Use the variant itself to tell those apart.
    #[must_use]
    pub const fn is_computed(self) -> bool {
        matches!(
            self,
            Self::ComputedRowOrder | Self::ComputedColumnOrder | Self::ArrayOrderByConvention
        )
    }
}

/// The order in which a reader visits one page's annotations, and
/// everything pdfcer had to infer to say so (ISO 32000-1 §12.5.1;
/// ISO 32000-2 §12.5.1 adds `/A` and `/W`).
///
/// # What this type is for
///
/// [`PageTabs`] answers *"what does the file say?"* and
/// [`PageTabs::array_order_governs`](pdfcer_annot::annot_change::PageTabs::array_order_governs) answers *"how much of the order does
/// `/Annots` govern?"* — both honestly, and neither is a sequence. A shell
/// that wants to move focus from one field to the next needs the sequence,
/// and deriving it from geometry in the shell would let `pdfcer` the CLI
/// and a GUI disagree about which field is second on the same page. The
/// rules are the standard's; the answer belongs in one place.
///
/// # Every annotation a reader visits, not only the widgets
///
/// [`Self::order`] covers every annotation the page's `/Annots` reaches
/// **that a reader tabs to**. §12.5.1 defines the order over the page's
/// annotations and excludes no *subtype*, so a `/Link` and a `/Text` note
/// take their places among the form fields. A caller that tabs only through
/// form fields filters afterwards; filtering first and ordering second is a
/// different — and wrong — answer under `/R` and `/C`, because removing a
/// non-widget from the input changes which annotations fall into which row,
/// and under [`pdfcer_settings::WidgetTabTail::RowOrder`] it changes the
/// tail outright.
///
/// What a reader does **not** tab to is in [`Self::excluded`] with its
/// reason, so the two together are still the whole array.
///
/// # Nothing here is written to the file
///
/// This is a read-only derivation. It never writes `/Tabs`, never permutes
/// `/Annots`, and records no command — see
/// `reorder_annotations` for the
/// permuting verb, and the reasoning in its docs for why pdfcer declines to
/// write `/Tabs` as a side effect of anything.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TabSequence {
    /// Every annotation on the page, in visit order.
    ///
    /// **Empty when [`Self::basis`] is
    /// [`TabOrderBasis::NotDerivedStructure`]** — see that variant. Empty
    /// also, and unremarkably, for a page with no annotations.
    ///
    /// Entries are the objects `/Annots` reaches by **indirect reference**.
    /// A dictionary written directly into the array (Table 164 permits it)
    /// has no identity to be named by and is counted in [`Self::pinned`]
    /// instead — it is still tabbed to by a reader, and pdfcer cannot say
    /// where in this list it belongs, which is exactly the kind of gap
    /// rule 4 requires be stated rather than rounded off.
    pub order: Vec<ObjId>,
    /// What the page's own `/Tabs` entry says, verbatim.
    ///
    /// Read from the **page dictionary only**. `/Tabs` is **not
    /// inheritable** — §7.7.3.3's *"attributes that are not explicitly
    /// identified in the table as inheritable shall not be inherited"*, and
    /// the four inheritable page attributes are `/Resources`, `/MediaBox`,
    /// `/CropBox` and `/Rotate` — so an ancestor `/Pages` node carrying
    /// `/Tabs` states nothing about this page.
    pub stated: PageTabs,
    /// Which rule produced [`Self::order`]. The precise answer; prefer it
    /// to [`Self::derived`] for anything the operator will read.
    pub basis: TabOrderBasis,
    /// `true` when pdfcer **computed** the order rather than reading it out
    /// of the file — [`TabOrderBasis::is_computed`].
    ///
    /// Provided because it is the coarse question a caller usually has
    /// (*"is this an inference I owe the operator a disclosure about?"*).
    /// It cannot distinguish *read from the file* from *not derived at
    /// all*; [`Self::basis`] can.
    pub derived: bool,
    /// The page rotation applied before any geometry was compared, in
    /// degrees clockwise (`0`, `90`, `180`, `270`).
    ///
    /// §12.5.1 closes its `/R` / `/C` / `/S` descriptions with *"these
    /// descriptions assume the page is being viewed in the orientation
    /// specified by the `Rotate` entry"*, so a row on a `/Rotate 90` page
    /// runs down the unrotated page. `0` under every basis that compares no
    /// geometry.
    pub rotate: u16,
    /// `true` when the document's `/ViewerPreferences` `/Direction` is
    /// `/R2L`, so rows were walked right-to-left and columns ordered
    /// right-to-left (§12.5.1 makes the direction a `shall`, determined by
    /// §12.2's entry).
    ///
    /// `false` under every basis that compares no geometry, and for the far
    /// more common `/L2R`.
    pub right_to_left: bool,
    /// `/Annots` entries that are not indirect references, and so cannot
    /// appear in [`Self::order`].
    ///
    /// Non-zero means the sequence is **incomplete**, not merely shorter:
    /// a reader tabs to these annotations and pdfcer cannot say where.
    pub pinned: usize,
    /// Annotations on the page that a reader does not tab to, and why.
    ///
    /// Not a subset of [`Self::order`] — these are the annotations left
    /// **out** of it, so `order.len() + excluded.len() + pinned` is the
    /// page's whole `/Annots` array. A caller that needs the full set (to
    /// draw every annotation, say) has it here rather than having to re-read
    /// the array and re-derive which ones were dropped.
    ///
    /// They take no part in forming rows or columns either: an annotation a
    /// reader never visits cannot be *in* a row of ones it does, and letting
    /// an invisible rectangle decide where two visible rows divide would be
    /// an inference with nothing on screen to check it against.
    ///
    /// Order follows `/Annots`, not the visit order — there is no visit
    /// order for these.
    pub excluded: Vec<(ObjId, TabExclusion)>,
    /// The rule-4 disclosure, as operator-readable sentences.
    ///
    /// One per inference or gap, in the order they were made, ready to be
    /// printed verbatim off-canvas. Empty only when nothing was inferred —
    /// which happens for exactly one basis,
    /// [`TabOrderBasis::StatedArrayOrder`] on a page whose every entry is a
    /// reference.
    pub notes: Vec<String>,
}
