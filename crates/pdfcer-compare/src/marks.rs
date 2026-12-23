//! The session-free half of marking a [`CompareReport`] as annotations:
//! the options, the note and summary wording, and the geometry the marks
//! use. Core authors the annotations (`pdfcer_core::compare::mark_changes`).

use crate::{Change, ChangeKind, CompareReport, Place};
use pdfcer_model::page_tree::Rect;

/// How `mark_changes` builds the result.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResultOptions {
    /// Insert a summary page (counts and the colour key) before page 1.
    /// Default on.
    pub summary_page: bool,
    /// `/T` of every mark. Default `None` (no author).
    pub author: Option<String>,
    /// How the summary page names the two documents, `(old, new)`.
    pub labels: Option<(String, String)>,
    /// Extra text appended to the summary page (a visual comparison's page
    /// matching, say).
    pub summary_note: Option<String>,
}

impl Default for ResultOptions {
    fn default() -> Self {
        Self {
            summary_page: true,
            author: None,
            labels: None,
            summary_note: None,
        }
    }
}

impl ResultOptions {
    /// Turn the summary page on or off.
    #[must_use]
    pub const fn with_summary_page(mut self, on: bool) -> Self {
        self.summary_page = on;
        self
    }

    /// Set the author written on every mark.
    #[must_use]
    pub fn with_author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    /// Name the two documents on the summary page.
    #[must_use]
    pub fn with_labels(mut self, old: impl Into<String>, new: impl Into<String>) -> Self {
        self.labels = Some((old.into(), new.into()));
        self
    }

    /// Append `text` to the summary page.
    #[must_use]
    pub fn with_summary_note(mut self, text: impl Into<String>) -> Self {
        self.summary_note = Some(text.into());
        self
    }
}

/// A change `mark_changes` could not mark, and why.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Unmarked {
    /// Index into [`CompareReport::changes`].
    pub change: usize,
    /// What prevented it.
    pub reason: String,
}

impl Unmarked {
    /// Change `change` was left unmarked because of `reason`.
    #[must_use]
    pub const fn new(change: usize, reason: String) -> Self {
        Self { change, reason }
    }
}

/// `places` split into runs that share a page, in order.
pub fn by_page(places: &[Place]) -> Vec<(usize, Vec<Place>)> {
    let mut out: Vec<(usize, Vec<Place>)> = Vec::new();
    for p in places {
        match out.last_mut() {
            Some((page, v)) if *page == p.page => v.push(*p),
            _ => out.push((p.page, vec![*p])),
        }
    }
    out
}

/// A caret box centred on a zero-width anchor, as wide as half the line is
/// tall.
pub fn caret_rect(anchor: Rect) -> Rect {
    let h = (anchor.ury - anchor.lly).max(4.0);
    Rect {
        llx: anchor.llx - h / 4.0,
        lly: anchor.lly,
        urx: anchor.llx + h / 4.0,
        ury: anchor.lly + h * 0.6,
    }
}

/// The pop-up note text a comparison mark carries for `c`: what was
/// inserted, deleted or replaced, or which formatting properties changed.
pub fn note_text(c: &Change) -> String {
    match c.kind {
        ChangeKind::Inserted => format!("Inserted: {}", c.new_text),
        ChangeKind::Deleted => format!("Deleted: {}", c.old_text),
        ChangeKind::Formatting => format!("Formatting changed{}", formatting_note(c)),
        _ => format!("Replaced. Was: {}", c.old_text),
    }
}

fn formatting_note(c: &Change) -> String {
    let Some(f) = c.formatting else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some((a, b)) = f.size {
        parts.push(format!("size {a} pt to {b} pt"));
    }
    if let Some((a, b)) = f.weight {
        parts.push(format!("weight {a} to {b}"));
    }
    if f.color.is_some() {
        parts.push("colour".to_owned());
    }
    format!(": {}", parts.join(", "))
}

/// The summary page's text: what was compared, the counts and the key.
pub fn summary_text(r: &CompareReport, options: &ResultOptions) -> String {
    let (old, new) = options
        .labels
        .clone()
        .unwrap_or_else(|| ("the old document".to_owned(), "this document".to_owned()));
    let mut s = format!(
        "Comparison summary\n\nOld: {old} ({} words, {} pages compared)\nNew: {new} ({} words, \
         {} pages compared)\n\n",
        r.old_word_count,
        r.old_pages.len(),
        r.new_word_count,
        r.new_pages.len(),
    );
    if r.is_identical() {
        s.push_str("No differences in the text.\n");
    } else {
        s.push_str(&format!(
            "{} changes: {} inserted, {} deleted, {} replaced, {} formatting.\n",
            r.changes.len(),
            r.count(ChangeKind::Inserted),
            r.count(ChangeKind::Deleted),
            r.count(ChangeKind::Replaced),
            r.count(ChangeKind::Formatting),
        ));
    }
    s.push_str(
        "\nKey: blue highlight = inserted text. Orange highlight = replaced text (its note \
         holds the old text). Red caret = deleted text (its note holds the removed words). \
         Purple underline = formatting change.\n\nOnly text is compared, in content order: \
         images, vector art, annotations and form values are not. Text moved within a page's \
         content shows as a deletion and an insertion.\n",
    );
    let (uo, un) = r.unreadable_pages;
    if uo.saturating_add(un) > 0 {
        s.push_str(&format!(
            "\n{uo} old and {un} new pages could not be read; their text is missing from this \
             comparison.\n"
        ));
    }
    if r.truncated {
        s.push_str("\nA stretch exceeded the work limit and is reported as one replacement.\n");
    }
    if let Some(note) = &options.summary_note {
        s.push('\n');
        s.push_str(note);
    }
    s
}

/// `r` grown by `d` on every side (shrunk when negative, never inverted).
pub fn grow(r: Rect, d: f64) -> Rect {
    let (cx, cy) = ((r.llx + r.urx) / 2.0, (r.lly + r.ury) / 2.0);
    Rect {
        llx: (r.llx - d).min(cx),
        lly: (r.lly - d).min(cy),
        urx: (r.urx + d).max(cx),
        ury: (r.ury + d).max(cy),
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // tests index vectors they just built
mod tests {
    use super::*;

    fn place(page: usize) -> Place {
        Place {
            page,
            rect: Rect {
                llx: 0.0,
                lly: 0.0,
                urx: 1.0,
                ury: 1.0,
            },
        }
    }

    #[test]
    fn places_group_by_consecutive_page() {
        let g = by_page(&[place(0), place(0), place(1), place(0)]);
        let pages: Vec<_> = g.iter().map(|(p, v)| (*p, v.len())).collect();
        assert_eq!(pages, [(0, 2), (1, 1), (0, 1)]);
    }

    #[test]
    fn a_caret_straddles_its_anchor() {
        let r = caret_rect(Rect {
            llx: 100.0,
            lly: 50.0,
            urx: 100.0,
            ury: 62.0,
        });
        assert!(r.llx < 100.0 && r.urx > 100.0);
        assert_eq!(r.lly, 50.0);
    }

    #[test]
    fn shrinking_past_the_centre_collapses_rather_than_inverts() {
        let r = grow(
            Rect {
                llx: 0.0,
                lly: 0.0,
                urx: 4.0,
                ury: 4.0,
            },
            -10.0,
        );
        assert!(r.llx <= r.urx && r.lly <= r.ury);
    }
}
