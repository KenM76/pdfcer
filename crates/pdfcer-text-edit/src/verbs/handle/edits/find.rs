//! Finding text on the document's pages.

use super::{TextEditsMut, TextMutHost};
use crate::literal_find;
use crate::scan::TextScanFault;
use crate::search::{TextMatch, TextSearch, TextSearchOptions, WordBoundary};
use pdfcer_session::apply::SessionHost;

fn scan(
    host: &impl SessionHost,
    matcher: &dyn Fn(&str) -> Vec<(usize, usize)>,
    whole_word: Option<WordBoundary>,
) -> Result<TextSearch, TextScanFault> {
    crate::scan::scan_text_matches(&host.core().view(), matcher, whole_word)
}

impl<H: TextMutHost> TextEditsMut<'_, H> {
    /// **Find every occurrence of `needle` in the document's page text**,
    /// with the on-page geometry of each hit. Changes nothing.
    ///
    /// The read-only half of what `mark_redactions_by_search` has always
    /// done internally. That verb extracted the text, matched it, turned
    /// each match's glyph span into a quad — and then, because its only
    /// caller wanted redactions, threw the quads straight into
    /// `add_redaction`. The scan was never reachable on its own, so a
    /// viewer Find had nothing to call and would have had to reimplement
    /// it.
    ///
    /// # Why sharing the scan matters more than saving the code
    ///
    /// Both verbs turn a glyph span into a rectangle, and the way two
    /// copies of that would drift is the worst available: **a redaction
    /// covering a slightly different box than the search that found it.**
    /// An operator searches, sees a highlight, marks it, and the mark is
    /// not quite where the highlight was. Sharing one scanner makes that
    /// unrepresentable rather than merely unlikely (project rule 2).
    ///
    /// # What it searches, and what it does not
    ///
    /// **Page content text only**, and only runs whose text came from
    /// real glyphs — `TextOrigin::ActualText` runs carry a replacement
    /// string with no per-glyph geometry, so a match inside one could be
    /// counted but not located, and a hit the caller cannot point at is
    /// worse than no hit.
    ///
    /// It does **not** search form-field values, annotation contents,
    /// bookmarks or attachments. That is a real difference from a mature
    /// viewer's Find and is stated rather than discovered: those live in
    /// different object trees and each needs its own decision about what
    /// "found" means when the text is not on the page.
    ///
    /// Matching is per **text run**, so a phrase split across two runs by
    /// the producer's own layout is not found. Real producers split runs
    /// at kerning pairs and style changes, so this is not a rare case.
    /// Fixing it means matching across a page-level concatenation and then
    /// mapping offsets back to glyphs, which is a different and larger
    /// piece of work — named here so it is a known limit rather than a
    /// surprise.
    ///
    /// # Errors
    ///
    /// [`EditError::TextExtraction`] if the document's text cannot be
    /// extracted. Note there is deliberately **no encryption or
    /// certification gate**: this reads and reports, and refusing to
    /// SEARCH a certified document would be a restriction the signature
    /// does not ask for.
    ///
    /// Note this returns `Vec` rather than `Result` and swallows that
    /// error into an empty result; `text_mut().find_text_with` has the
    /// same shape and the same reason (a Find bar has nowhere to put an
    /// error, and "no hits" is the honest thing to show for a document
    /// whose text will not come out).
    ///
    /// # Match modes
    ///
    /// Substring by default, case-sensitive unless the flag says
    /// otherwise. `text_mut().find_text_with` is the same search with
    /// the full [`TextSearchOptions`], and is where **whole-word**
    /// matching lives.
    ///
    /// ## `needle` is a PATTERN, not a literal — and its sibling is not
    ///
    /// This verb matches through the same simple-pattern engine
    /// `redaction_mut().mark_redactions_by_pattern` uses: **`#` matches any
    /// ASCII digit and `?` matches any single character.** Searching for a
    /// literal `?` therefore matches every character on the page.
    ///
    /// `redaction_mut().mark_redactions_by_search` — the verb a front end
    /// naturally pairs with this one behind a *"redact every hit"* control
    /// — matches **literally**, so the two disagree for any query
    /// containing `#` or `?`: the search highlights hits the redaction
    /// then declines to mark.
    ///
    /// # The divergence was real, and the FRONT END is where it was fixed
    ///
    /// That mismatch was found and reported the same day this option set
    /// was added, and it was not hypothetical: pdfcer's own Find bar ran
    /// through this verb, so typing `?` into it matched every character
    /// on the page and nothing said why.
    ///
    /// It is not fixed by changing this function, because this
    /// function's pattern behaviour is its documented contract and
    /// silently altering it would change results for every existing
    /// caller. It is fixed by [`TextSearchOptions::wildcards`]
    /// defaulting to **off** and the front end asking for wildcards
    /// explicitly — so a search box searches for what was typed unless
    /// the operator says otherwise, while this verb keeps its meaning.
    ///
    /// `find_text` therefore passes `with_wildcards(true)`: its results
    /// are byte-identical to what they have always been.
    pub fn find_text(&mut self, needle: &str, case_insensitive: bool) -> Vec<TextMatch> {
        self.find_text_with(
            needle,
            &TextSearchOptions::default()
                .with_case_insensitive(case_insensitive)
                .with_wildcards(true),
        )
    }

    /// `text_mut().find_text`, with the full [`TextSearchOptions`] —
    /// **whole-word matching** in particular. Changes nothing.
    ///
    /// `find_text(needle, flag)` is exactly
    /// `find_text_with(needle, &TextSearchOptions::default().with_case_insensitive(flag))`,
    /// and delegates to it: [`TextSearchOptions`]'s default is
    /// whole-word-off, which is substring matching, which is what
    /// `find_text` has always done. Adding the option changed no existing
    /// result.
    ///
    /// # What "whole word" means here
    ///
    /// The rule is stated in full on [`TextSearchOptions::whole_word`],
    /// and which characters make a word is
    /// [`TextSearchOptions::word_boundary`] — a **setting**, because
    /// ISO 32000-1 §14.8.2.5 NOTE 1 says outright that *"the notion of a
    /// word is not precisely defined"* and NOTE 4 offers a menu rather
    /// than a rule. See [`WordBoundary`] for the sourcing.
    ///
    /// Two properties are worth stating at the call site because they are
    /// the ones a front end will be asked about:
    ///
    /// - a hit at the very start or very end of a page's text **is** a
    ///   whole word — there is nothing on that side to bound it;
    /// - a soft hyphen (U+00AD) does **not** split a word, so
    ///   `inter<SHY>national` — the shape §14.8.2.2.3 describes for a
    ///   producer's line-break hyphen — contains no whole word `inter`.
    ///
    /// # Inherited limits
    ///
    /// Everything `text_mut().find_text` documents still holds and is
    /// not repeated here: page content text only (not fields, annotations,
    /// bookmarks or attachments), glyph-backed runs only, and **matching
    /// is per text run**, so a needle the producer split across two runs
    /// is not found with or without this option.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use pdfcer_core::edit::EditSession;
    /// # use pdfcer_text_edit::search::TextSearchOptions;
    /// # use pdfcer_model::document::Document;
    /// # fn demo(doc: Document) {
    /// let mut session = EditSession::new(doc);
    /// let options = TextSearchOptions::default()
    ///     .with_whole_word(true)
    ///     .with_case_insensitive(true);
    /// // Finds "Total" and "TOTAL"; does not find the "total" inside
    /// // "subtotal" or "totals".
    /// for hit in session.text_mut().find_text_with("total", &options) {
    ///     println!("page {}: {}", hit.page_index + 1, hit.text);
    /// }
    /// # }
    /// ```
    pub fn find_text_with(&mut self, needle: &str, options: &TextSearchOptions) -> Vec<TextMatch> {
        self.search_text(needle, options).matches
    }

    /// `text_mut().find_text_with`, **plus what the search could not
    /// read** — the same hits and the extraction diagnostics that produced
    /// them, in one [`TextSearch`].
    ///
    /// # Why this exists, and why it is not an option on the other two
    ///
    /// A text search has a failure mode that looks exactly like a correct
    /// answer: **`matches = 0` because the needle is not in the document**
    /// and **`matches = 0` because the document's text was never
    /// recoverable as Unicode** are the same output. Nothing in
    /// [`TextMatch`] can distinguish them, because the second case
    /// produces no `TextMatch` to carry the news.
    ///
    /// The populations where that happens are named, not hypothetical.
    /// `TextDiagnostics::type3_fonts_without_to_unicode` is one — a
    /// Type 3 font's glyphs are content streams named by arbitrary
    /// `/CharProcs` keys (§9.6.5), so without a `/ToUnicode` CMap there is
    /// no sourced route to Unicode at all and the text renders perfectly
    /// while being unsearchable.
    /// `TextDiagnostics::identity_fonts_without_to_unicode` is the
    /// composite twin, and `TextDiagnostics::ladder_failures` is the
    /// per-code total across every cause.
    ///
    /// Project rule 4 ("fuzzy, never sneaky") makes disclosing that a
    /// requirement rather than a nicety, and in `pdfcer` the
    /// invocation is the commit, so the CLI **prints** it on the way past.
    ///
    /// It is a separate method rather than a flag on
    /// `text_mut().find_text` because the diagnostics are not free —
    /// they are the whole-document extraction's, and a caller that wants
    /// only hits should not be made to hold a `TextDiagnostics` it will
    /// drop. Both paths run the identical scan; this one simply does not
    /// throw half of it away.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use pdfcer_core::edit::EditSession;
    /// # use pdfcer_text_edit::search::TextSearchOptions;
    /// # use pdfcer_model::document::Document;
    /// # fn demo(doc: Document) {
    /// let mut session = EditSession::new(doc);
    /// let found = session.text_mut().search_text("total", &TextSearchOptions::default());
    /// if found.matches.is_empty() && found.diagnostics.type3_fonts_without_to_unicode > 0 {
    ///     // NOT "the word is absent" — some of this document's text is
    ///     // not searchable at all, and the operator needs to know which.
    ///     eprintln!(
    ///         "{} Type 3 font(s) carry no /ToUnicode",
    ///         found.diagnostics.type3_fonts_without_to_unicode
    ///     );
    /// }
    /// # }
    /// ```
    pub fn search_text(&mut self, needle: &str, options: &TextSearchOptions) -> TextSearch {
        if needle.is_empty() {
            return TextSearch::default();
        }
        let n = needle.to_owned();
        let case_insensitive = options.case_insensitive;
        // The matcher is chosen ONCE, here, and both arms return the same
        // `(start, end)` byte-offset shape — so whole-word filtering and
        // the quad mapping downstream cannot come to depend on which one
        // ran. A literal search is not a pattern search with the
        // metacharacters escaped; it is a different function, and keeping
        // them separate is what makes "no wildcards" mean it.
        if options.wildcards {
            scan(
                self.session,
                &|text| literal_find::find_pattern_matches(text, &n, case_insensitive),
                options.boundary_rule(),
            )
        } else {
            scan(
                self.session,
                &|text| literal_find::find_matches(text, &n, case_insensitive),
                options.boundary_rule(),
            )
        }
        .unwrap_or_default()
    }
}
