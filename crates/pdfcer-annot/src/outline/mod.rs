//! # The document outline — bookmarks, read (ISO 32000-1 §12.3.3, §12.3.2)
//!
//! A PDF's *document outline* is the tree a viewer shows in its
//! bookmarks panel. This module turns the raw, pointer-linked structure
//! the file stores — `/Root /Outlines`, then `/First` / `/Next` /
//! `/Parent` chains of indirect references — into an owned
//! [`Vec<OutlineItem>`] with resolved titles, resolved destinations, and
//! a resolved **0-based page index** wherever the file makes one
//! reachable.
//!
//! It is a **reader**. Nothing here mutates a document, and nothing here
//! is on the round-trip path (`CLAUDE.md` rule 3): the outline is parsed
//! into a parallel value tree and the file's own objects are untouched.
//! Outline *authoring* and outline *carryover across page operations*
//! live elsewhere — see `crate::pageops::outline`, which rebuilds an
//! outline for an assembled document and is a deliberately different job
//! with different simplifications.
//!
//! ## What the file actually stores, and why reading it is not trivial
//!
//! §12.3.3 stores the outline as a doubly-linked tree of indirect
//! references. Table 152 gives the **root** dictionary:
//!
//! | Key | Meaning |
//! |---|---|
//! | `/Type` | `/Outlines` (optional, but conventional) |
//! | `/First` / `/Last` | the first and last **top-level** items |
//! | `/Count` | the number of *visible* items at all levels |
//!
//! Table 153 gives each **item** dictionary: `/Title`, `/Parent`,
//! `/Prev`, `/Next`, `/First`, `/Last`, `/Count`, `/Dest`, `/A`, `/SE`,
//! `/C`, `/F`.
//!
//! Three properties of that encoding drive nearly every design decision
//! in this file:
//!
//! **1. There is no array anywhere.** A sibling list is a `/Next` chain
//! and a child list is `/First` plus a `/Next` chain. Nothing bounds
//! either. A `/Next` that points back at an earlier sibling is a
//! perfectly well-formed *file* — the syntax is valid, the references
//! resolve — and it describes an infinite list. A reader that follows
//! the chain until it ends never returns. See
//! [`MAX_OUTLINE_DEPTH`] and the cycle guard below; this is requirement
//! (4) of the module's brief and is treated as a correctness property,
//! not a hardening nicety. **A PDF reader that hangs on a bad outline is
//! worse than one that reports a truncated tree.**
//!
//! **2. `/Count` is not a child count.** This is the single easiest
//! thing to get wrong in §12.3.3, because the key is named `Count` and
//! sits next to `/First` and `/Last`. Its **sign** carries the item's
//! open/closed state and its **magnitude** counts *visible descendants
//! at all levels* — not immediate children. An item with two children,
//! each with three children of their own, all expanded, has `/Count 8`.
//! The same item collapsed has `/Count -2` (§12.3.3: for a closed item
//! the magnitude is the number of descendants that *would* become
//! visible if it were reopened, i.e. its immediate children). pdfcer
//! therefore reads **only the sign** for structure, records the declared
//! magnitude verbatim in [`OutlineItem::declared_count`] for
//! diagnostics, and derives the real child count from the traversal. The
//! fixture `basic-tree.pdf` exists to pin exactly this: it declares
//! `/Count 9` on an item with two children, so a reader that trusts the
//! magnitude fails visibly.
//!
//! **3. A destination is four different things.** §12.3.2 lets an item
//! reach a page by an explicit array, by a name resolved through either
//! of two catalog namespaces, or by an action dictionary that itself
//! carries any of those. All four are handled here; see
//! [`Destination`].
//!
//! ## Contract
//!
//! - **Infallible.** [`read_outline`] and [`parse_outline`] return a
//!   tree, never a `Result`. Malformed input yields a *partial* tree
//!   plus a populated [`OutlineDiagnostics`]. There is no input that
//!   makes them panic, abort, recurse without bound, or loop — that is
//!   the crate-wide panic-free policy (`lib.rs`'s `deny(unwrap_used,
//!   expect_used, panic, indexing_slicing)`) applied to a structure that
//!   is unusually easy to weaponise.
//! - **Bounded.** At most [`MAX_OUTLINE_ITEMS`] items are read, at most
//!   [`MAX_OUTLINE_DEPTH`] levels deep, and no object is visited twice.
//!   Every one of those three limits, when it bites, sets a flag on
//!   [`OutlineDiagnostics`]. A truncated tree is never silently
//!   presented as a complete one — that is `CLAUDE.md` rule 4
//!   (*fuzzy, never sneaky*) applied to a structural inference.
//! - **Nothing is dropped silently.** An item whose destination cannot
//!   be resolved keeps its place in the tree with the most specific
//!   [`Destination`] variant the file supports — an unresolvable name
//!   stays a [`Destination::Named`], a page object that is not in the
//!   page tree becomes a [`Destination::UnmappedPage`] carrying the
//!   object id that failed. Requirement (1) of the brief: *a destination
//!   that names a page object not in the tree is a real corruption case
//!   — surface it, do not silently drop the bookmark.*
//!
//! ## Relationship to `crate::pageops::references`
//!
//! `pageops::references::DestinationResolver` already resolves a
//! destination to a **page object id**, for the delete/extract dangling
//! census. It is deliberately *not* reused here, and that is a known,
//! recorded duplication rather than an oversight:
//!
//! `DestinationResolver` answers "*which page?*" and discards the view
//! parameters on the way. This module needs "*which page, and looking at
//! it how?*" — `/XYZ`'s left/top/zoom, `/FitR`'s rectangle — because a
//! bookmarks panel that navigates to the right page at the wrong zoom is
//! a visible defect. For a destination reached **by name** the view
//! parameters live in the name tree's value, which `DestinationResolver`
//! flattens into a private map with no accessor. Getting at them means
//! either flattening the name tree again (what this module does) or
//! adding a lookup accessor to `references.rs`.
//!
//! **The accessor is the better end state** — one flatten, one set of
//! semantics — and the refactor is small: expose
//! `DestinationResolver::lookup(&self, key: &[u8]) -> Option<&Object>`
//! and have `NamedDestinations` become a thin wrapper over it. It is
//! not done here only because this module was written under a file-
//! ownership constraint that put `references.rs` off limits. Until then,
//! the two flatteners are kept **behaviourally identical on purpose**,
//! including the collision rule (see `NamedDestinations::new`), so
//! that a document cannot resolve one way for the bookmarks panel and a
//! different way for the delete census.
//!
//! ## Spec sources
//!
//! **Every clause and table number here is ISO 32000-1:2008 (PDF 1.7).**
//! That is worth stating rather than assuming, because ISO 32000-2
//! renumbers the two tables this module depends on most, and in opposite
//! directions: 1.7's Table 153 (outline item) becomes 2.0's Table 151,
//! while 1.7's Table 151 (destination syntax) becomes 2.0's Table 149. A
//! citation without an edition is a citation that will eventually be
//! read against the wrong table.
//!
//! - `iso32000__s__12.3.3.md` — §12.3.3, Tables 152/153/154: the outline
//!   model, `/Count`'s two different meanings, the flag bits, and the
//!   worked example in Annex H.6 that pins the `/Count` arithmetic.
//! - `iso32000__s__12.3.2.md` — §12.3.2, Table 151: destination syntax
//!   for `/XYZ`, `/Fit`, `/FitH`, `/FitV`, `/FitR`, `/FitB`, `/FitBH`,
//!   `/FitBV`; §12.3.2.2 explicit destinations; §12.3.2.3 named
//!   destinations and the two namespaces.
//! - `iso32000__s__12.6.4.2.md` — §12.6.4.2/.3/.4: the `/GoTo`,
//!   `/GoToR` and `/GoToE` actions, Tables 199/200/201, and Table 198's
//!   registry of the twenty action types. (Note the standard's own
//!   erratum, recorded in that RAG entry: Table 193's `/S` row misdirects
//!   to "Table 194"; the registry is **Table 198**.)
//! - `iso32000__s__7.9.6.md` — name trees: `/Names` as an alternating
//!   key/value array, `/Kids` for interior nodes, and byte-by-byte key
//!   comparison.
//! - `iso32000__s__7.11.md` — file specifications, for `/GoToR`'s `/F`.
//! - `iso32000__s__7.9.2.md` — `/Title` is a *text string*: UTF-16BE
//!   when it starts `FE FF`, PDFDocEncoding (Annex D.3) otherwise. Table
//!   35 and §7.9.2.2 name "bookmark names" explicitly, so this is
//!   stated rather than inferred.
//! - `iso32000__s__7.3.10.md` — a dangling reference resolves to `null`
//!   and *"shall not be considered an error"*, which is why an
//!   unreadable link truncates a chain rather than failing the parse.
//!
//! ## Spec ambiguities this module resolves by policy
//!
//! Three questions the standard does not answer. Each is resolved here
//! the same way the rest of the crate resolves it, and each is
//! **disclosed** rather than silently decided — which is the shape
//! `CLAUDE.md` rule 4 asks for and the shape the PDF_Spec RAG's
//! ambiguity register is built to track.
//!
//! - **`OL-A1` — an item carrying both `/Dest` and `/A`.** Table 153
//!   marks them mutually exclusive in *both* rows and then says nothing
//!   about a file that carries both. See
//!   `resolve_item_destination`; counted in
//!   [`OutlineDiagnostics::dest_and_action_both_present`].
//! - **`DEST-A1` — a destination name defined in the "wrong"
//!   namespace.** §12.3.2.3 gives no precedence or fallback rule between
//!   the two, and the only discriminator it offers is the *type* of the
//!   reference value (a name object means the PDF 1.1 dictionary, a
//!   string means the PDF 1.2 tree). pdfcer searches both regardless of
//!   type, and counts the mismatches in
//!   [`OutlineDiagnostics::cross_namespace_resolutions`]. See
//!   `NamedDestinations::new`.
//! - **`EF-A3` — `/UF` versus `/F` on a file specification.** No
//!   precedence rule exists; the RAG's derived reading prefers `/UF` for
//!   any textual use and recommends the choice be a setting. See
//!   [`file_spec_bytes`].
//!
//! ## Behavioural reference
//!
//! `D:\Dev\Rag-Specialized\Acrobat_Features\bookmarks__destinations_and_navigation.md`
//! records what Acrobat Reader honours, and pins three expectations this
//! module is built to meet: the `must_have` view types are `/XYZ`,
//! `/Fit`, `/FitH`, `/FitV` and `/FitR` in **both** direct and named
//! form; open/closed state comes from the `/Count` **sign**; and a
//! bookmark may carry any action type, not just navigation — for which
//! that RAG recommends the *recognize-and-disclose-never-execute*
//! posture already established for form-field JavaScript. This module
//! implements the "recognize and disclose" half:
//! [`Destination::NonNavigation`] names the action's `/S` and evaluates
//! nothing.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::{HashMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::limits::{MAX_NAME_TREE_DEPTH, MAX_NAME_TREE_NODES};
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{PageTreeError, page_slots};

/// Maximum outline items walked (pdfcer policy). Bounds both the
/// dangling census and outline subsetting against a `/Next` chain that
/// does not terminate.
pub const MAX_OUTLINE_ITEMS: usize = 200_000;
use pdfcer_fonts::textstring::decode_text_string;

mod clip;
mod dest_reader;
mod destination;
mod diagnostics;
mod read;
pub use clip::{
    OUTLINE_CLIP_MAGIC, OutlineClip, OutlineClipError, OutlineClipItem, OutlineClipLoss,
};
pub use dest_reader::DestinationReader;
use dest_reader::*;
pub use destination::{DestView, Destination, RemoteTarget, dest_array};
pub use diagnostics::OutlineDiagnostics;
use read::*;
pub use read::{file_spec_bytes, parse_outline, read_launch_file, read_outline};

/// Maximum outline nesting read (pdfcer policy, `ARCHITECTURE.md` §10).
///
/// §12.3.3 imposes no nesting limit, and Annex C's implementation limits
/// do not mention outlines either, so this is **pdfcer policy on
/// untrusted input** rather than a spec constant. The value matches
/// `crate::pageops::outline`'s own `MAX_OUTLINE_DEPTH` deliberately:
/// a tree the reader can display but the assembler would silently
/// flatten is a worse failure than either limit alone.
///
/// Thirty-two levels is far past anything a document produces on
/// purpose — a technical manual with parts, chapters, sections,
/// subsections and figures reaches five. Exceeding it sets
/// [`OutlineDiagnostics::depth_truncations`]; it never panics and never
/// drops the ancestors that were read.
pub const MAX_OUTLINE_DEPTH: usize = 32;

/// How many variants [`Destination`] has, pinned so that adding one cannot
/// ship without the consuming shells being told.
///
/// Not part of the public API surface in any meaningful sense — it exists
/// for `variant_count_is_pinned_so_a_new_one_cannot_ship_unannounced`,
/// whose doc comment explains why a tripwire is the only mechanism
/// available for this particular hazard.
#[cfg(test)]
const DESTINATION_VARIANTS: usize = 5;

/// Maximum hops followed while chasing a destination through names and
/// `/D` wrappers before giving up.
///
/// §12.3.2.3 does not forbid a named destination whose value is another
/// name, so the resolution is a small graph walk and needs its own
/// bound. Matches the bound
/// [`crate::pageops::references::DestinationResolver`] uses for the same
/// walk, for the consistency reason given in the module docs.
const MAX_DEST_HOPS: usize = 8;

// ---------------------------------------------------------------------
// Public data model
// ---------------------------------------------------------------------

/// One entry in the document outline, with its subtree.
///
/// Owned rather than borrowed from the graph: a bookmarks panel outlives
/// any single borrow of the document, and an outline is small enough
/// (thousands of short strings) that copying it is cheaper than
/// threading a lifetime through the GUI.
///
/// `#[non_exhaustive]` because Table 153 has entries this Pass does not
/// read yet — `/SE` (the structure element a bookmark corresponds to,
/// needed for tagged-PDF navigation) is the obvious next one — and
/// adding a field must not be a breaking change.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct OutlineItem {
    /// The object id of this item's own dictionary.
    ///
    /// Carried because identity is what a GUI needs and the tree cannot
    /// otherwise supply: selecting a bookmark, scrolling back to it
    /// after a reload, or (later) editing it all key off the object, not
    /// off a path through the tree that any edit invalidates.
    pub id: ObjId,
    /// `/Title` decoded as a §7.9.2 text string.
    ///
    /// Empty when `/Title` is absent or is not a string — both are
    /// malformed (Table 153 marks `/Title` **required**) and both are
    /// counted in [`OutlineDiagnostics::titles_unreadable`]. An empty
    /// title is not itself an error: a file may legitimately carry one.
    pub title: String,
    /// `false` when at least one byte of `/Title` could not be decoded
    /// and U+FFFD was substituted.
    ///
    /// Surfaced rather than folded into `title` because of `CLAUDE.md`
    /// rule 4: a title pdfcer partly guessed at must be visibly distinct
    /// from one it read exactly. See
    /// [`pdfcer_fonts::textstring::DecodedText::exact`] for the three ways this
    /// goes false.
    pub title_exact: bool,
    /// Where this bookmark navigates, as far as the file makes knowable.
    ///
    /// `None` means the item carries neither `/Dest` nor `/A` — a legal
    /// and common shape for a pure grouping entry ("Part II") that only
    /// exists to hold children.
    pub destination: Option<Destination>,
    /// This item's children, in document order.
    pub children: Vec<OutlineItem>,
    /// Whether this item's children are shown expanded by default.
    ///
    /// **Derived from the sign of `/Count` and nothing else** (§12.3.3;
    /// see the module docs). Defaults to `false` when `/Count` is absent
    /// — see [`OutlineDiagnostics::open_state_defaulted`] for why closed
    /// is the safe default.
    pub open: bool,
    /// Nesting depth: `0` for a top-level item, `1` for its children,
    /// and so on.
    ///
    /// Redundant with the tree's shape, and carried anyway because every
    /// consumer that renders a flat list with indentation would
    /// otherwise recompute it, and one of them would eventually
    /// recompute it wrong.
    pub level: usize,
    /// The raw `/Count` integer as the file declared it, un-interpreted.
    ///
    /// Kept **verbatim** so a diagnostic can compare the file's claim
    /// against the traversal's finding without re-reading the document.
    /// `None` when `/Count` is absent or is not an integer. Do not use
    /// this to size anything — see the module docs on why the magnitude
    /// is not a child count.
    pub declared_count: Option<i64>,
    /// `/C` — the item's display colour in DeviceRGB, components in
    /// `0.0..=1.0` (Table 153, PDF 1.4).
    ///
    /// `None` when absent or not an array of three numbers. Not clamped:
    /// an out-of-range component is a defect the caller should see
    /// rather than one this module launders.
    pub color: Option<[f64; 3]>,
    /// `/F` — the item's display style flags as the file declared them
    /// (Table 153 declares the key, **Table 154** defines the bits; PDF
    /// 1.4, default 0).
    ///
    /// Stored raw rather than as booleans because the field is a bit
    /// field with room to grow and pdfcer should not silently discard
    /// bits it does not recognise. Use [`OutlineItem::is_italic`] and
    /// [`OutlineItem::is_bold`] for the two defined bits.
    pub style_flags: Option<i64>,
}

impl OutlineItem {
    /// `/F` bit **position 1** — italic (Table 154).
    ///
    /// Recorded as the mask `1 << (1 - 1)`. Table 154 numbers bits from
    /// 1 at the low-order end.
    const FLAG_ITALIC: i64 = 1;
    /// `/F` bit **position 2** — bold (Table 154).
    ///
    /// **The intuitive order is wrong** — the PDF_Spec RAG files this as
    /// `OL-T2` precisely because every reader's instinct is that bold
    /// comes first. Italic is bit 1; bold is bit 2. Getting these
    /// backwards produces a bookmarks panel that is *almost* right,
    /// which is the kind of defect that ships.
    const FLAG_BOLD: i64 = 2;

    /// Whether `/F` asks for an italic title.
    ///
    /// A named accessor rather than exposing the constant, so that a
    /// caller cannot accidentally test bit *value* 1 against bit
    /// *position* 1 — the classic off-by-one in PDF flag words, where
    /// the spec numbers positions from 1 and the arithmetic needs
    /// `1 << (position - 1)`.
    #[must_use]
    pub const fn is_italic(&self) -> bool {
        match self.style_flags {
            Some(flags) => flags & Self::FLAG_ITALIC != 0,
            None => false,
        }
    }

    /// Whether `/F` asks for a bold title.
    #[must_use]
    pub const fn is_bold(&self) -> bool {
        match self.style_flags {
            Some(flags) => flags & Self::FLAG_BOLD != 0,
            None => false,
        }
    }

    /// The 0-based page index this item navigates to within *this*
    /// document, if it reaches one.
    ///
    /// The convenience every caller wants and none should write twice:
    /// "jump to this bookmark" is the whole feature, and it needs
    /// exactly this number. Deliberately `None` for a remote
    /// (`/GoToR`) destination — that page index belongs to a different
    /// file and returning it here would let a caller scroll this
    /// document to a page the bookmark never meant.
    #[must_use]
    pub const fn page_index(&self) -> Option<usize> {
        match self.destination {
            Some(Destination::Page { page_index, .. }) => Some(page_index),
            _ => None,
        }
    }
}

/// A document's outline plus the record of what reading it cost.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Outline {
    /// Top-level items in document order. Empty when the document has
    /// no outline, which is the common case and not an error.
    pub items: Vec<OutlineItem>,
    /// What could not be read exactly. See [`OutlineDiagnostics`].
    pub diagnostics: OutlineDiagnostics,
}

impl Outline {
    /// Every item, at every level, in **document order** — the order a
    /// bookmarks panel lists them with everything expanded.
    ///
    /// Iterative with an explicit stack rather than recursive. Depth is
    /// already bounded by [`MAX_OUTLINE_DEPTH`] so recursion would in
    /// fact be safe here, but this method is the one a caller is most
    /// likely to reach for on a tree it built itself rather than one
    /// this module produced — and that tree carries no such bound.
    #[must_use]
    pub fn flatten(&self) -> Vec<&OutlineItem> {
        let mut out = Vec::with_capacity(self.diagnostics.items);
        let mut stack: Vec<&OutlineItem> = self.items.iter().rev().collect();
        while let Some(item) = stack.pop() {
            out.push(item);
            stack.extend(item.children.iter().rev());
        }
        out
    }

    /// How many items a bookmarks panel would show on first open —
    /// the quantity Table 152's root `/Count` declares.
    ///
    /// *"Total number of visible outline items at all levels of the
    /// outline"*, **including the top-level items themselves**. An item
    /// is visible when every ancestor between it and the root is open;
    /// a closed item is still visible itself, and hides only its
    /// descendants.
    ///
    /// ## The arithmetic, and how it was verified
    ///
    /// `visible(items) = Σ over items of (1 + if open { visible(children) } else { 0 })`
    ///
    /// The consequence worth stating, because it is the part that is
    /// easy to get wrong: a **closed child contributes exactly one** —
    /// itself — and none of its own subtree, however large. It is *not*
    /// skipped, and its descendants are *not* counted.
    ///
    /// This is not derived from the prose alone. ISO 32000-1's Annex H.6
    /// prints the same six-item outline twice, once fully open and once
    /// with one node closed, and every value in both printings
    /// reproduces under this formula — root 6→5, one item 4→3 (not
    /// 4→2), another 1→−1. Annex F corroborates from the other
    /// direction: *"skipping over any subtree that is closed (that is,
    /// whose parent's `Count` value is negative)."*
    ///
    /// Iterative, so a hand-built tree deeper than [`MAX_OUTLINE_DEPTH`]
    /// cannot overflow the stack here.
    #[must_use]
    pub fn visible_item_count(&self) -> usize {
        visible_count(&self.items)
    }
}

/// The visible-item total for one sibling list. See
/// [`Outline::visible_item_count`] for the rule this implements and the
/// Annex H.6 verification behind it.
fn visible_count(items: &[OutlineItem]) -> usize {
    let mut total = 0usize;
    let mut stack: Vec<&OutlineItem> = items.iter().collect();
    while let Some(item) = stack.pop() {
        total += 1;
        // A CLOSED item is itself visible; its descendants are not.
        if item.open {
            stack.extend(item.children.iter());
        }
    }
    total
}

/// Compare every item's declared `/Count` magnitude against the visible
/// descendants the traversal actually found, counting disagreements.
///
/// Returns this sibling list's own visible-item total, so one bottom-up
/// pass serves both the per-item check and the root check.
///
/// Recursion is safe here in a way it would not be in a public method:
/// this runs only over a tree [`read_siblings`] just produced, whose
/// depth is hard-capped at [`MAX_OUTLINE_DEPTH`].
///
/// An item with descendants but **no** `/Count` is deliberately not
/// reported here — it is already counted in
/// [`OutlineDiagnostics::open_state_defaulted`], and reporting the same
/// defect twice would make a UI double-count it.
fn check_counts(items: &[OutlineItem], disagreements: &mut usize) -> usize {
    let mut visible = 0usize;
    for item in items {
        let below = check_counts(&item.children, disagreements);
        if let Some(declared) = item.declared_count
            && u64::try_from(below).unwrap_or(u64::MAX) != declared.unsigned_abs()
        {
            *disagreements += 1;
        }
        visible += 1 + if item.open { below } else { 0 };
    }
    visible
}

// ---------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn writing_a_clip_deeper_than_the_cap_reports_the_cut() {
        fn chain(levels: usize) -> OutlineClipItem {
            let mut item = OutlineClipItem {
                title: String::new(),
                destination: None,
                open: false,
                color: None,
                style_flags: None,
                children: Vec::new(),
            };
            for _ in 1..levels {
                item = OutlineClipItem {
                    children: vec![item.clone()],
                    ..item
                };
            }
            item
        }
        let deep = OutlineClip {
            items: vec![chain(MAX_OUTLINE_DEPTH + 5), chain(3)],
        };
        let (bytes, loss) = deep.to_bytes_with_loss();
        assert_eq!(loss.cut_at_depth, 1);
        assert_eq!(loss.skipped_malformed, 0);
        assert_eq!(deep.to_bytes(), bytes);
        let (back, read_loss) = OutlineClip::from_bytes_with_loss(&bytes).unwrap();
        assert!(read_loss.is_empty());
        assert_eq!(back.len(), MAX_OUTLINE_DEPTH + 1 + 3);
    }

    /// A hand-built graph, so the traversal's guards can be tested on
    /// shapes no fixture generator should have to express — a `/First`
    /// pointing at an object of the wrong type, for instance.
    struct TestGraph {
        objects: BTreeMap<ObjId, Object>,
        trailer: Dict,
    }

    impl ObjectGraph for TestGraph {
        fn value(&self, id: ObjId) -> Option<&Object> {
            self.objects.get(&id)
        }
        fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
            self.trailer.get(key)
        }
    }

    /// Build a dictionary from `(key, value)` pairs.
    fn dict(entries: Vec<(&[u8], Object)>) -> Dict {
        let mut d = Dict::new();
        for (key, value) in entries {
            d.insert(Name::from(key), value);
        }
        d
    }

    fn reference(num: u32) -> Object {
        Object::Reference(ObjId::new(num, 0))
    }

    /// A one-page document whose catalog points at outline object 10,
    /// with `extra` objects laid on top.
    fn graph_with(extra: Vec<(u32, Object)>) -> TestGraph {
        let mut objects = BTreeMap::new();
        objects.insert(
            ObjId::new(1, 0),
            Object::Dict(dict(vec![
                (b"Type", Object::Name(Name::from(b"Catalog"))),
                (b"Pages", reference(2)),
                (b"Outlines", reference(10)),
            ])),
        );
        objects.insert(
            ObjId::new(2, 0),
            Object::Dict(dict(vec![
                (b"Type", Object::Name(Name::from(b"Pages"))),
                (b"Kids", Object::Array(vec![reference(3), reference(4)])),
                (b"Count", Object::Integer(2)),
            ])),
        );
        for num in [3u32, 4] {
            objects.insert(
                ObjId::new(num, 0),
                Object::Dict(dict(vec![
                    (b"Type", Object::Name(Name::from(b"Page"))),
                    (b"Parent", reference(2)),
                ])),
            );
        }
        for (num, value) in extra {
            objects.insert(ObjId::new(num, 0), value);
        }
        let mut trailer = Dict::new();
        trailer.insert(Name::from(b"Root"), Object::Reference(ObjId::new(1, 0)));
        TestGraph { objects, trailer }
    }

    /// An outline root dictionary pointing at `first`.
    fn outline_root(first: u32) -> Object {
        Object::Dict(dict(vec![
            (b"Type", Object::Name(Name::from(b"Outlines"))),
            (b"First", reference(first)),
            (b"Last", reference(first)),
        ]))
    }

    /// Would catch: a document with no `/Outlines` being treated as an
    /// error, or as a reason to return a non-empty tree.
    #[test]
    fn a_document_without_an_outline_reads_as_empty_and_faithful() {
        let mut graph = graph_with(vec![]);
        // Remove the /Outlines entry entirely.
        graph.objects.insert(
            ObjId::new(1, 0),
            Object::Dict(dict(vec![
                (b"Type", Object::Name(Name::from(b"Catalog"))),
                (b"Pages", reference(2)),
            ])),
        );
        let outline = read_outline(&graph);
        assert!(outline.items.is_empty());
        assert_eq!(outline.diagnostics.items, 0);
        assert!(outline.diagnostics.is_faithful());
    }

    /// Would catch: `/Count`'s magnitude being mistaken for a child
    /// count, and a positive/negative sign being read backwards. The
    /// table pins BOTH mistakes at once — a reader that returns
    /// `count.abs()` children fails row 1, and one that inverts the sign
    /// fails every row.
    #[test]
    fn count_sign_alone_decides_open_state() {
        // (declared /Count, expected `open`)
        let cases: &[(Option<i64>, bool)] = &[
            (Some(9), true),   // magnitude lies; sign says open
            (Some(1), true),   // the ordinary open case
            (Some(-1), false), // the ordinary closed case
            (Some(-7), false), // magnitude lies; sign says closed
            (Some(0), false),  // zero is not positive => closed
            (None, false),     // absent => defaulted closed
        ];
        for &(count, expected_open) in cases {
            let mut item = vec![
                (b"Title".as_slice(), Object::String(b"Parent".to_vec())),
                (b"First".as_slice(), reference(12)),
                (b"Last".as_slice(), reference(12)),
            ];
            if let Some(value) = count {
                item.push((b"Count".as_slice(), Object::Integer(value)));
            }
            let graph = graph_with(vec![
                (10, outline_root(11)),
                (11, Object::Dict(dict(item))),
                (
                    12,
                    Object::Dict(dict(vec![(
                        b"Title".as_slice(),
                        Object::String(b"Child".to_vec()),
                    )])),
                ),
            ]);
            let outline = read_outline(&graph);
            let parent = &outline.items[0];
            assert_eq!(parent.open, expected_open, "for /Count {count:?}");
            // The real child count comes from the traversal, never from
            // the declared magnitude.
            assert_eq!(parent.children.len(), 1, "for /Count {count:?}");
            assert_eq!(parent.declared_count, count);
        }
        // Only the absent case counts as a defaulted open state.
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Parent".to_vec())),
                    (b"First", reference(12)),
                ])),
            ),
            (12, Object::Dict(dict(vec![]))),
        ]);
        assert_eq!(read_outline(&graph).diagnostics.open_state_defaulted, 1);
    }

    /// Would catch: a leaf with no `/Count` being reported as a
    /// defaulted open state, which would make
    /// `OutlineDiagnostics::is_faithful` false for almost every real
    /// document and train callers to ignore it.
    #[test]
    fn a_childless_item_without_a_count_is_not_a_defect() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Leaf".to_vec())),
                    (
                        b"Dest",
                        Object::Array(vec![reference(3), Object::Name(Name::from(b"Fit"))]),
                    ),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(outline.diagnostics.open_state_defaulted, 0);
        assert!(outline.diagnostics.is_faithful());
    }

    /// Would catch: the sibling cycle guard being absent — this test
    /// does not fail, it **hangs**, which is exactly the failure mode a
    /// reader must not have. Also catches a guard that silently breaks
    /// the loop without recording it.
    #[test]
    fn a_next_cycle_terminates_and_is_reported() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Ping".to_vec())),
                    (b"Next", reference(12)),
                ])),
            ),
            (
                12,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Pong".to_vec())),
                    (b"Next", reference(11)),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(outline.items.len(), 2);
        assert_eq!(outline.diagnostics.cycles_broken, 1);
        assert!(!outline.diagnostics.is_faithful());
    }

    /// Would catch: a `/First` pointing at its own item recursing until
    /// the stack overflows. The depth guard alone would *bound* this at
    /// 32 frames; only the visited set stops it at one.
    #[test]
    fn a_self_parenting_item_terminates_at_one_level() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Ouroboros".to_vec())),
                    (b"First", reference(11)),
                    (b"Count", Object::Integer(1)),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(outline.items.len(), 1);
        assert!(outline.items[0].children.is_empty());
        assert_eq!(outline.diagnostics.cycles_broken, 1);
    }

    /// Would catch: the depth cap silently dropping a subtree without
    /// saying so, or the cap being applied one level early/late.
    #[test]
    fn nesting_past_the_cap_is_truncated_and_reported() {
        // A chain of MAX_OUTLINE_DEPTH + 5 nested items, objects 11..
        let mut extra = vec![(10u32, outline_root(11))];
        let levels = MAX_OUTLINE_DEPTH + 5;
        for depth in 0..levels {
            let num = 11 + u32::try_from(depth).unwrap();
            let mut entries = vec![(
                b"Title".as_slice(),
                Object::String(format!("L{depth}").into_bytes()),
            )];
            if depth + 1 < levels {
                entries.push((b"First".as_slice(), reference(num + 1)));
                entries.push((b"Count".as_slice(), Object::Integer(1)));
            }
            extra.push((num, Object::Dict(dict(entries))));
        }
        let outline = read_outline(&graph_with(extra));

        // Walk down and confirm exactly MAX_OUTLINE_DEPTH levels exist.
        let mut node = &outline.items[0];
        let mut seen = 1usize;
        while let Some(child) = node.children.first() {
            node = child;
            seen += 1;
        }
        assert_eq!(seen, MAX_OUTLINE_DEPTH);
        assert_eq!(node.level, MAX_OUTLINE_DEPTH - 1);
        assert_eq!(outline.diagnostics.depth_truncations, 1);
        assert_eq!(outline.diagnostics.max_depth, MAX_OUTLINE_DEPTH - 1);
        assert!(!outline.diagnostics.is_faithful());
    }

    /// Would catch: [`Outline::visible_item_count`] counting a closed
    /// item's descendants (it must not) or skipping the closed item
    /// itself (it must not).
    ///
    /// The two errors move the total in opposite directions and would
    /// cancel out on a tree with one closed leaf-parent, so the table
    /// varies the shape until they cannot.
    #[test]
    fn visible_item_count_stops_at_a_closed_node_but_counts_it() {
        // (parent open?, grandchild present?, expected visible total)
        //
        // Shape: root -> Parent -> Child -> [Grandchild]
        let cases: &[(bool, bool, usize)] = &[
            (true, false, 2),  // Parent + Child
            (false, false, 1), // Parent only; Child hidden
            (true, true, 3),   // Parent + Child + Grandchild (Child open)
            (false, true, 1),  // Parent only; a whole subtree hidden
        ];
        for &(open, grandchild, expected) in cases {
            let mut child = vec![(b"Title".as_slice(), Object::String(b"Child".to_vec()))];
            if grandchild {
                child.push((b"First".as_slice(), reference(13)));
                child.push((b"Count".as_slice(), Object::Integer(1)));
            }
            let outline = read_outline(&graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Parent".to_vec())),
                        (b"First", reference(12)),
                        (b"Count", Object::Integer(if open { 1 } else { -1 })),
                    ])),
                ),
                (12, Object::Dict(dict(child))),
                (
                    13,
                    Object::Dict(dict(vec![(
                        b"Title".as_slice(),
                        Object::String(b"Grandchild".to_vec()),
                    )])),
                ),
            ]));
            assert_eq!(
                outline.visible_item_count(),
                expected,
                "parent open={open}, grandchild={grandchild}"
            );
        }
    }

    /// Would catch: the `/Count` magnitude cross-check comparing against
    /// the wrong quantity — immediate children instead of *visible
    /// descendants*, or including the item itself.
    ///
    /// The tree here has a parent with one child that itself has one
    /// child. Open throughout, the parent's true magnitude is **2**;
    /// a reader comparing against immediate children expects 1 and
    /// reports a false disagreement.
    #[test]
    fn the_count_cross_check_compares_visible_descendants() {
        // (parent's declared /Count, expected disagreement)
        let cases: &[(i64, bool)] = &[(2, false), (1, true), (3, true), (-2, false)];
        for &(declared, disagrees) in cases {
            let outline = read_outline(&graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Parent".to_vec())),
                        (b"First", reference(12)),
                        (b"Count", Object::Integer(declared)),
                    ])),
                ),
                (
                    12,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Child".to_vec())),
                        (b"First", reference(13)),
                        (b"Count", Object::Integer(1)),
                    ])),
                ),
                (
                    13,
                    Object::Dict(dict(vec![(
                        b"Title".as_slice(),
                        Object::String(b"Grandchild".to_vec()),
                    )])),
                ),
            ]));
            assert_eq!(
                outline.diagnostics.count_disagreements,
                usize::from(disagrees),
                "for /Count {declared}"
            );
            // A CLOSED parent (-2) still declares the same magnitude:
            // the count is what WOULD be visible if it were reopened.
            assert_eq!(outline.items[0].open, declared > 0);
        }
    }

    /// Would catch: the cross-check firing on a tree the reader itself
    /// truncated, which would report pdfcer's own guard rails as document
    /// corruption — noise exactly when the operator needs signal.
    #[test]
    fn the_count_cross_check_is_suppressed_on_a_truncated_tree() {
        // A sibling cycle: the tree is short by construction, and the
        // parent's /Count of 5 would "disagree" for that reason alone.
        let outline = read_outline(&graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Parent".to_vec())),
                    (b"First", reference(12)),
                    (b"Count", Object::Integer(5)),
                ])),
            ),
            (
                12,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Loop".to_vec())),
                    (b"Next", reference(12)),
                ])),
            ),
        ]));
        assert_eq!(outline.diagnostics.cycles_broken, 1);
        assert_eq!(
            outline.diagnostics.count_disagreements, 0,
            "a truncated traversal cannot honestly disagree with a count"
        );
        assert!(!outline.diagnostics.root_count_disagreement);
        // But the tree is still reported as unfaithful, via the cycle.
        assert!(!outline.diagnostics.is_faithful());
    }

    /// Would catch: a sixth [`Destination`] variant shipping without the
    /// consuming shells being told.
    ///
    /// # This test asserts NOTHING about correctness, deliberately
    ///
    /// It is a **tripwire**, not a check. The count it pins carries no
    /// meaning; changing it is not a failure and the fix is one line. What
    /// it buys is that the line gets edited by somebody who has just read
    /// why it exists.
    ///
    /// The problem it guards is invisible from inside this workspace.
    /// [`Destination`] is `#[non_exhaustive]`, so a downstream `match`
    /// carries a catch-all, and a new variant lands there **without
    /// breaking that consumer's build** — it silently inherits a sentence
    /// written about something else. `pdfcer-gui`'s catch-all currently
    /// reads *"this link has no destination at all"*, which would be an
    /// actively false statement about, say, an embedded-file target.
    ///
    /// No compiler warning, no gate and no test in this repository can see
    /// that. The only mechanism available is to make the *addition* stop
    /// and say something, which is what this does.
    #[test]
    fn variant_count_is_pinned_so_a_new_one_cannot_ship_unannounced() {
        // Exhaustive on purpose -- no `_` arm. Adding a variant makes this
        // match fail to compile, which is the loudest half of the tripwire;
        // the count below is the half that carries the instruction.
        let probe = Destination::Named { name: Vec::new() };
        let count = match probe {
            Destination::Page { .. } => 1,
            Destination::UnmappedPage { .. } => 2,
            Destination::Named { .. } => 3,
            Destination::Remote { .. } => 4,
            Destination::NonNavigation { .. } => 5,
        };
        assert_eq!(
            count, 3,
            "this arm's own number, so the match above cannot be reduced to a stub"
        );
        assert_eq!(
            DESTINATION_VARIANTS, 5,
            "A Destination variant was added or removed.\n\
             \n\
             Update this number -- and then ANNOUNCE IT on the feature-request\n\
             channel at D:\\Dev\\FeatureRequests\\pdfce_FeatureRequests\\.\n\
             \n\
             Destination is #[non_exhaustive], so every downstream match has a\n\
             catch-all. A new variant does NOT break their build -- it lands in\n\
             that catch-all and inherits a sentence written about something\n\
             else. pdfcer-gui's currently reads \"this link has no destination at\n\
             all\". Nothing in this repository can observe that, which is why\n\
             this tripwire exists."
        );
    }

    /// Would catch: a name-tree value that wraps a **go-to action**
    /// rather than a `/D` array (§12.3.2.3 NOTE 2) being treated as
    /// unresolvable, which would silently break a whole class of
    /// producer's bookmarks.
    #[test]
    fn a_named_destination_may_wrap_a_goto_action() {
        let mut graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Wrapped".to_vec())),
                    (b"Dest", Object::String(b"via-action".to_vec())),
                ])),
            ),
            (
                20,
                Object::Dict(dict(vec![(
                    b"Names",
                    Object::Array(vec![
                        Object::String(b"via-action".to_vec()),
                        Object::Dict(dict(vec![(
                            b"A",
                            Object::Dict(dict(vec![
                                (b"S", Object::Name(Name::from(b"GoTo"))),
                                (
                                    b"D",
                                    Object::Array(vec![
                                        reference(4),
                                        Object::Name(Name::from(b"FitB")),
                                    ]),
                                ),
                            ])),
                        )])),
                    ]),
                )])),
            ),
        ]);
        graph.objects.insert(
            ObjId::new(1, 0),
            Object::Dict(dict(vec![
                (b"Type", Object::Name(Name::from(b"Catalog"))),
                (b"Pages", reference(2)),
                (b"Outlines", reference(10)),
                (
                    b"Names",
                    Object::Dict(dict(vec![(b"Dests", reference(20))])),
                ),
            ])),
        );
        let outline = read_outline(&graph);
        assert_eq!(
            outline.items[0].destination,
            Some(Destination::Page {
                page_index: 1,
                view: DestView::FitB,
            })
        );
    }

    /// Would catch: a destination name resolving across §12.3.2.3's two
    /// namespaces without the leniency being disclosed — spec ambiguity
    /// `DEST-A1`.
    ///
    /// The reference's *type* is the only discriminator the spec gives:
    /// a string should mean the name tree. Here a string finds a key the
    /// legacy dictionary defines. pdfcer resolves it (so the file works)
    /// and says it did (so the operator knows a stricter reader may not).
    #[test]
    fn a_cross_namespace_name_resolves_and_is_disclosed() {
        // (how /Dest spells the key, expected cross-namespace count)
        let cases: &[(Object, usize)] = &[
            // A NAME finding a legacy-dictionary key: as the type says.
            (Object::Name(Name::from(b"intro")), 0),
            // A STRING finding that same legacy-dictionary key: crossed.
            (Object::String(b"intro".to_vec()), 1),
        ];
        for (dest, expected) in cases {
            let mut graph = graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Intro".to_vec())),
                        (b"Dest", dest.clone()),
                    ])),
                ),
                (
                    20,
                    Object::Dict(dict(vec![(
                        b"intro",
                        Object::Array(vec![reference(3), Object::Name(Name::from(b"Fit"))]),
                    )])),
                ),
            ]);
            graph.objects.insert(
                ObjId::new(1, 0),
                Object::Dict(dict(vec![
                    (b"Type", Object::Name(Name::from(b"Catalog"))),
                    (b"Pages", reference(2)),
                    (b"Outlines", reference(10)),
                    (b"Dests", reference(20)),
                ])),
            );
            let outline = read_outline(&graph);
            // Either way the bookmark WORKS.
            assert_eq!(outline.items[0].page_index(), Some(0), "for {dest:?}");
            assert_eq!(
                outline.diagnostics.cross_namespace_resolutions, *expected,
                "for {dest:?}"
            );
        }
    }

    /// Would catch: `RemoteTarget::page_index` clamping a negative page
    /// number to zero, which would turn a corrupt remote bookmark into
    /// one that convincingly opens the wrong file's first page.
    #[test]
    fn a_remote_page_number_is_zero_based_and_rejects_negatives() {
        let cases: &[(RemoteTarget, Option<usize>)] = &[
            (RemoteTarget::PageNumber(0), Some(0)),
            (RemoteTarget::PageNumber(7), Some(7)),
            (RemoteTarget::PageNumber(-1), None),
            (RemoteTarget::Named(b"x".to_vec()), None),
            (RemoteTarget::Unknown, None),
        ];
        for (target, expected) in cases {
            assert_eq!(target.page_index(), *expected, "for {target:?}");
        }
    }

    /// Would catch: an explicit destination's page reference not being
    /// mapped to a 0-based index, or being mapped to the object NUMBER
    /// (3 and 4 here) instead of the index (0 and 1) — a confusion the
    /// fixture's object numbering is chosen to expose.
    #[test]
    fn explicit_destinations_map_to_zero_based_page_indices() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"First page".to_vec())),
                    (
                        b"Dest",
                        Object::Array(vec![reference(3), Object::Name(Name::from(b"Fit"))]),
                    ),
                    (b"Next", reference(12)),
                ])),
            ),
            (
                12,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Second page".to_vec())),
                    (
                        b"Dest",
                        Object::Array(vec![reference(4), Object::Name(Name::from(b"Fit"))]),
                    ),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(outline.items[0].page_index(), Some(0));
        assert_eq!(outline.items[1].page_index(), Some(1));
        assert!(outline.diagnostics.is_faithful());
    }

    /// Would catch: a bookmark whose destination names a missing or
    /// non-page object being silently dropped from the tree, or being
    /// reported as pointing at page 0. Brief requirement (1).
    #[test]
    fn a_destination_naming_no_page_survives_as_unmapped() {
        // (destination array, expected page object recorded)
        let cases: Vec<(Vec<Object>, Option<ObjId>)> = vec![
            // Object 99 does not exist at all.
            (
                vec![reference(99), Object::Name(Name::from(b"Fit"))],
                Some(ObjId::new(99, 0)),
            ),
            // Object 1 exists but is the catalog, not a page.
            (
                vec![reference(1), Object::Name(Name::from(b"Fit"))],
                Some(ObjId::new(1, 0)),
            ),
            // Element 0 is not a reference at all (§12.3.2.2 violation).
            (
                vec![Object::Integer(0), Object::Name(Name::from(b"Fit"))],
                None,
            ),
            // An empty array: no page, and no fit style either.
            (vec![], None),
        ];
        for (array, expected_page) in cases {
            let graph = graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Broken".to_vec())),
                        (b"Dest", Object::Array(array.clone())),
                    ])),
                ),
            ]);
            let outline = read_outline(&graph);
            // The bookmark is still there.
            assert_eq!(outline.items.len(), 1, "for {array:?}");
            assert_eq!(outline.items[0].title, "Broken");
            match &outline.items[0].destination {
                Some(Destination::UnmappedPage { page, .. }) => {
                    assert_eq!(*page, expected_page, "for {array:?}");
                }
                other => panic!("expected UnmappedPage for {array:?}, got {other:?}"),
            }
            assert_eq!(outline.diagnostics.unmapped_pages, 1);
        }
    }

    /// Would catch: a named destination that neither namespace defines
    /// being discarded instead of preserved. Brief requirement (2).
    #[test]
    fn an_unresolvable_name_is_kept_not_dropped() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Ghost".to_vec())),
                    (b"Dest", Object::String(b"nowhere".to_vec())),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(
            outline.items[0].destination,
            Some(Destination::Named {
                name: b"nowhere".to_vec()
            })
        );
        assert_eq!(outline.diagnostics.unresolved_names, 1);
        assert_eq!(
            outline.items[0].destination.as_ref().unwrap().name_lossy(),
            Some("nowhere".to_string())
        );
    }

    /// Would catch: a two-name destination cycle looping, or exhausting
    /// the hop budget instead of terminating at the repeat.
    #[test]
    fn a_named_destination_cycle_terminates() {
        let mut graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Loop".to_vec())),
                    (b"Dest", Object::String(b"a".to_vec())),
                ])),
            ),
            (
                20,
                Object::Dict(dict(vec![
                    (b"a", Object::String(b"b".to_vec())),
                    (b"b", Object::String(b"a".to_vec())),
                ])),
            ),
        ]);
        graph.objects.insert(
            ObjId::new(1, 0),
            Object::Dict(dict(vec![
                (b"Type", Object::Name(Name::from(b"Catalog"))),
                (b"Pages", reference(2)),
                (b"Outlines", reference(10)),
                (b"Dests", reference(20)),
            ])),
        );
        let outline = read_outline(&graph);
        // Terminates at the repeat, reporting the LAST name tried.
        assert!(matches!(
            outline.items[0].destination,
            Some(Destination::Named { .. })
        ));
        assert_eq!(outline.diagnostics.named_destinations_defined, 2);
    }

    /// Would catch: `/GoToR`'s `/D` being resolved against THIS
    /// document's name table — the silent-wrongness case where a remote
    /// bookmark navigates the wrong file convincingly.
    #[test]
    fn a_remote_destination_never_resolves_against_this_documents_names() {
        let mut graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Elsewhere".to_vec())),
                    (
                        b"A",
                        Object::Dict(dict(vec![
                            (b"S", Object::Name(Name::from(b"GoToR"))),
                            (b"F", Object::String(b"other.pdf".to_vec())),
                            // A name this document DOES define.
                            (b"D", Object::String(b"shared".to_vec())),
                            (b"NewWindow", Object::Boolean(true)),
                        ])),
                    ),
                ])),
            ),
            (
                20,
                Object::Dict(dict(vec![(
                    b"shared",
                    Object::Array(vec![reference(4), Object::Name(Name::from(b"Fit"))]),
                )])),
            ),
        ]);
        graph.objects.insert(
            ObjId::new(1, 0),
            Object::Dict(dict(vec![
                (b"Type", Object::Name(Name::from(b"Catalog"))),
                (b"Pages", reference(2)),
                (b"Outlines", reference(10)),
                (b"Dests", reference(20)),
            ])),
        );
        let outline = read_outline(&graph);
        match &outline.items[0].destination {
            Some(Destination::Remote {
                file,
                target,
                new_window,
                ..
            }) => {
                assert_eq!(file.as_deref(), Some(b"other.pdf".as_slice()));
                assert_eq!(*target, RemoteTarget::Named(b"shared".to_vec()));
                assert_eq!(*new_window, Some(true));
            }
            other => panic!("expected Remote, got {other:?}"),
        }
        // And crucially: NOT resolved to this document's page 1.
        assert_eq!(outline.items[0].page_index(), None);
    }

    /// Would catch: a non-navigation action being reported as a broken
    /// bookmark (destination `None`) rather than as a disclosed action,
    /// or — far worse — being treated as a navigation.
    #[test]
    fn non_navigation_actions_are_named_not_executed() {
        for subtype in [b"URI".as_slice(), b"JavaScript", b"Launch", b"Named"] {
            let graph = graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Action".to_vec())),
                        (
                            b"A",
                            Object::Dict(dict(vec![(b"S", Object::Name(Name::from(subtype)))])),
                        ),
                    ])),
                ),
            ]);
            let outline = read_outline(&graph);
            assert_eq!(
                outline.items[0].destination,
                Some(Destination::NonNavigation {
                    action: Some(Name::from(subtype)),
                    file: None,
                }),
                "for /S /{}",
                String::from_utf8_lossy(subtype)
            );
            assert_eq!(outline.items[0].page_index(), None);
        }
    }

    /// Would catch: the `/Dest`-over-`/A` precedence drifting away from
    /// `pageops::references::resolve_target`, which would let the
    /// bookmarks panel and the page-delete census disagree about where
    /// one bookmark points.
    #[test]
    fn dest_wins_over_a_and_the_conflict_is_reported() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Contested".to_vec())),
                    // /Dest -> page index 0
                    (
                        b"Dest",
                        Object::Array(vec![reference(3), Object::Name(Name::from(b"Fit"))]),
                    ),
                    // /A -> page index 1
                    (
                        b"A",
                        Object::Dict(dict(vec![
                            (b"S", Object::Name(Name::from(b"GoTo"))),
                            (
                                b"D",
                                Object::Array(vec![reference(4), Object::Name(Name::from(b"Fit"))]),
                            ),
                        ])),
                    ),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(outline.items[0].page_index(), Some(0));
        assert_eq!(outline.diagnostics.dest_and_action_both_present, 1);
    }

    /// Would catch: destination view parameters being read at the wrong
    /// array offsets — the classic off-by-one where `/FitH`'s `top` is
    /// taken from the fit-name slot — and `/XYZ`'s `null` being turned
    /// into `0.0` instead of "retain".
    #[test]
    fn view_parameters_are_read_positionally() {
        let name = |bytes: &[u8]| Object::Name(Name::from(bytes));
        let num = |value: f64| Object::Real(value);
        let cases: Vec<(Vec<Object>, DestView)> = vec![
            (vec![reference(3), name(b"Fit")], DestView::Fit),
            (vec![reference(3), name(b"FitB")], DestView::FitB),
            (
                vec![reference(3), name(b"FitH"), num(700.0)],
                DestView::FitH { top: Some(700.0) },
            ),
            (
                vec![reference(3), name(b"FitV"), num(40.0)],
                DestView::FitV { left: Some(40.0) },
            ),
            (
                vec![reference(3), name(b"FitBH"), num(12.0)],
                DestView::FitBH { top: Some(12.0) },
            ),
            (
                vec![reference(3), name(b"FitBV"), num(13.0)],
                DestView::FitBV { left: Some(13.0) },
            ),
            (
                vec![
                    reference(3),
                    name(b"XYZ"),
                    num(72.0),
                    num(720.0),
                    Object::Null,
                ],
                DestView::Xyz {
                    left: Some(72.0),
                    top: Some(720.0),
                    zoom: None,
                },
            ),
            (
                vec![
                    reference(3),
                    name(b"FitR"),
                    num(10.0),
                    num(20.0),
                    num(300.0),
                    num(400.0),
                ],
                DestView::FitR {
                    left: Some(10.0),
                    bottom: Some(20.0),
                    right: Some(300.0),
                    top: Some(400.0),
                },
            ),
            (
                vec![reference(3), name(b"FitSideways")],
                DestView::Unknown {
                    fit: Name::from(b"FitSideways"),
                },
            ),
            (vec![reference(3)], DestView::Absent),
        ];
        for (array, expected) in cases {
            let graph = graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"V".to_vec())),
                        (b"Dest", Object::Array(array.clone())),
                    ])),
                ),
            ]);
            let outline = read_outline(&graph);
            let view = match &outline.items[0].destination {
                Some(Destination::Page { view, .. }) => view.clone(),
                Some(Destination::UnmappedPage { view, .. }) => view.clone(),
                other => panic!("expected a page destination for {array:?}, got {other:?}"),
            };
            assert_eq!(view, expected, "for {array:?}");
        }
    }

    /// Would catch: `DestView::rect` inventing a default for a `/FitR`
    /// whose array was short, which would scroll the viewer to a
    /// plausible but wrong rectangle.
    #[test]
    fn a_short_fitr_yields_no_rectangle_and_is_reported_malformed() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Short".to_vec())),
                    (
                        b"Dest",
                        Object::Array(vec![
                            reference(3),
                            Object::Name(Name::from(b"FitR")),
                            Object::Real(10.0),
                            Object::Real(20.0),
                        ]),
                    ),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        let Some(Destination::Page { view, .. }) = &outline.items[0].destination else {
            panic!("expected a resolved page destination");
        };
        assert_eq!(view.rect(), None);
        assert_eq!(outline.diagnostics.malformed_views, 1);
    }

    /// Would catch: `/Title` being taken as raw bytes rather than a
    /// §7.9.2 text string — which shows up as mojibake for UTF-16BE
    /// titles and as the wrong character for PDFDocEncoding's
    /// non-Latin-1 codes — and an undecodable byte being hidden.
    #[test]
    fn titles_decode_as_text_strings_and_disclose_inexactness() {
        // (raw /Title bytes, expected text, expected `exact`)
        let cases: &[(&[u8], &str, bool)] = &[
            (b"Plain", "Plain", true),
            // UTF-16BE, discriminated by the FE FF BOM and nothing else.
            (b"\xfe\xff\x00H\x00i", "Hi", true),
            // 0xA0 is EURO in PDFDocEncoding (Annex D.3), NOT a no-break
            // space — a Latin-1 reader gets this wrong and looks fine.
            (b"\xa05", "\u{20AC}5", true),
            // 0xAD is an UNDEFINED PDFDocEncoding code.
            (b"bad\xadbyte", "bad\u{FFFD}byte", false),
        ];
        for &(raw, expected, exact) in cases {
            let graph = graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![(b"Title", Object::String(raw.to_vec()))])),
                ),
            ]);
            let outline = read_outline(&graph);
            assert_eq!(outline.items[0].title, expected, "for {raw:?}");
            assert_eq!(outline.items[0].title_exact, exact, "for {raw:?}");
        }
    }

    /// Would catch: `/F`'s bit POSITIONS (numbered from 1 in Table 153)
    /// being confused with bit VALUES, which would report italic for a
    /// bold-only bookmark.
    #[test]
    fn style_flags_map_to_italic_and_bold() {
        // (/F value, italic, bold)
        let cases: &[(i64, bool, bool)] = &[
            (0, false, false),
            (1, true, false),
            (2, false, true),
            (3, true, true),
            // An unknown high bit must not disturb the two defined ones.
            (0b1001, true, false),
        ];
        for &(flags, italic, bold) in cases {
            let graph = graph_with(vec![
                (10, outline_root(11)),
                (
                    11,
                    Object::Dict(dict(vec![
                        (b"Title", Object::String(b"Styled".to_vec())),
                        (b"F", Object::Integer(flags)),
                        (
                            b"C",
                            Object::Array(vec![
                                Object::Real(1.0),
                                Object::Real(0.5),
                                Object::Integer(0),
                            ]),
                        ),
                    ])),
                ),
            ]);
            let outline = read_outline(&graph);
            assert_eq!(outline.items[0].is_italic(), italic, "for /F {flags}");
            assert_eq!(outline.items[0].is_bold(), bold, "for /F {flags}");
            // An integer component widens to f64 (§7.3.3 NOTE 2).
            assert_eq!(outline.items[0].color, Some([1.0, 0.5, 0.0]));
        }
    }

    /// Would catch: `flatten` visiting the tree in the wrong order, or
    /// `level` not matching the depth the tree actually places an item
    /// at — the two things a flat, indented bookmark list depends on.
    #[test]
    fn flatten_walks_in_document_order_with_correct_levels() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"A".to_vec())),
                    (b"First", reference(12)),
                    (b"Count", Object::Integer(2)),
                    (b"Next", reference(14)),
                ])),
            ),
            (
                12,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"A.1".to_vec())),
                    (b"Next", reference(13)),
                ])),
            ),
            (
                13,
                Object::Dict(dict(vec![(b"Title", Object::String(b"A.2".to_vec()))])),
            ),
            (
                14,
                Object::Dict(dict(vec![(b"Title", Object::String(b"B".to_vec()))])),
            ),
        ]);
        let outline = read_outline(&graph);
        let flat = outline.flatten();
        let seen: Vec<(&str, usize)> = flat
            .iter()
            .map(|item| (item.title.as_str(), item.level))
            .collect();
        assert_eq!(
            seen,
            vec![("A", 0), ("A.1", 1), ("A.2", 1), ("B", 0)],
            "document order, with children between their parent and its next sibling"
        );
        assert_eq!(outline.diagnostics.items, 4);
        assert_eq!(outline.diagnostics.max_depth, 1);
    }

    /// Would catch: an outline chain that runs through a dangling
    /// reference aborting the whole read, or silently ending without
    /// distinguishing itself from a chain that genuinely finished.
    #[test]
    fn a_dangling_link_truncates_the_chain_and_is_reported() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![
                    (b"Title", Object::String(b"Real".to_vec())),
                    // Object 77 is never defined.
                    (b"Next", reference(77)),
                ])),
            ),
        ]);
        let outline = read_outline(&graph);
        assert_eq!(outline.items.len(), 1);
        assert_eq!(outline.diagnostics.unreadable_items, 1);
        assert!(!outline.diagnostics.is_faithful());
    }

    /// Would catch: an `/Outlines` that is not a dictionary (a stray
    /// array, a number) producing anything other than an empty tree.
    #[test]
    fn a_non_dictionary_outlines_entry_reads_as_empty() {
        let graph = graph_with(vec![(10, Object::Integer(5))]);
        let outline = read_outline(&graph);
        assert!(outline.items.is_empty());
    }

    /// Would catch: `parse_outline` diverging from `read_outline`'s
    /// tree, which would let a caller that used the convenience get a
    /// different answer from one that read the diagnostics.
    #[test]
    fn parse_outline_returns_read_outlines_items() {
        let graph = graph_with(vec![
            (10, outline_root(11)),
            (
                11,
                Object::Dict(dict(vec![(b"Title", Object::String(b"Only".to_vec()))])),
            ),
        ]);
        assert_eq!(parse_outline(&graph), read_outline(&graph).items);
    }
}
