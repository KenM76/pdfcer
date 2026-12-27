//! What reading an outline found wrong, counted rather than raised.

use super::*;

/// What the outline read could not do, counted.
///
/// Every field is something a front end can put in a sentence, and every
/// non-zero field means the returned tree is a *reading* of the document
/// rather than a transcription of it. That distinction is `CLAUDE.md`
/// rule 4 applied to structure: a truncated or partly-guessed outline
/// must be visibly so.
///
/// Counted rather than itemised, following
/// `crate::pageops::references::DanglingReport`'s precedent: an
/// outline with 300 broken destinations should say "300", and the list
/// is what a future repair flow would need rather than something to
/// carry unused now.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct OutlineDiagnostics {
    /// Total items read, at every level. The tree's real size, as
    /// opposed to anything `/Count` claimed.
    pub items: usize,
    /// Deepest level reached, `0` for a flat outline.
    pub max_depth: usize,
    /// Whether [`MAX_OUTLINE_ITEMS`] was hit and the read stopped early.
    ///
    /// When true the tree is **incomplete** and must be presented as
    /// such.
    pub item_budget_exhausted: bool,
    /// How many subtrees were cut off at [`MAX_OUTLINE_DEPTH`].
    ///
    /// Each one is an item that has children in the file and none in the
    /// returned tree.
    pub depth_truncations: usize,
    /// How many links were refused because they pointed at an object
    /// already visited — the cycle guard firing.
    ///
    /// Non-zero means the file's outline contains a loop. Requirement
    /// (4) of the brief: bounded traversal, **reported**.
    pub cycles_broken: usize,
    /// How many `/First` or `/Next` values were present but not indirect
    /// references, truncating a chain.
    pub non_reference_links: usize,
    /// How many outline objects did not resolve to a dictionary — a
    /// dangling reference (§7.3.10) or an object of the wrong type.
    pub unreadable_items: usize,
    /// How many items had an absent or non-string `/Title`, which Table
    /// 153 marks required.
    pub titles_unreadable: usize,
    /// How many titles decoded with at least one U+FFFD substitution.
    pub titles_inexact: usize,
    /// How many items with children carried no usable `/Count`, so their
    /// open/closed state was defaulted.
    ///
    /// A genuine conformance failure, not merely an inconvenience: Table
    /// 153 makes `/Count` *"required if the item has any descendants"*,
    /// and because there is **no `/Open` key** the sign of `/Count` is
    /// the only place the state can live. An item with children and no
    /// `/Count` has not stated whether it is open, and no amount of
    /// reading elsewhere in the file recovers it.
    ///
    /// **The default is closed.** A wrongly-closed node still shows that
    /// children exist — the twisty is drawn either way — and costs the
    /// operator one click. A wrongly-*open* node on a large damaged
    /// outline floods the panel with entries the author meant to hide,
    /// and there is no equally cheap recovery from that.
    pub open_state_defaulted: usize,
    /// How many items' `/Count` **magnitude** disagreed with the number
    /// of visible descendants the traversal actually found.
    ///
    /// The cross-check the PDF_Spec RAG recommends: build the tree from
    /// the linked list, take only the open/closed **bit** from `/Count`,
    /// and then use the magnitude solely to detect that the file is
    /// internally inconsistent. A non-zero value here almost always
    /// means the document was edited by a tool that moved bookmarks
    /// without recomputing the counts — worth telling an operator,
    /// never worth acting on.
    ///
    /// The magnitude counts **visible descendants at all levels, the
    /// item itself excluded**, and a *closed* child contributes exactly
    /// one (itself) and none of its own subtree. See
    /// [`Outline::visible_item_count`] for the arithmetic, which is
    /// verified against the standard's Annex H.6 worked example.
    ///
    /// **Zero when the tree was truncated**, because a truncated
    /// traversal cannot honestly disagree with anything. See
    /// [`Outline::items`]'s producer, [`read_outline`].
    pub count_disagreements: usize,
    /// Whether the **root** outline dictionary's `/Count` disagreed with
    /// the visible-item total.
    ///
    /// Separate from [`OutlineDiagnostics::count_disagreements`] because
    /// the root's `/Count` counts a **different quantity**: all visible
    /// items at every level *including the top-level items themselves*,
    /// where an item's `/Count` excludes itself. Conflating the two
    /// readings is, per the PDF_Spec RAG, "the single most likely defect
    /// in an outline reader".
    pub root_count_disagreement: bool,
    /// The root outline dictionary's declared `/Count` (Table 152),
    /// verbatim.
    ///
    /// `None` when absent, which Table 152 says *"shall be omitted if
    /// there are no open outline items"*. **Never infer "this document
    /// has no bookmarks" from that** — the RAG files the root's omission
    /// rule as `OL-A2` because it contradicts its own value definition
    /// for a flat outline, where the top-level items are always visible
    /// and yet no item is "open". Use [`Outline::items`] being empty.
    pub declared_root_count: Option<i64>,
    /// How many items carried **both** `/Dest` and `/A`, which §12.3.3
    /// forbids.
    ///
    /// See `resolve_item_destination` for which one wins and why.
    pub dest_and_action_both_present: usize,
    /// How many explicit destinations could not be mapped to a page
    /// index — the [`Destination::UnmappedPage`] count.
    pub unmapped_pages: usize,
    /// How many named destinations neither namespace defined — the
    /// [`Destination::Named`] count.
    pub unresolved_names: usize,
    /// How many destination names resolved in the namespace their
    /// **type** did not point at — spec ambiguity `DEST-A1`, disclosed.
    ///
    /// §12.3.2.3 offers exactly one discriminator between its two
    /// namespaces: a `/Dest` that is a **name object** belongs to the
    /// PDF 1.1 catalog `/Dests` dictionary, and one that is a **string**
    /// belongs to the PDF 1.2 `/Names → /Dests` tree. It states no
    /// precedence and no fallback for a file that puts the key in the
    /// other one.
    ///
    /// pdfcer searches both regardless of type, because a type-strict
    /// resolver fails on documents other readers open — but that
    /// leniency is a **choice pdfcer made where the standard was silent**,
    /// and rule 4 says a choice like that is disclosed rather than
    /// assumed. Non-zero here means "these bookmarks work in pdfcer
    /// because pdfcer was lenient", which is exactly what an operator
    /// preparing a file for a stricter reader needs to know.
    pub cross_namespace_resolutions: usize,
    /// How many destination arrays named a fit style pdfcer does not
    /// implement.
    pub unknown_views: usize,
    /// How many destination arrays were missing a required fit-style
    /// name or a required numeric parameter.
    pub malformed_views: usize,
    /// How many `/A` values were not a dictionary, or carried no
    /// readable `/S`.
    pub unreadable_actions: usize,
    /// How many named destinations the document defines across both
    /// namespaces.
    ///
    /// Context rather than a defect: "4 of this file's 900 bookmarks did
    /// not resolve" reads very differently from "4 did not resolve and
    /// the file defines no names at all", and the second case points at
    /// a lost `/Names` tree rather than at four bad bookmarks.
    pub named_destinations_defined: usize,
    /// Why the page tree could not be walked, when it could not be.
    ///
    /// When this is `Some`, **no** explicit destination could be mapped
    /// to an index, and every one of them is a
    /// [`Destination::UnmappedPage`] for that reason alone rather than
    /// because it was broken. A UI must say so — reporting "900 broken
    /// bookmarks" when the real fault is one unreadable page tree sends
    /// the operator after the wrong problem.
    pub page_tree_error: Option<PageTreeError>,
}

impl OutlineDiagnostics {
    /// Whether the returned tree is a complete transcription of the
    /// file's outline, with nothing truncated, defaulted or guessed.
    ///
    /// Deliberately strict: a single U+FFFD in one title makes this
    /// `false`. The point is to give a UI one cheap test for *"can I
    /// present this as simply the document's bookmarks?"*, and anything
    /// looser would let a partly-inferred tree pass as a faithful one.
    ///
    /// [`OutlineDiagnostics::named_destinations_defined`] is excluded
    /// because it is context, not a defect. Everything else counts.
    #[must_use]
    pub const fn is_faithful(&self) -> bool {
        !self.item_budget_exhausted
            && self.depth_truncations == 0
            && self.cycles_broken == 0
            && self.non_reference_links == 0
            && self.unreadable_items == 0
            && self.titles_unreadable == 0
            && self.titles_inexact == 0
            && self.open_state_defaulted == 0
            && self.count_disagreements == 0
            && !self.root_count_disagreement
            && self.dest_and_action_both_present == 0
            && self.unmapped_pages == 0
            && self.unresolved_names == 0
            && self.cross_namespace_resolutions == 0
            && self.unknown_views == 0
            && self.malformed_views == 0
            && self.unreadable_actions == 0
            && self.page_tree_error.is_none()
    }
}
