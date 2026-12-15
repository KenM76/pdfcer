//! The page-text search value types: what a search asks for, what it found and
//! the word-boundary rule it applies.
//!
//! The scan that fills them runs in `pdfcer-core` (it needs the session's page
//! text cache); the types and the matching predicates live here so a caller can
//! build a request or read a result without an edit session.

use pdfcer_annot::style::Quad;
use pdfcer_model::object::ObjId;
use pdfcer_text::text_extract::{ExtractedGlyph, TextDiagnostics};

/// One occurrence of a search term in the document's page text.
///
/// Carries the geometry, not just the page: a viewer has to draw the
/// highlight, and a CLI reporting only "page 3" leaves an operator
/// hunting for which of six occurrences was meant.
#[derive(Debug, Clone, PartialEq)]
pub struct TextMatch {
    /// Zero-based page index, in the **session's** page space — so it
    /// stays correct after pages are deleted, inserted or reordered in
    /// this session.
    pub page_index: usize,
    /// The quad around the match in unrotated page space, oriented along
    /// the text: on rotated text (a `/Rotate` page's OCR layer, a vertical
    /// label) its corners follow the line, and on horizontal text it is the
    /// axis-aligned box.
    ///
    /// The same geometry `mark_redactions_by_search` would cover, from
    /// the same scan — deliberately, so a highlight and the redaction
    /// made from it cannot disagree.
    pub quad: Quad,
    /// The matched text as it appears in the document.
    ///
    /// Not simply the needle: a case-insensitive search for `total`
    /// matches `TOTAL`, and an operator reviewing hits needs to see which
    /// one they actually got.
    pub text: String,
}

/// A text search's hits **and what the search could not read**.
///
/// The return type of [`EditSession::search_text`]. It exists because a
/// bare `Vec<TextMatch>` cannot express the one answer an operator most
/// needs: *"I found nothing, and here is why that might not mean what you
/// think."*
///
/// # The failure mode this type is for
///
/// An empty [`Self::matches`] has two completely different causes and one
/// appearance:
///
/// 1. the needle genuinely is not in the document; or
/// 2. the document's text was never recoverable as Unicode, so no needle
///    could ever have matched it.
///
/// Case 2 is not exotic. Its two named populations are Type 3 fonts with
/// no `/ToUnicode` (`TextDiagnostics::type3_fonts_without_to_unicode` —
/// glyphs that are content streams named by arbitrary `/CharProcs` keys,
/// ISO 32000-1 §9.6.5) and `Identity-H` composite fonts with no
/// `/ToUnicode` (`TextDiagnostics::identity_fonts_without_to_unicode`).
/// Both **render perfectly**, which is exactly why the failure is
/// invisible without this: the operator can see the word on the page and
/// the search says it is not there.
///
/// `TextDiagnostics::ladder_failures` is the per-code total across every
/// cause, including causes with no named font-level counter.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextSearch {
    /// The hits, in page then content order — identical to what
    /// [`EditSession::find_text_with`] returns for the same arguments.
    pub matches: Vec<TextMatch>,
    /// The whole-document extraction diagnostics the scan produced.
    ///
    /// Document-wide, **not** filtered to the pages that matched: a font
    /// that swallowed the needle on page 40 is precisely the one a caller
    /// with zero hits needs to hear about, and filtering by hit would
    /// discard it.
    pub diagnostics: TextDiagnostics,
}

/// What a search-driven redaction marked **and what it could not read**.
///
/// The return type of [`EditSession::search_and_mark_redactions`], and the
/// redaction twin of [`TextSearch`].
///
/// # WHY THIS MATTERS MORE HERE THAN IT DOES FOR A SEARCH
///
/// A search that finds nothing is a question answered badly. A **redaction**
/// that marks nothing is a *safety* failure, and it fails in the direction
/// that cannot be undone by noticing later: the operator asked for every
/// occurrence of a name to be removed, was told the run succeeded, and ships
/// a document that still contains it.
///
/// [`Self::created`] being empty has the same two causes an empty
/// `Vec<TextMatch>` has — the term is absent, or **the document's text was
/// never recoverable as Unicode so no term could have matched it** — and the
/// second is not exotic. A Type 3 font with no `/ToUnicode` (ISO 32000-1
/// §9.6.5) and an `Identity-H` font with no `/ToUnicode` both **render
/// perfectly** while being unsearchable, which is precisely what makes the
/// failure invisible: the operator can see the name on the page and the tool
/// reports it marked nothing.
///
/// A scanned document with an OCR text layer is the same shape one step on —
/// the visible ink is an image, and only the invisible layer is searchable.
/// Redaction covers what the search found, which is not necessarily what a
/// reader can see.
///
/// **So a shell must not report "0 marked" from this verb without also
/// reporting the diagnostics.** That is project rule 4 applied where it bites
/// hardest: an inference the operator cannot see, in front of an
/// irreversible act.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RedactionMarking {
    /// The `/Redact` annotations created, in page then content order.
    ///
    /// Identical to what [`EditSession::mark_redactions_by_search_with`]
    /// returns for the same arguments.
    pub created: Vec<ObjId>,
    /// The whole-document extraction diagnostics the scan produced.
    ///
    /// Document-wide, **not** filtered to the pages that matched — a font
    /// that swallowed the term on page 40 is exactly the one an operator with
    /// zero marks needs to hear about.
    pub diagnostics: TextDiagnostics,
}

/// How pdfcer decides what a **word** is, for whole-word text search.
///
/// # Why this is a setting and not a constant (R169)
///
/// ISO 32000-1 §14.8.2.5 NOTE 1 declines to define the term, in as many
/// words: *"Unlike a character, the notion of a word is not precisely
/// defined but depends on the purpose for which the text is being
/// processed … It is not important for a Tagged PDF document to identify
/// the words within the text stream according to a single, unambiguous
/// definition that satisfies all of these clients."* Its NOTE 4 then
/// offers a **menu** of reader strategies and makes every one of them
/// optional: split at every SPACE; also treat hyphens and em dashes as
/// separators; or use *"an algorithm similar to the one in Unicode
/// Standard Annex #29, Text Boundaries"*.
///
/// §14.8's negative result **S9** goes further — **no clause anywhere
/// defines "word" for an UNTAGGED document**, which is most documents
/// pdfcer will ever open. And §14.8.2.5's one normative sentence (the
/// spacing characters *shall* be present) binds the **writer** of a
/// Tagged PDF, not the reader of anything.
///
/// So there is no correct answer to import, only a choice to make. That
/// is exactly the shape the operator's 2026-08-08 directive names —
/// *"where standards are ambiguous those should become settings that the
/// user can choose direction on, with the initial installed default as
/// the best guess of what is usually followed"* — so the choice is
/// exposed on the search request ([`TextSearchOptions::word_boundary`])
/// rather than hard-coded, and the three variants below are NOTE 4's own
/// menu rather than three inventions of pdfcer's.
///
/// # What this enum actually controls
///
/// A whole-word hit is one whose flanking characters are **not** word
/// characters. This enum answers only "which characters are word
/// characters"; the flanking rules themselves (start/end of the page's
/// text, and the treatment of invisible format characters) are the same
/// for every variant and are documented on
/// [`TextSearchOptions::whole_word`].
///
/// # UAX #29 is deliberately absent
///
/// NOTE 4's third option would need a Unicode word-segmentation table
/// (a `unicode-segmentation`-class dependency and its data). ISO 32000-1
/// cites UAX #9/#29 exactly once each and never normatively for
/// extraction (§14.8's **B1**), so this would be pdfcer importing a
/// segmentation model the standard does not ask for, to resolve a
/// question the standard says has no single answer. It is a defensible
/// future variant — the enum is `#[non_exhaustive]` so it can be added
/// without a breaking change — but it is not worth a new dependency and
/// a licence classification for a search toggle today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum WordBoundary {
    /// A word is a maximal run of Unicode **alphanumerics** plus the
    /// connector `_` (U+005F LOW LINE). Everything else — spaces,
    /// punctuation, symbols, currency, dashes — separates.
    ///
    /// **The shipped default — EVIDENCE TIER (c)**, the tier meaning
    /// *what other major implementations do, as documented*, rather than
    /// a bare guess:
    ///
    /// - `Acrobat_Features/find__match_semantics_and_scope.md` records
    ///   Reader's own **Whole Words Only** as *"an exact-boundary match —
    ///   searching `stick` does NOT match `tick` or `sticky`"*, off by
    ///   default and independent of Case-Sensitive. This variant
    ///   reproduces that, and [`TextSearchOptions`] reproduces the two
    ///   toggles' independence and their off-by-default.
    /// - It is `\w`/`\b` — the boundary model every mainstream search UI
    ///   and regex engine ships, so it is what an operator's habits
    ///   already predict.
    ///
    /// It is **not** tier (a)/(b): no clause and no Adobe primary source
    /// states a character class, and the same RAG file records an
    /// explicit **GAP** on how Reader treats a soft hyphen. Where this
    /// variant's behaviour is therefore a reasoned inference rather than
    /// a match to documented behaviour, it is called out at the point of
    /// inference (see [`WordBoundary::is_word_char`] on U+00AD).
    ///
    /// Consequences worth knowing before choosing it, because they are
    /// the ones operators notice:
    ///
    /// - `don't` contains the whole word `don` (the apostrophe
    ///   separates), which is `\b`'s long-standing behaviour and
    ///   surprises people every time.
    /// - `H2O` contains no whole word `H` — a digit is alphanumeric.
    /// - `ﬁ` (U+FB01, a ligature that some fonts map to one code point
    ///   rather than to `f` + `i`) is a letter, so `ﬁle` is one word
    ///   under this variant. An ASCII-only test would have split it, and
    ///   whether a given file yields `ﬁ` or `fi` depends entirely on the
    ///   font's `/ToUnicode` (§9.10.3, whose own example decomposes
    ///   `ff`/`fi`/`ffl`). This variant is insensitive to that choice.
    #[default]
    Alphanumeric,
    /// §14.8.2.5 NOTE 4's **first** option, literally: *"split at every
    /// SPACE"*. A word is a maximal run of non-space characters, so
    /// punctuation is part of the word it touches.
    ///
    /// Under this variant `(total)` does **not** contain the whole word
    /// `total` — the parentheses are word characters. That is a real and
    /// often unwanted consequence, which is why it is not the default;
    /// it is here for the operator whose text is code, identifiers,
    /// part numbers or file paths, where `A-12/B` genuinely is one token
    /// and splitting it at every punctuation mark is the wrong answer.
    ///
    /// "Space" means the Unicode `White_Space` property, not `== ' '`,
    /// so U+00A0 NO-BREAK SPACE and U+202F NARROW NO-BREAK SPACE
    /// separate — see [`WordBoundary::is_word_char`] for why that matters
    /// in extracted PDF text.
    NonSpace,
    /// §14.8.2.5 NOTE 4's **second** option: as [`Self::NonSpace`], and
    /// *"hyphens and em dashes"* separate too.
    ///
    /// The middle setting. `A-12/B` splits at the hyphen but not at the
    /// slash, and `well-known` contains the whole words `well` and
    /// `known` — which is what a reader looking for hyphenated compounds
    /// wants and what [`Self::NonSpace`] refuses to give them.
    NonSpaceOrDash,
}

impl WordBoundary {
    /// Whether `c` counts as part of a word under this rule.
    ///
    /// Pure, total, and deliberately public: this predicate **is** the
    /// setting's meaning, and a front end that wants to explain the
    /// choice — or a test that wants to pin it — should be reading the
    /// same function the search uses rather than a second copy of the
    /// rules that can drift from it.
    ///
    /// # Invisible format characters are NOT decided here
    ///
    /// U+00AD SOFT HYPHEN reports `false` from this function under every
    /// variant, and that is **not** the whole story: the search treats it
    /// (and the other invisible format controls) as *transparent* — it
    /// looks straight through it to the next real character — so the
    /// answer this function gives for U+00AD is never the answer the
    /// search uses. The reason is §14.8.2.2.3, which classifies a soft
    /// hyphen as an **incidental artifact**: a hyphen the producer
    /// inserted at a line break, *"distinct from an ordinary hard hyphen,
    /// whose Unicode value is U+002D"*. It sits **inside one word**.
    /// Treating it as a separator would report `inter` as a whole word in
    /// `inter<SHY>national`, which is precisely the false positive
    /// whole-word matching exists to prevent.
    ///
    /// That transparency rule lives in the search (see
    /// [`TextSearchOptions::whole_word`]) rather than here because it is
    /// *not* a claim that a soft hyphen is a letter — it is a claim that
    /// it carries no word/non-word signal at all, and a two-valued
    /// predicate cannot say that.
    ///
    /// Acrobat's own behaviour on U+00AD is an explicit **GAP** in
    /// `Acrobat_Features/find__match_semantics_and_scope.md` (no source
    /// found, 2026-08-10), so this is **evidence tier (d)** — reasoned
    /// inference from the ISO clause, not a match to observed behaviour.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_text_edit::search::WordBoundary;
    ///
    /// assert!(WordBoundary::Alphanumeric.is_word_char('a'));
    /// assert!(WordBoundary::Alphanumeric.is_word_char('7'));
    /// assert!(WordBoundary::Alphanumeric.is_word_char('_'));
    /// assert!(!WordBoundary::Alphanumeric.is_word_char('-'));
    ///
    /// // NOTE 4's first option keeps punctuation inside the word.
    /// assert!(WordBoundary::NonSpace.is_word_char('-'));
    /// assert!(!WordBoundary::NonSpaceOrDash.is_word_char('-'));
    ///
    /// // A no-break space separates under every variant.
    /// assert!(!WordBoundary::NonSpace.is_word_char('\u{00A0}'));
    /// ```
    #[must_use]
    pub fn is_word_char(self, c: char) -> bool {
        match self {
            // `char::is_alphanumeric` is Alphabetic ∪ {Nd, Nl, No} — the
            // Unicode properties, not `is_ascii_alphanumeric`. Extracted
            // PDF text is Unicode by construction (§9.10.2's ladder
            // produces Unicode values, not bytes), and an ASCII test
            // would classify every accented letter, every CJK ideograph
            // and every precomposed ligature as a word BOUNDARY — which
            // would make whole-word search silently useless outside
            // English rather than visibly wrong.
            //
            // `_` is added for the same reason `\w` adds it: it is
            // Unicode connector punctuation (Pc) and reads as part of an
            // identifier everywhere identifiers exist. Only U+005F, not
            // all of Pc — the rest (undertie, various wavy low lines) are
            // typographic, not identifier characters, and pdfcer carries
            // no Unicode character database to test the category with.
            Self::Alphanumeric => c.is_alphanumeric() || c == '_',
            Self::NonSpace => !is_space_like(c),
            Self::NonSpaceOrDash => !is_space_like(c) && !is_dash(c),
        }
    }
}

/// Whether `c` separates words under [`WordBoundary::NonSpace`] and
/// [`WordBoundary::NonSpaceOrDash`] — the Unicode `White_Space` property,
/// plus U+200B.
///
/// # Why `White_Space` and not `== ' '`
///
/// §14.8.2.5's normative sentence says only that *"the spacing characters
/// that would be present to separate words in a pure text representation
/// shall be present"* — it names no code point, and pdfcer's own
/// extraction can produce several. Real producers emit U+00A0 NO-BREAK
/// SPACE between a label and its number (`Fig.<NBSP>3`) precisely so a
/// layout engine will not break there, and U+202F NARROW NO-BREAK SPACE
/// before French punctuation and in numeric groupings. Both are
/// `White_Space`; neither is `' '`. Testing for the ASCII space alone
/// would fuse `Fig.` and `3` into one token and lose the hit.
///
/// # Why U+200B is added by hand
///
/// U+200B ZERO WIDTH SPACE is **not** `White_Space` (Unicode moved it out
/// of `Zs` in 4.0.1), so `char::is_whitespace` reports `false` for it. It
/// is nonetheless a line-break opportunity a producer inserts *between*
/// words, and a variant whose whole definition is "split at every SPACE"
/// that then refuses to split at a character named ZERO WIDTH SPACE would
/// be indefensible. It is listed here rather than made transparent for
/// exactly that reason: it is a separator, not an invisible modifier of
/// its neighbours.
///
/// Irrelevant to [`WordBoundary::Alphanumeric`], which rejects all of
/// these as non-alphanumeric anyway; this function exists for the two
/// NOTE 4 variants that define words by what *isn't* in them.
fn is_space_like(c: char) -> bool {
    c.is_whitespace() || c == '\u{200B}'
}

/// Whether `c` is a dash, for [`WordBoundary::NonSpaceOrDash`] —
/// §14.8.2.5 NOTE 4's *"hyphens and em dashes"*.
///
/// # Why the list is written out
///
/// This is the Unicode `Dash_Punctuation` (Pd) general category as of
/// Unicode 15.1, plus U+2212 MINUS SIGN (category Sm, but the character a
/// mathematically-minded producer emits where a reader sees a dash).
/// Enumerated rather than derived because `core` carries no Unicode
/// character database and pdfcer is not adding one — with its licence
/// classification, its megabytes and its version-skew problem — to
/// service one variant of one search toggle.
///
/// The cost of that choice, stated rather than discovered: **this list
/// can lag a future Unicode revision.** A dash added to Pd after 15.1
/// will be a word character under [`WordBoundary::NonSpaceOrDash`] until
/// this list is updated. The failure is a missed *split*, never a wrong
/// match on the needle itself, and it affects only the non-default
/// variant.
fn is_dash(c: char) -> bool {
    matches!(
        c,
        '\u{002D}'          // HYPHEN-MINUS
            | '\u{058A}'    // ARMENIAN HYPHEN
            | '\u{05BE}'    // HEBREW PUNCTUATION MAQAF
            | '\u{1400}'    // CANADIAN SYLLABICS HYPHEN
            | '\u{1806}'    // MONGOLIAN TODO SOFT HYPHEN
            | '\u{2010}'..='\u{2015}' // HYPHEN .. HORIZONTAL BAR (incl. EN/EM DASH)
            | '\u{2212}'    // MINUS SIGN (Sm, not Pd — see the doc comment)
            | '\u{2E17}'    // DOUBLE OBLIQUE HYPHEN
            | '\u{2E1A}'    // HYPHEN WITH DIAERESIS
            | '\u{2E3A}'..='\u{2E3B}' // TWO-EM DASH, THREE-EM DASH
            | '\u{2E40}'    // DOUBLE HYPHEN
            | '\u{2E5D}'    // OBLIQUE HYPHEN
            | '\u{301C}'    // WAVE DASH
            | '\u{3030}'    // WAVY DASH
            | '\u{30A0}'    // KATAKANA-HIRAGANA DOUBLE HYPHEN
            | '\u{FE31}'..='\u{FE32}' // PRESENTATION FORM FOR VERTICAL EM/EN DASH
            | '\u{FE58}'    // SMALL EM DASH
            | '\u{FE63}'    // SMALL HYPHEN-MINUS
            | '\u{FF0D}'    // FULLWIDTH HYPHEN-MINUS
            | '\u{10EAD}' // YEZIDI HYPHENATION MARK
    )
}

/// Whether `c` is an invisible format character that carries **no**
/// word/non-word signal, and which the whole-word flanking test therefore
/// looks straight through.
///
/// # The third class, and why two were not enough
///
/// A whole-word test naturally wants two classes: word character, and
/// separator. These characters are neither. They are zero-width controls
/// that modify how their *neighbours* are laid out, joined or ordered,
/// and putting them in either class produces a wrong answer:
///
/// - as **separators**, `inter<U+00AD>national` reports `inter` as a whole
///   word — the exact false positive the option exists to suppress;
/// - as **word characters**, `<U+200F>` before an Arabic word would fuse
///   it to whatever punctuation precedes it.
///
/// So they are skipped, and the flanking test continues outward to the
/// next character that means something.
///
/// # The list, and its sourcing
///
/// | Code point | Why it is transparent |
/// |---|---|
/// | U+00AD SOFT HYPHEN | §14.8.2.2.3 — an **incidental artifact**, a hyphen the producer inserted at a line break, *"distinct from an ordinary hard hyphen, whose Unicode value is U+002D"*. It is interior to one word by definition. |
/// | U+061C ARABIC LETTER MARK | Invisible bidi control; §14.8's **B2** records `/ReversedChars` as the standard's only RTL mechanism, so any such mark in extracted text came from the file's own characters and is not content. |
/// | U+200C ZWNJ, U+200D ZWJ | Intra-word joining controls (Indic, Arabic, and emoji sequences). Both occur *between* letters of one word. |
/// | U+200E LRM, U+200F RLM | Invisible bidi marks, as U+061C. |
/// | U+2060 WORD JOINER, U+FEFF ZWNBSP | Their entire meaning is *"there is no break here"*. Treating either as a break inverts the character. |
/// | U+202A–U+202E, U+2066–U+2069 | Bidi embedding, override and isolate controls — invisible, and always in matched pairs around content. |
///
/// U+200B ZERO WIDTH SPACE is **deliberately absent**: it is a break
/// opportunity, i.e. a separator, and [`is_space_like`] lists it as one.
///
/// # Evidence tier (d)
///
/// Reasoned inference from §14.8.2.2.3 and from what each control means
/// in Unicode — not a match to observed Acrobat behaviour, which
/// `Acrobat_Features/find__match_semantics_and_scope.md` records as an
/// explicit **GAP** for the soft-hyphen case (no source found,
/// 2026-08-10). If that gap is ever closed and Reader turns out to break
/// words at U+00AD, this is the function to revisit — and the divergence
/// would then be a deliberate exceed-the-reference call, not an accident.
fn is_transparent_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'          // SOFT HYPHEN
            | '\u{061C}'    // ARABIC LETTER MARK
            | '\u{200C}'..='\u{200F}' // ZWNJ, ZWJ, LRM, RLM
            | '\u{202A}'..='\u{202E}' // LRE, RLE, PDF, LRO, RLO
            | '\u{2060}'    // WORD JOINER
            | '\u{2066}'..='\u{2069}' // LRI, RLI, FSI, PDI
            | '\u{FEFF}' // ZERO WIDTH NO-BREAK SPACE
    )
}

/// The quad around a search hit's glyphs, oriented along the run's writing
/// direction so a hit on rotated text (a `/Rotate` page's OCR layer, a
/// vertical CAD label) is covered by its own quad, not by a box built as if
/// the glyphs ran left to right. For horizontal text it is the axis-aligned
/// rectangle. The descender and ascender are fractions of the size: the
/// extraction carries no per-font metrics, and a quad on the baseline alone
/// would sit under the text.
#[doc(hidden)]
pub fn match_quad(glyphs: &[&ExtractedGlyph]) -> Option<Quad> {
    let first = glyphs.first()?;
    let (dx, dy) = (f64::from(first.direction.0), f64::from(first.direction.1));
    let (ux, uy) = (-dy, dx);
    let (ox, oy) = (f64::from(first.x), f64::from(first.y));
    let (mut a0, mut a1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut c0, mut c1) = (f64::INFINITY, f64::NEG_INFINITY);
    for g in glyphs {
        let size = f64::from(g.size);
        let (rx, ry) = (f64::from(g.x) - ox, f64::from(g.y) - oy);
        let along = rx * dx + ry * dy;
        let across = rx * ux + ry * uy;
        let end = along + f64::from(g.advance);
        a0 = a0.min(along.min(end));
        a1 = a1.max(along.max(end));
        c0 = c0.min(across - 0.22 * size);
        c1 = c1.max(across + 0.85 * size);
    }
    if !(a0.is_finite() && a1 > a0) {
        return None;
    }
    let at = |a: f64, c: f64| (ox + a * dx + c * ux, oy + a * dy + c * uy);
    Some(Quad {
        ul: at(a0, c1),
        ur: at(a1, c1),
        ll: at(a0, c0),
        lr: at(a1, c0),
    })
}

/// The first character of `chars` that carries a word/non-word signal, or
/// `None` if the iterator holds nothing but transparent format characters
/// (or is empty).
///
/// `chars` runs **outward from the match**, so the caller reverses the
/// preceding text and leaves the following text forward. Lazy by
/// construction: the caller chains the run's own text with its
/// neighbours', and in the overwhelmingly common case this consumes
/// exactly one character and never touches the chained tail.
#[doc(hidden)]
pub fn first_significant(mut chars: impl Iterator<Item = char>) -> Option<char> {
    chars.find(|c| !is_transparent_format_char(*c))
}

/// Whether the character flanking a match satisfies the whole-word rule
/// on that side.
///
/// `None` — nothing there at all — is a boundary **by definition**: the
/// page's text has to end somewhere, and a hit at the very first or very
/// last character of a document is as whole a word as one flanked by
/// spaces. Any other reading would make the first word of every document
/// unfindable with the option on.
#[doc(hidden)]
pub fn flank_is_boundary(flank: Option<char>, rule: WordBoundary) -> bool {
    flank.is_none_or(|c| !rule.is_word_char(c))
}

/// How a text search matches. Passed to
/// [`EditSession::find_text_with`] and
/// [`EditSession::mark_redactions_by_search_with`].
///
/// # Why an options struct rather than more `bool` parameters
///
/// [`EditSession::find_text`] already takes a bare `bool` for
/// case-insensitivity, and the next knob would make its call sites read
/// `find_text(q, true, false, ...)` — three anonymous booleans a reader
/// has to count positions to decode. The workspace already answers this
/// the same way in five places (`ExtractOptions`, `SaveOptions`,
/// `ImportOptions`, `SplitOptions`, `ExtractRange`), so this is the house
/// pattern rather than a new one.
///
/// `#[non_exhaustive]` for the usual reason and one specific one: search
/// options are exactly the kind of thing that grows (regex, diacritic
/// folding, scope widening to bookmarks and comments — the last of which
/// Reader has and pdfcer does not yet), and every one of those should be
/// an additive change rather than a breaking one. The cost is that a
/// downstream crate cannot write a struct expression, so the `with_*`
/// setters below are the construction route (C-BUILDER).
///
/// # Defaults are Reader's defaults
///
/// [`Default`] is *case-sensitive, substring, whole-word off*, which is
/// byte-for-byte `find_text(needle, false)` — today's behaviour, so an
/// existing caller that migrates to the options form gets identical
/// results. It is also Reader's own documented default posture
/// (`Acrobat_Features/find__match_semantics_and_scope.md`: both toggles
/// off, and independent of one another).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct TextSearchOptions {
    /// Match ASCII letters regardless of case. Default `false`.
    ///
    /// **ASCII-only, and byte-offset preserving**, exactly as
    /// [`EditSession::find_text`]'s `case_insensitive` flag has always
    /// been: the matchers compare with
    /// [`char::eq_ignore_ascii_case`] rather than lower-casing, because
    /// lower-casing shifts byte offsets for non-ASCII text (`İ` → `i̇` is
    /// 2 bytes → 3) and the offsets are what maps a match back to its
    /// glyphs. A full Unicode case fold would need that mapping rebuilt,
    /// which is a different piece of work from this one.
    pub case_insensitive: bool,
    /// Treat `#` and `?` in the needle as **wildcards** — `#` matches any
    /// ASCII digit, `?` matches any single character. Default `false`,
    /// i.e. a literal search.
    pub wildcards: bool,
    /// Require each hit to be a whole word. Default `false` — substring
    /// matching, which is what every existing caller gets and what Reader
    /// does with the toggle off.
    ///
    /// # The rule, exactly
    ///
    /// A hit is kept when the character **immediately outside** it on
    /// each side is not a word character under
    /// [`Self::word_boundary`], where:
    ///
    /// 1. invisible format characters are **skipped**, not tested — the
    ///    test walks outward past them to the next character that means
    ///    something (`is_transparent_format_char` in this module, and
    ///    U+00AD in particular);
    /// 2. **nothing at all** on a side is a boundary on that side — a hit
    ///    at the very first or very last character of the page's text is
    ///    as whole a word as one flanked by spaces;
    /// 3. "immediately outside" is measured across the **page**, not the
    ///    text run — see below, because this is the part that differs
    ///    from the obvious implementation.
    ///
    /// # Flanking characters are read across run boundaries
    ///
    /// The naive rule is that a match at the start or end of the run it
    /// was found in has a boundary there by definition. pdfcer does not do
    /// that, and the reason is in how extraction builds runs
    /// (`text_extract::layout`): a run is closed not only at a derived
    /// word space or line break, but also at **any change of
    /// marked-content context** — a different `/MCID`, or crossing into
    /// or out of an `/Artifact`. Neither of those is a space on the page.
    /// A producer that opens a new marked-content sequence in the middle
    /// of a word (styled fragments and tagged output both do) would hand
    /// the run-local rule two runs reading `Wa` and `ter`, and it would
    /// report `Wa` as a whole word — a **false positive**, and precisely
    /// the thing the operator switched the option on to eliminate.
    ///
    /// So the flanking test continues into the neighbouring runs of the
    /// same page, in page-content order, and stops at the first character
    /// that is not transparent. Derived word-space and line-break runs
    /// are ordinary runs holding `' '` and `'\n'`
    /// (`TextOrigin::DerivedWordSpace`/`DerivedLineBreak`), so genuine
    /// gaps still read as boundaries — they are simply read from the
    /// separator run rather than assumed from a run edge.
    ///
    /// The residual error is inverted, and that is the point: it is now a
    /// possible **false negative** (two runs that are far apart on the
    /// page with no derived separator between them would be read as
    /// adjacent), and for a filter whose entire job is to *exclude*
    /// partial-word hits, wrongly excluding is a strictly better failure
    /// than wrongly including.
    ///
    /// # What it still cannot do
    ///
    /// Matching itself remains **per run** — see
    /// [`EditSession::find_text`]'s own limits. Whole-word does not
    /// change that, so a needle split across two runs is still not found
    /// at all, with or without this option. That is Acrobat's failure
    /// too, verbatim: `find__match_semantics_and_scope.md` records the
    /// hyphenated line-wrap case as a *documented, still-open* Reader
    /// defect, and names cross-run stitching as the exceed-the-reference
    /// opportunity. Reading flanking characters across runs is a step
    /// toward that; it is not that.
    pub whole_word: bool,
    /// Which characters count as word characters when [`Self::whole_word`]
    /// is set. Default [`WordBoundary::Alphanumeric`].
    ///
    /// Ignored entirely when `whole_word` is `false`. It is a separate
    /// field rather than a payload on the flag so that a front end can
    /// remember the operator's choice of rule across toggles of the
    /// option itself — turning whole-word off and on again should not
    /// silently reset it to the default, which would be pdfcer discarding
    /// a setting the operator made.
    pub word_boundary: WordBoundary,
}

impl TextSearchOptions {
    /// Set [`Self::case_insensitive`], consuming and returning `self`.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_text_edit::search::TextSearchOptions;
    ///
    /// let options = TextSearchOptions::default().with_case_insensitive(true);
    /// assert!(options.case_insensitive);
    /// ```
    #[must_use]
    pub const fn with_case_insensitive(mut self, yes: bool) -> Self {
        self.case_insensitive = yes;
        self
    }

    /// Set [`Self::whole_word`], consuming and returning `self`.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_text_edit::search::TextSearchOptions;
    ///
    /// // The Find bar's two toggles are independent, as Reader's are.
    /// let options = TextSearchOptions::default()
    ///     .with_whole_word(true)
    ///     .with_case_insensitive(true);
    /// assert!(options.whole_word && options.case_insensitive);
    /// ```
    #[must_use]
    pub const fn with_whole_word(mut self, yes: bool) -> Self {
        self.whole_word = yes;
        self
    }

    /// Set [`Self::word_boundary`], consuming and returning `self`.
    ///
    /// Setting this does **not** imply [`Self::whole_word`]: choosing a
    /// rule and switching the option on are separate acts, and a caller
    /// that restores a remembered rule at startup is not asking for the
    /// option to be on.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_text_edit::search::{TextSearchOptions, WordBoundary};
    ///
    /// let options = TextSearchOptions::default().with_word_boundary(WordBoundary::NonSpace);
    /// assert_eq!(options.word_boundary, WordBoundary::NonSpace);
    /// assert!(!options.whole_word, "choosing a rule does not switch the option on");
    /// ```
    #[must_use]
    pub const fn with_word_boundary(mut self, rule: WordBoundary) -> Self {
        self.word_boundary = rule;
        self
    }

    /// Turn `#`/`?` wildcard matching on or off (see [`Self::wildcards`]).
    #[must_use]
    pub const fn with_wildcards(mut self, yes: bool) -> Self {
        self.wildcards = yes;
        self
    }

    /// The whole-word rule to apply, or `None` when the option is off.
    ///
    /// Collapsing the flag and the rule into one `Option` at the boundary
    /// of the scan makes "off" unrepresentable-as-a-rule inside it: the
    /// scan never has to remember to check the flag before consulting the
    /// rule, because with the option off there is no rule to consult.
    #[doc(hidden)]
    pub const fn boundary_rule(self) -> Option<WordBoundary> {
        if self.whole_word {
            Some(self.word_boundary)
        } else {
            None
        }
    }
}
