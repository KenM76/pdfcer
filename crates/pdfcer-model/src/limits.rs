//! Untrusted-input ceilings shared by more than one feature crate
//! (pdfcer policy, `ARCHITECTURE.md` §10). Each is re-exported at the
//! pdfcer-core path that first defined it.

/// Maximum annotations modelled from one page's `/Annots` array
/// (pdfcer policy, ARCHITECTURE.md §10.1 adversarial-input posture).
///
/// **No spec limit exists to inherit.** Annex C (informative) lists no
/// annotation-count bound, and PDF/A §6.1.12 positively forbids a reader
/// from imposing Annex C's implementation limits — so this is pure pdfcer
/// policy and must clear any conformant corpus. It bounds only the linear
/// allocation a hostile `/Annots` array (millions of tiny dictionaries)
/// could pin; a page carrying more than this many real annotations is
/// beyond any measured document. Chosen far above the corpus maximum
/// (see `tools/annot-corpus-check.py`) so the veraPDF §6.1.12
/// implementation-limits suite reports comfortable headroom, in the same
/// spirit as [`crate::page_tree::MAX_PAGES`].
pub const MAX_ANNOTS_PER_PAGE: usize = 1_000_000;

/// Maximum name-tree nodes walked while flattening `/Names → /Dests`
/// (pdfcer policy, `ARCHITECTURE.md` §10 — untrusted input, unbounded in
/// the spec).
pub const MAX_NAME_TREE_NODES: usize = 100_000;

/// Maximum name-tree depth (pdfcer policy). §7.9.6 balances these trees;
/// anything this deep is damage or hostility.
pub const MAX_NAME_TREE_DEPTH: usize = 64;

/// Maximum objects a reachability walk will visit (pdfcer policy,
/// `ARCHITECTURE.md` §10). Bounds the delete-time garbage sweep on a
/// hostile object graph.
pub const MAX_REACHABLE_OBJECTS: usize = 5_000_000;

/// Maximum nesting depth followed while transforming one object's value
/// tree (pdfcer policy, `ARCHITECTURE.md` §10).
///
/// Deep enough for any real resource dictionary; shallow enough that the
/// recursion cannot exhaust the stack on a hostile file. Exceeding it
/// degrades that sub-value to `null` and counts it, rather than
/// truncating the copy silently.
pub const MAX_COPY_DEPTH: usize = 64;

/// How many bytes of a `/Metadata` packet are scanned for a PDF/A or PDF/X
/// claim.
///
/// The identifier lives in the packet's header region — `pdfaid:part` is
/// emitted inside the first `rdf:Description` by every producer that emits
/// it at all — so a bounded scan finds it. The bound exists because
/// `/Metadata` is attacker-influenced bytes and `ARCHITECTURE.md` §10.1
/// requires a ceiling on anything that consumes them.
pub const MAX_METADATA_SCAN_BYTES: usize = 512 * 1024;
