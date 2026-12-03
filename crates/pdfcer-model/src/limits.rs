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
