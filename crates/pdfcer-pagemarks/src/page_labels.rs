//! Page labels (ISO 32000-1 §12.4.2, Table 159; number trees §7.9.7,
//! Table 37): what each page displays, the ranges a document stores, and
//! the range arithmetic that keeps labels in step through page edits.
//!
//! Read with [`page_labels`] and [`label_ranges`]; set with
//! `pdfcer_core::edit::EditSession::set_page_labels`.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashSet;
use std::num::NonZeroU32;

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::limits::{MAX_NAME_TREE_DEPTH, MAX_NAME_TREE_NODES};
use pdfcer_model::object::{Dict, Name, Object};

/// One label range: the page index it starts at and its label dictionary
/// (Table 159), every value direct.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub type Range = (usize, Dict);

/// The ranges of the `/PageLabels` tree `tree`, sorted by start index, the
/// first entry for a repeated index kept. Walks `/Kids` with the name-tree
/// depth and node ceilings and a cycle guard; an entry whose key is not a
/// non-negative integer or whose value is not a dictionary is skipped.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn ranges<G: ObjectGraph + ?Sized>(graph: &G, tree: &Object) -> Vec<Range> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut nodes = 0usize;
    walk(graph, tree, 0, &mut seen, &mut nodes, &mut out);
    out.sort_by_key(|r| r.0);
    out.dedup_by_key(|r| r.0);
    out
}

fn walk<G: ObjectGraph + ?Sized>(
    graph: &G,
    node: &Object,
    depth: usize,
    seen: &mut HashSet<pdfcer_model::object::ObjId>,
    nodes: &mut usize,
    out: &mut Vec<Range>,
) {
    if depth > MAX_NAME_TREE_DEPTH || *nodes >= MAX_NAME_TREE_NODES {
        return;
    }
    if let Object::Reference(id) = node
        && !seen.insert(*id)
    {
        return;
    }
    *nodes += 1;
    let Some(dict) = graph.resolve(node).as_dict() else {
        return;
    };
    if let Some(nums) = dict
        .get(b"Nums")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
    {
        for [key, value] in nums.as_chunks::<2>().0 {
            let Some(start) = graph
                .resolve(key)
                .as_int()
                .and_then(|k| usize::try_from(k).ok())
            else {
                continue;
            };
            let Some(label) = graph.resolve(value).as_dict() else {
                continue;
            };
            out.push((start, direct_label(graph, label)));
        }
    }
    if let Some(kids) = dict
        .get(b"Kids")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_array)
    {
        for kid in kids {
            walk(graph, kid, depth + 1, seen, nodes, out);
        }
    }
}

/// The Table 159 entries of `label`, resolved to direct scalars so the
/// dictionary can be written into another document without its objects.
fn direct_label<G: ObjectGraph + ?Sized>(graph: &G, label: &Dict) -> Dict {
    let mut out = Dict::new();
    for key in [&b"Type"[..], b"S", b"P", b"St"] {
        let Some(value) = label.get(key).map(|o| graph.resolve(o)) else {
            continue;
        };
        if matches!(
            value,
            Object::Name(_) | Object::String(_) | Object::Integer(_)
        ) {
            out.insert(Name::from(key), value.clone());
        }
    }
    out
}

/// The label range a document with no `/PageLabels` tree is displayed
/// with: decimal numbers from 1. §12.4.2 states no reader rule for pages no
/// range covers (it only requires a writer to key index 0); decimal from 1
/// is universal viewer practice, and `<< /S /D >>` reproduces it exactly
/// because `/St` defaults to 1.
fn decimal_from_one() -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"S"), Object::Name(Name::from(b"D")));
    d
}

/// `ranges` as a document of `count` pages displays them: a missing tree,
/// or one whose first range starts past index 0, gets a decimal range at 0
/// for the pages before it.
fn as_displayed(ranges: &[Range], count: usize) -> Vec<Range> {
    let mut out = Vec::with_capacity(ranges.len() + 1);
    if ranges.first().is_none_or(|r| r.0 > 0) && count > 0 {
        out.push((0, decimal_from_one()));
    }
    out.extend(ranges.iter().filter(|r| r.0 < count.max(1)).cloned());
    out
}

/// The ranges of a document made by inserting `source`'s `source_count`
/// pages into `target`'s `target_count` at page index `at`, such that every
/// page keeps the label it displayed in its own document: target ranges
/// before `at` are kept, the source's are offset by `at`, and target ranges
/// from `at` on are shifted by `source_count` — with the range that covered
/// `at` restarted after the inserted block at the number page `at` showed.
///
/// Empty when neither document has a tree: then there is nothing to keep,
/// and writing a tree would state what viewers already display.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn splice(
    target: &[Range],
    target_count: usize,
    source: &[Range],
    source_count: usize,
    at: usize,
) -> Vec<Range> {
    if (target.is_empty() && source.is_empty()) || source_count == 0 {
        return target.to_vec();
    }
    let at = at.min(target_count);
    let target = as_displayed(target, target_count);
    let source = as_displayed(source, source_count);

    let mut out: Vec<Range> = target.iter().filter(|r| r.0 < at).cloned().collect();
    out.extend(source.iter().map(|(start, d)| (start + at, d.clone())));
    if at < target_count {
        if !target.iter().any(|r| r.0 == at)
            && let Some((start, covering)) = target.iter().rev().find(|r| r.0 < at)
        {
            // A range without `/S` is prefix-only (§12.4.2: "no numeric
            // portion"), so every page shows the same label and it resumes
            // unchanged; `/St` is only meaningful beside a style.
            let mut resumed = covering.clone();
            if covering.get(b"S").is_some() {
                let first = covering.get(b"St").and_then(Object::as_int).unwrap_or(1);
                let offset = i64::try_from(at - start).unwrap_or(i64::MAX);
                resumed.insert(
                    Name::from(b"St"),
                    Object::Integer(first.saturating_add(offset)),
                );
            }
            out.push((at + source_count, resumed));
        }
        out.extend(
            target
                .iter()
                .filter(|r| r.0 >= at)
                .map(|(start, d)| (start + source_count, d.clone())),
        );
    }
    out
}

/// The ranges that give the selected `pages` of a `source_count`-page
/// document, laid out from index 0 in the order given, the labels each
/// displayed in that document. A run of consecutive pages under one range
/// stays one range; every other page starts a range whose `/St` is the
/// number it showed.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn subset(source: &[Range], source_count: usize, pages: &[usize]) -> Vec<Range> {
    let shown = as_displayed(source, source_count);
    let mut out = Vec::new();
    let mut prev: Option<(usize, usize)> = None;
    for (index, &page) in pages.iter().enumerate() {
        let Some(range) = shown.iter().rposition(|r| r.0 <= page) else {
            continue;
        };
        let Some((start, label)) = shown.get(range) else {
            continue;
        };
        let styled = label.get(b"S").is_some();
        let continues = prev.is_some_and(|(r, p)| r == range && (!styled || p + 1 == page));
        prev = Some((range, page));
        if continues {
            continue;
        }
        let mut label = label.clone();
        if styled {
            let first = label.get(b"St").and_then(Object::as_int).unwrap_or(1);
            let offset = i64::try_from(page - start).unwrap_or(i64::MAX);
            label.insert(
                Name::from(b"St"),
                Object::Integer(first.saturating_add(offset)),
            );
        }
        out.push((index, label));
    }
    out
}

/// The ranges of `target` after `count` pages are inserted at index `at`,
/// with the inserted pages joining the range that covers the page before
/// them (the first range when `at` is 0) and numbering on through it; every
/// later range keeps its labels. Empty when `target` has no tree.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn continue_covering(
    target: &[Range],
    target_count: usize,
    count: usize,
    at: usize,
) -> Vec<Range> {
    if target.is_empty() || count == 0 {
        return target.to_vec();
    }
    as_displayed(target, target_count)
        .into_iter()
        .map(|(start, label)| {
            if start > at || (start == at && at > 0) {
                (start + count, label)
            } else {
                (start, label)
            }
        })
        .collect()
}

/// The ranges after inserting `pages` of `source` into `target` at `at`,
/// under `policy`. The target's own pages keep their labels either way;
/// empty when neither document has a tree.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn inserted(
    target: &[Range],
    target_count: usize,
    source: &[Range],
    source_count: usize,
    pages: &[usize],
    at: usize,
    policy: crate::page_labels::InsertedPageLabels,
) -> Vec<Range> {
    let at = at.min(target_count);
    match policy {
        crate::page_labels::InsertedPageLabels::Source => {
            if target.is_empty() && source.is_empty() {
                return Vec::new();
            }
            let own = subset(source, source_count, pages);
            splice(target, target_count, &own, pages.len(), at)
        }
        crate::page_labels::InsertedPageLabels::ContinueRange => {
            continue_covering(target, target_count, pages.len(), at)
        }
    }
}

/// The ranges of `target` after the pages at `deleted` (sorted, distinct)
/// are removed from its `target_count`, under `policy`. Empty when `target`
/// is: a document without a tree is numbered from 1 before and after.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn removed(
    target: &[Range],
    target_count: usize,
    deleted: &[usize],
    policy: crate::page_labels::DeletedPageLabels,
) -> Vec<Range> {
    if target.is_empty() {
        return Vec::new();
    }
    match policy {
        crate::page_labels::DeletedPageLabels::Renumber => {
            let shown = as_displayed(target, target_count);
            let mut out = Vec::with_capacity(shown.len());
            for (i, (start, label)) in shown.iter().enumerate() {
                let end = shown.get(i + 1).map_or(target_count, |r| r.0);
                let gone_before = deleted.partition_point(|d| d < start);
                let gone_within = deleted.partition_point(|d| *d < end) - gone_before;
                if gone_within < end.saturating_sub(*start) {
                    out.push((start - gone_before, label.clone()));
                }
            }
            out
        }
        crate::page_labels::DeletedPageLabels::KeepEach => {
            let kept: Vec<usize> = (0..target_count)
                .filter(|p| deleted.binary_search(p).is_err())
                .collect();
            subset(target, target_count, &kept)
        }
    }
}

/// A single-node `/PageLabels` tree (§7.9.7: a root carrying `Nums` alone)
/// holding `ranges`.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn tree(ranges: &[Range]) -> Object {
    let mut nums = Vec::with_capacity(ranges.len() * 2);
    for (start, label) in ranges {
        nums.push(Object::Integer(i64::try_from(*start).unwrap_or(i64::MAX)));
        nums.push(Object::Dict(label.clone()));
    }
    let mut root = Dict::new();
    root.insert(Name::from(b"Nums"), Object::Array(nums));
    Object::Dict(root)
}

/// The ranges of `target` after pages `first..=last` are given `label`:
/// ranges before `first` are kept, the set range starts at `first`, page
/// `last + 1` keeps the label it displayed (its covering range re-opened
/// there with `/St` advanced, as in [`splice`]), and later ranges are kept.
/// A document with no tree gains one, decimal from 1 outside the range.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn relabelled(
    target: &[Range],
    target_count: usize,
    first: usize,
    last: usize,
    label: Dict,
) -> Vec<Range> {
    let shown = as_displayed(target, target_count);
    let mut out: Vec<Range> = shown.iter().filter(|r| r.0 < first).cloned().collect();
    out.push((first, label));
    let next = last + 1;
    if next < target_count {
        if !shown.iter().any(|r| r.0 == next) {
            out.extend(
                subset(&shown, target_count, &[next])
                    .into_iter()
                    .map(|(_, d)| (next, d)),
            );
        }
        out.extend(shown.iter().filter(|r| r.0 > last).cloned());
    }
    out
}

/// Highest number a letter label is spelled for: `ZZZ…` of this many
/// letters is 26 × this. Above it the numeric portion is decimal, so a huge
/// `/St` cannot demand an unbounded string.
const MAX_LETTER_REPEAT: u64 = 100;
/// Highest number a roman label is spelled for. §12.4.2 gives no numeral
/// rule at all; pdfcer writes `M` repeated above 3999 (a common extension)
/// up to this, and decimal above it, for the same bound as letters.
const MAX_ROMAN: u64 = 100_000;

/// A page label's numbering style: Table 159's `/S`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LabelStyle {
    /// `/S /D`: 1, 2, 3.
    Decimal,
    /// `/S /R`: I, II, III.
    UpperRoman,
    /// `/S /r`: i, ii, iii.
    LowerRoman,
    /// `/S /A`: A … Z, AA … ZZ, AAA … (§12.4.2).
    UpperLetters,
    /// `/S /a`: a … z, aa … zz, aaa ….
    LowerLetters,
    /// No `/S`: the label is the prefix alone, the same on every page of
    /// the range (§12.4.2 "no numeric portion").
    PrefixOnly,
}

impl LabelStyle {
    /// The style a `/S` value names. A name Table 159 does not define reads
    /// as [`LabelStyle::PrefixOnly`]: no numeric portion can be produced
    /// for it.
    #[must_use]
    pub fn from_name(name: Option<&[u8]>) -> Self {
        match name {
            Some(b"D") => Self::Decimal,
            Some(b"R") => Self::UpperRoman,
            Some(b"r") => Self::LowerRoman,
            Some(b"A") => Self::UpperLetters,
            Some(b"a") => Self::LowerLetters,
            _ => Self::PrefixOnly,
        }
    }

    /// The `/S` name this style is written as; `None` for
    /// [`LabelStyle::PrefixOnly`], which is written by omitting `/S`.
    #[must_use]
    pub const fn as_name(self) -> Option<&'static [u8]> {
        match self {
            Self::Decimal => Some(b"D"),
            Self::UpperRoman => Some(b"R"),
            Self::LowerRoman => Some(b"r"),
            Self::UpperLetters => Some(b"A"),
            Self::LowerLetters => Some(b"a"),
            Self::PrefixOnly => None,
        }
    }

    /// The numeric portion for page number `n` (≥ 1) in this style; empty
    /// for [`LabelStyle::PrefixOnly`]. Roman above 100 000 and letters
    /// above 2 600 fall back to decimal.
    #[must_use]
    pub fn numeral(self, n: u64) -> String {
        let n = n.max(1);
        match self {
            Self::Decimal => n.to_string(),
            Self::UpperRoman | Self::LowerRoman if n <= MAX_ROMAN => {
                let upper = roman(n);
                if self == Self::LowerRoman {
                    upper.to_ascii_lowercase()
                } else {
                    upper
                }
            }
            Self::UpperLetters | Self::LowerLetters if (n - 1) / 26 < MAX_LETTER_REPEAT => {
                // §12.4.2 as corrected by ISO 32000-1 erratum: the letter is
                // `(n-1) % 26`, repeated `(n-1) / 26 + 1` times (AA, BB, not AB).
                let base = if self == Self::UpperLetters {
                    b'A'
                } else {
                    b'a'
                };
                let letter = char::from(base + u8::try_from((n - 1) % 26).unwrap_or(0));
                let repeat = usize::try_from((n - 1) / 26 + 1).unwrap_or(1);
                std::iter::repeat_n(letter, repeat).collect()
            }
            Self::PrefixOnly => String::new(),
            _ => n.to_string(),
        }
    }
}

fn roman(mut n: u64) -> String {
    const TABLE: [(u64, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, numeral) in TABLE {
        while n >= value {
            out.push_str(numeral);
            n -= value;
        }
    }
    out
}

/// How one label range numbers its pages: Table 159's `/S`, `/P`, `/St`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct LabelFormat {
    /// The numbering style.
    pub style: LabelStyle,
    /// Text before the numeric portion (`/P`); empty for none.
    pub prefix: String,
    /// The number of the range's first page (`/St`, default 1).
    pub start: NonZeroU32,
}

impl LabelFormat {
    /// A format in `style`, no prefix, numbering from 1.
    #[must_use]
    pub const fn new(style: LabelStyle) -> Self {
        Self {
            style,
            prefix: String::new(),
            start: NonZeroU32::MIN,
        }
    }

    /// This format with `prefix` before every numeral.
    #[must_use]
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// This format numbering its first page `start`.
    #[must_use]
    pub const fn with_start(mut self, start: NonZeroU32) -> Self {
        self.start = start;
        self
    }

    /// The label of the page `offset` pages into the range.
    #[must_use]
    pub fn label(&self, offset: usize) -> String {
        let n = u64::from(self.start.get()).saturating_add(offset as u64);
        let mut out = self.prefix.clone();
        out.push_str(&self.style.numeral(n));
        out
    }

    /// The format a Table 159 dictionary states. A `/St` below 1 (which
    /// §12.4.2 forbids) reads as 1, and one above `u32::MAX` as `u32::MAX`;
    /// a `/P` that is not exact text decodes with U+FFFD.
    fn from_dict(label: &Dict) -> Self {
        let style = LabelStyle::from_name(
            label
                .get(b"S")
                .and_then(Object::as_name)
                .map(Name::as_bytes),
        );
        let prefix = match label.get(b"P") {
            Some(Object::String(bytes)) => pdfcer_fonts::textstring::decode_text_string(bytes).text,
            _ => String::new(),
        };
        let start = label
            .get(b"St")
            .and_then(Object::as_int)
            .map(|st| u32::try_from(st.max(1)).unwrap_or(u32::MAX))
            .and_then(NonZeroU32::new)
            .unwrap_or(NonZeroU32::MIN);
        Self {
            style,
            prefix,
            start,
        }
    }

    /// The Table 159 dictionary for this format, stating only what differs
    /// from the defaults.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn to_dict(&self) -> Dict {
        let mut d = Dict::new();
        if let Some(name) = self.style.as_name() {
            d.insert(Name::from(b"S"), Object::Name(Name::from(name)));
        }
        if !self.prefix.is_empty() {
            d.insert(
                Name::from(b"P"),
                Object::String(pdfcer_fonts::textstring::encode_text_string(&self.prefix)),
            );
        }
        if self.start != NonZeroU32::MIN {
            d.insert(
                Name::from(b"St"),
                Object::Integer(i64::from(self.start.get())),
            );
        }
        d
    }
}

/// One range of a document's page labels: the first page it covers
/// (0-based) and how it numbers pages from there to the next range.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct LabelRange {
    /// Index of the range's first page.
    pub first_page: usize,
    /// How the range numbers its pages.
    pub format: LabelFormat,
}

/// The document's `/PageLabels` ranges as stored, in page order; empty when
/// it has no tree (every page is then numbered decimal from 1). A range
/// starting past the last page is listed too: the tree says it.
#[must_use]
pub fn label_ranges<G: ObjectGraph + ?Sized>(graph: &G) -> Vec<LabelRange> {
    stored(graph)
        .into_iter()
        .map(|(first_page, d)| LabelRange {
            first_page,
            format: LabelFormat::from_dict(&d),
        })
        .collect()
}

/// The label every page displays, in page order (§12.4.2: page `p` in a
/// range starting at `k` shows the prefix and the numeral for
/// `St + p − k`). Pages before the first range, or every page when there is
/// no tree, are numbered decimal from 1.
///
/// # Errors
///
/// [`pdfcer_model::page_tree::PageTreeError`] when the page tree cannot be walked.
pub fn page_labels<G: ObjectGraph + ?Sized>(
    graph: &G,
) -> Result<Vec<String>, pdfcer_model::page_tree::PageTreeError> {
    let count = pdfcer_model::page_tree::page_slots(graph)?.len();
    let shown = as_displayed(&stored(graph), count);
    let mut out = Vec::with_capacity(count);
    for (i, (start, d)) in shown.iter().enumerate() {
        let end = shown.get(i + 1).map_or(count, |r| r.0).min(count);
        let format = LabelFormat::from_dict(d);
        out.extend((*start..end).map(|p| format.label(p - start)));
    }
    Ok(out)
}

/// The stored ranges of `graph`'s `/PageLabels` tree.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn stored<G: ObjectGraph + ?Sized>(graph: &G) -> Vec<Range> {
    graph
        .catalog_dict()
        .and_then(|c| c.get(b"PageLabels"))
        .map(|t| ranges(graph, t))
        .unwrap_or_default()
}

/// How an insert labels the pages it adds (ISO 32000-1 §12.4.2). The
/// target's own pages keep the labels they showed under either policy: its
/// `/PageLabels` ranges are re-keyed past the inserted block, and the range
/// that covered the insertion point resumes after it at the number the
/// next target page showed.
///
/// Acrobat does neither: it overwrites every inserted page with the label
/// of the page before the insertion point and leaves the target's later
/// ranges stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum InsertedPageLabels {
    /// Each inserted page shows the label it showed in its source (a source
    /// with no tree counts as decimal from 1).
    #[default]
    Source,
    /// The inserted pages join the range covering the page before them (the
    /// first range when inserting at the start) and number on through it;
    /// the source's labels are dropped. With no target tree nothing is
    /// written and the inserted pages take their physical numbers.
    ContinueRange,
}

/// Which labels (ISO 32000-1 §12.4.2) the pages left behind by a delete
/// show.
///
/// Either way the `/PageLabels` tree is rewritten in the same command, so a
/// section never starts on the wrong page; Acrobat leaves the tree keyed to
/// the old page indices. A document without a tree is left without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum DeletedPageLabels {
    /// Each section keeps its first page and numbers on through the pages
    /// that remain, so deleting page `2` of `1 2 3 4` leaves `1 2 3`. A
    /// section whose every page is deleted disappears.
    #[default]
    Renumber,
    /// Each remaining page shows the label it showed before, so deleting
    /// page `2` of `1 2 3 4` leaves `1 3 4`.
    KeepEach,
}

#[cfg(test)]
// A short result panicking on an index is the failure these tests report.
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn label(style: &[u8], prefix: Option<&[u8]>, st: Option<i64>) -> Dict {
        let mut d = Dict::new();
        if !style.is_empty() {
            d.insert(Name::from(b"S"), Object::Name(Name::from(style)));
        }
        if let Some(p) = prefix {
            d.insert(Name::from(b"P"), Object::String(p.to_vec()));
        }
        if let Some(st) = st {
            d.insert(Name::from(b"St"), Object::Integer(st));
        }
        d
    }

    fn st(r: &Range) -> Option<i64> {
        r.1.get(b"St").and_then(Object::as_int)
    }

    #[test]
    fn neither_tree_writes_nothing() {
        assert!(splice(&[], 5, &[], 3, 2).is_empty());
    }

    #[test]
    fn a_mid_insert_resumes_the_covering_range_after_the_block() {
        // Target: i, ii (roman), then 1.. from page 2; 6 pages.
        let target = vec![(0, label(b"r", None, None)), (2, label(b"D", None, None))];
        // Source: A-1.. prefix range, 3 pages.
        let source = vec![(0, label(b"D", Some(b"A-"), None))];
        let out = splice(&target, 6, &source, 3, 4);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        // Target page 4 showed "3"; it now sits at 7 and must still show 3.
        assert_eq!(starts, vec![0, 2, 4, 7]);
        assert_eq!(st(&out[3]), Some(3));
        assert_eq!(out[2].1.get(b"P"), Some(&Object::String(b"A-".to_vec())));
    }

    #[test]
    fn a_source_without_a_tree_keeps_its_one_based_numbers() {
        let target = vec![(0, label(b"r", None, None))];
        let out = splice(&target, 2, &[], 3, 2);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].0, 2);
        assert_eq!(out[1].1.get(b"S"), Some(&Object::Name(Name::from(b"D"))));
        assert_eq!(st(&out[1]), None);
    }

    #[test]
    fn a_target_without_a_tree_keeps_its_physical_numbers() {
        let source = vec![(0, label(b"R", None, None))];
        let out = splice(&[], 4, &source, 2, 1);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 1, 3]);
        // Target page 1 showed "2".
        assert_eq!(st(&out[2]), Some(2));
    }

    #[test]
    fn a_range_starting_at_the_insertion_point_is_shifted_not_duplicated() {
        let target = vec![
            (0, label(b"r", None, None)),
            (2, label(b"D", None, Some(5))),
        ];
        let out = splice(&target, 4, &[], 1, 2);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 2, 3]);
        assert_eq!(st(&out[2]), Some(5));
    }

    #[test]
    fn a_prefix_only_range_resumes_without_gaining_a_number() {
        let target = vec![(0, label(b"", Some(b"Cover"), None))];
        let out = splice(&target, 3, &[], 1, 1);
        assert_eq!(out.len(), 3);
        assert_eq!(out[2].0, 2);
        assert_eq!(out[2].1.get(b"S"), None, "no style may be invented");
        assert_eq!(st(&out[2]), None);
    }

    #[test]
    fn a_subset_keeps_each_page_label_and_merges_runs() {
        // Source: i..iii, then A-1.. from page 3; 6 pages. Pick 1,2,4,0.
        let source = vec![
            (0, label(b"r", None, None)),
            (3, label(b"D", Some(b"A-"), None)),
        ];
        let out = subset(&source, 6, &[1, 2, 4, 0]);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 2, 3]);
        assert_eq!(st(&out[0]), Some(2), "page 1 showed ii");
        assert_eq!(st(&out[1]), Some(2), "page 4 showed A-2");
        assert_eq!(out[1].1.get(b"P"), Some(&Object::String(b"A-".to_vec())));
        assert_eq!(st(&out[2]), Some(1), "page 0 showed i");
    }

    #[test]
    fn a_subset_of_a_treeless_source_keeps_its_physical_numbers() {
        let out = subset(&[], 5, &[3, 4]);
        assert_eq!(out.len(), 1);
        assert_eq!(st(&out[0]), Some(4));
    }

    #[test]
    fn inserting_a_subset_keeps_both_documents_labels() {
        use crate::page_labels::InsertedPageLabels;
        let target = vec![(0, label(b"r", None, None)), (2, label(b"D", None, None))];
        let out = inserted(&target, 6, &[], 9, &[6, 7], 4, InsertedPageLabels::Source);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 2, 4, 6]);
        assert_eq!(st(&out[2]), Some(7), "source page 6 showed 7");
        assert_eq!(st(&out[3]), Some(3), "target page 4 showed 3");
    }

    #[test]
    fn continue_range_numbers_through_and_shifts_later_ranges() {
        use crate::page_labels::InsertedPageLabels;
        let target = vec![(0, label(b"r", None, None)), (2, label(b"D", None, None))];
        let source = vec![(0, label(b"R", None, None))];
        let out = inserted(
            &target,
            6,
            &source,
            3,
            &[0, 1],
            2,
            InsertedPageLabels::ContinueRange,
        );
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        // The inserted pages join i, ii as iii, iv; the decimal range moves.
        assert_eq!(starts, vec![0, 4]);
        assert_eq!(st(&out[1]), None);
    }

    #[test]
    fn neither_tree_inserts_nothing_under_either_policy() {
        use crate::page_labels::InsertedPageLabels;
        for policy in [
            InsertedPageLabels::Source,
            InsertedPageLabels::ContinueRange,
        ] {
            assert!(inserted(&[], 4, &[], 3, &[0, 2], 1, policy).is_empty());
        }
    }

    #[test]
    fn appending_at_the_end_adds_only_the_source_ranges() {
        let target = vec![(0, label(b"D", Some(b"T-"), None))];
        let source = vec![(0, label(b"a", None, None))];
        let out = splice(&target, 3, &source, 2, 3);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 3]);
    }

    #[test]
    fn a_delete_renumbers_each_section_from_its_own_first_page() {
        use crate::page_labels::DeletedPageLabels;
        // i ii | 1 2 3 4 | A-1 A-2 ; 8 pages.
        let target = vec![
            (0, label(b"r", None, None)),
            (2, label(b"D", None, None)),
            (6, label(b"D", Some(b"A-"), None)),
        ];
        // Delete "ii" and "2": the decimal section moves back one and runs
        // 1 2 3; the appendix moves back two.
        let out = removed(&target, 8, &[1, 3], DeletedPageLabels::Renumber);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 1, 4]);
        assert!(out.iter().all(|r| st(r).is_none()));
        // Delete the whole roman section: the decimal one starts the document.
        let out = removed(&target, 8, &[0, 1], DeletedPageLabels::Renumber);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 4]);
        assert_eq!(out[0].1.get(b"S"), Some(&Object::Name(Name::from(b"D"))));
    }

    #[test]
    fn keep_each_leaves_every_remaining_page_its_label() {
        use crate::page_labels::DeletedPageLabels;
        let target = vec![(0, label(b"r", None, None)), (2, label(b"D", None, None))];
        // i ii 1 2 3 4, delete "2": i ii 1 | 3 4.
        let out = removed(&target, 6, &[3], DeletedPageLabels::KeepEach);
        let starts: Vec<usize> = out.iter().map(|r| r.0).collect();
        assert_eq!(starts, vec![0, 2, 3]);
        assert_eq!(st(&out[2]), Some(3));
    }

    #[test]
    fn a_treeless_delete_writes_nothing_under_either_policy() {
        use crate::page_labels::DeletedPageLabels;
        for policy in [DeletedPageLabels::Renumber, DeletedPageLabels::KeepEach] {
            assert!(removed(&[], 4, &[1], policy).is_empty());
        }
    }
}
