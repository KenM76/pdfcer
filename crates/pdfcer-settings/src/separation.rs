//! The preseparated-page-set policy (ISO 32000-1 §14.11.4). `pdfcer-core`'s
//! `pageops::separation` applies it and re-exports it there.

/// What pdfcer does when a structural page operation would split a
/// preseparated page set (§14.11.4).
///
/// `pdfcer_core::pageops::separation`'s module docs say why [`Self::Repair`]
/// is the default and why this is a product policy rather than a spec
/// ambiguity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SeparationPolicy {
    /// Rewrite each surviving member's `/Pages` array to the surviving
    /// subset, preserving Table 364's identical-arrays invariant and
    /// keeping `/DeviceColorant`.
    #[default]
    Repair,
    /// Remove `/SeparationInfo` from surviving members entirely; they
    /// become ordinary pages with no record of which plate they were.
    Discard,
    /// Decline the operation rather than change the set.
    Refuse,
}
