//! The redaction handle's search verbs, generic over the session host:
//! `pdfcer_core::edit::RedactionsMut` wraps this over `EditSession`.
//!
//! Marking and applying live on the handle in
//! `pdfcer_redact::verbs::redact_handle`; this wrapper adds the verbs that
//! need the text extractor, which depends on `pdfcer-redact`.

use crate::search::{RedactionMarking, TextSearchOptions};
use crate::verbs::redact_mark::RedactMarkError;
use pdfcer_forms::annot_author::RedactAppearance;
use pdfcer_model::object::ObjId;
use pdfcer_redact::verbs::redact_handle::{RedactHost, RedactionsMut as Handle};

/// Redaction edits over a mutable borrow of the host, with the search and
/// pattern marking verbs; dereferences to the generic redaction handle.
#[derive(Debug)]
pub struct RedactionsMut<'a, H> {
    inner: Handle<'a, H>,
}

impl<'a, H> RedactionsMut<'a, H> {
    /// The redaction edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self {
            inner: Handle::new(session),
        }
    }
}

impl<'a, H> std::ops::Deref for RedactionsMut<'a, H> {
    type Target = Handle<'a, H>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<H> std::ops::DerefMut for RedactionsMut<'_, H> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl<H> RedactionsMut<'_, H>
where
    H: RedactHost,
    H::Error: From<RedactMarkError>,
{
    /// Mark every occurrence of `query` in the document's extracted text
    /// for redaction (search-and-redact). Returns the created
    /// `/Redact` mark ids.
    ///
    /// This is the fuzzy-never-sneaky search half: it authors reviewable
    /// marks over the matched glyphs, never a silent removal. The match
    /// geometry comes from the Pass-4 per-glyph extraction, so a match is
    /// covered exactly where its glyphs sit on the page.
    ///
    /// # Errors
    ///
    /// `EditError::TextExtraction` if the document's text cannot be
    /// extracted, plus the guards of `redaction_mut().add_redaction`.
    pub fn mark_redactions_by_search(
        &mut self,
        query: &str,
        case_insensitive: bool,
    ) -> Result<Vec<ObjId>, H::Error> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        self.mark_redactions_by_search_with(
            query,
            &TextSearchOptions::default().with_case_insensitive(case_insensitive),
        )
    }

    /// `redaction_mut().mark_redactions_by_search`, with the full
    /// [`TextSearchOptions`] — whole-word matching in particular.
    ///
    /// # Why the options are shared with Find
    ///
    /// "Redact every hit" next to a Find bar must agree with Find about
    /// which hits exist; a mark set larger than what was shown is not
    /// cosmetic on an irreversible removal.
    ///
    /// # This is still literal matching
    ///
    /// Like `redaction_mut().mark_redactions_by_search` and unlike
    /// `text_mut().find_text`, `query` is taken **literally**: `#`
    /// and `?` are ordinary characters here.
    /// `redaction_mut().mark_redactions_by_pattern` is the wildcard verb.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn mark_redactions_by_search_with(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
    ) -> Result<Vec<ObjId>, H::Error> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        self.mark_redactions_by_search_styled(
            query,
            options,
            &RedactAppearance::default(),
        )
    }

    /// `redaction_mut().mark_redactions_by_search_with`, with the mark
    /// APPEARANCE the operator chose.
    ///
    /// The appearance is an explicit parameter rather than session state
    /// on purpose: a `set_default_redaction_appearance` would make the
    /// result of this call depend on an earlier call the reader cannot see,
    /// on the feature where "why is this mark not what I chose?" is the
    /// expensive question.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn mark_redactions_by_search_styled(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
        appearance: &RedactAppearance,
    ) -> Result<Vec<ObjId>, H::Error> {
        let this = &mut *self.inner.session;
        Ok(
            crate::verbs::redact_mark::mark_by_search(this, query, options, appearance)?
                .created,
        )
    }

    /// `redaction_mut().mark_redactions_by_search_with`, **plus what the scan
    /// could not read** — the annotations created and the extraction
    /// diagnostics together, in one [`RedactionMarking`].
    ///
    /// # USE THIS ONE FOR ANY OPERATOR-FACING REDACTION
    ///
    /// The sibling verbs return `Vec<ObjId>`, and an empty one has two causes
    /// with a single appearance: **the term is not in the document**, or
    /// **the document's text was never recoverable as Unicode**, so no term
    /// could ever have matched it.
    ///
    /// For a search that ambiguity is an annoyance. For a redaction it is a
    /// safety failure, and it fails in the direction nobody catches: the
    /// operator asked for every occurrence of a name to be removed, the run
    /// reported success, and the document still contains it.
    ///
    /// The populations are named, not hypothetical, and both **render
    /// perfectly** — which is what makes the failure invisible.
    /// `TextDiagnostics::type3_fonts_without_to_unicode` is a Type 3 font
    /// whose glyphs are content streams named by arbitrary `/CharProcs` keys
    /// (§9.6.5), so without a `/ToUnicode` CMap there is no route to Unicode
    /// at all. `TextDiagnostics::identity_fonts_without_to_unicode` is the
    /// composite twin. `TextDiagnostics::ladder_failures` is the per-code
    /// total across every cause.
    ///
    /// # What this does NOT protect against, stated so it is not over-read
    ///
    /// Redaction covers **what the search found**, which is not
    /// necessarily what a reader can see. A scanned page is an image; only
    /// its OCR layer is searchable, and an OCR layer is a *guess* about the
    /// ink. A term the recogniser misread is a term this verb cannot mark,
    /// and no diagnostic here will say so — the layer looks complete because
    /// it is complete, just wrong. Marking by search over a scan is
    /// assistance, never a guarantee, and a shell should say that where the
    /// operator chooses the method.
    ///
    /// Nothing here changes what `redaction_mut().apply_redactions` then does.
    /// This is about which marks exist, not about how thoroughly a mark is
    /// honoured.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use pdfcer_core::{edit::{EditSession, TextSearchOptions}};
    /// # use pdfcer_model::document::Document;
    /// # fn demo(doc: Document) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let marked = session
    ///     .redaction_mut()
    ///     .search_and_mark_redactions("Ackerman", &TextSearchOptions::default())?;
    ///
    /// if marked.created.is_empty() && marked.diagnostics.ladder_failures > 0 {
    ///     // NOT "the name is absent". Some of this document's text could not
    ///     // be read at all, so nothing could have matched it there.
    ///     eprintln!(
    ///         "marked nothing, but {} character(s) were unreadable — do not \
    ///          treat this document as cleared",
    ///         marked.diagnostics.ladder_failures
    ///     );
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn search_and_mark_redactions(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
    ) -> Result<RedactionMarking, H::Error> {
        self.search_and_mark_redactions_styled(
            query,
            options,
            &RedactAppearance::default(),
        )
    }

    /// `redaction_mut().search_and_mark_redactions` with an explicit mark
    /// appearance.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn search_and_mark_redactions_styled(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
        appearance: &RedactAppearance,
    ) -> Result<RedactionMarking, H::Error> {
        let this = &mut *self.inner.session;
        Ok(crate::verbs::redact_mark::mark_by_search(
            this, query, options, appearance,
        )?)
    }

    /// Mark every match of a simple pattern for redaction. In the
    /// pattern, `#` matches any ASCII digit, `?` matches any single
    /// character, and every other character is a literal (case-insensitive
    /// when requested). Example: `###-##-####` marks US-SSN-shaped runs.
    ///
    /// The fuzzy-never-sneaky sibling of
    /// `redaction_mut().mark_redactions_by_search`: it authors reviewable
    /// marks, never a silent removal.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn mark_redactions_by_pattern(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
    ) -> Result<Vec<ObjId>, H::Error> {
        if pattern.is_empty() {
            return Ok(Vec::new());
        }
        self.mark_redactions_by_pattern_styled(
            pattern,
            case_insensitive,
            &RedactAppearance::default(),
        )
    }

    /// `redaction_mut().mark_redactions_by_pattern`, with the mark
    /// APPEARANCE the operator chose. See
    /// `redaction_mut().mark_redactions_by_search_styled` for why the
    /// appearance is a parameter.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn mark_redactions_by_pattern_styled(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
        appearance: &RedactAppearance,
    ) -> Result<Vec<ObjId>, H::Error> {
        if pattern.is_empty() {
            return Ok(Vec::new());
        }
        self.search_and_mark_redactions_by_pattern_styled(pattern, case_insensitive, appearance)
            .map(|m| m.created)
    }

    /// `redaction_mut().mark_redactions_by_pattern` **plus what the extractor
    /// could not read** — the annotations created and the extraction
    /// diagnostics together, in one [`RedactionMarking`].
    ///
    /// # USE THIS ONE FOR ANY OPERATOR-FACING PATTERN REDACTION
    ///
    /// `Self::search_and_mark_redactions`'s argument applies, more so:
    /// wildcards are reached for to clean structured confidential material.
    /// An absent diagnostic is not zero — a shell that shows an unreadable-
    /// font count must take it from this verb, not default it.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn search_and_mark_redactions_by_pattern(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
    ) -> Result<RedactionMarking, H::Error> {
        self.search_and_mark_redactions_by_pattern_styled(
                pattern,
                case_insensitive,
                &RedactAppearance::default(),
            )
    }

    /// `redaction_mut().search_and_mark_redactions_by_pattern` with an explicit
    /// mark appearance.
    ///
    /// This is the verb the other three pattern entry points delegate to, so
    /// the diagnostics are computed once and discarded only by callers that
    /// asked for the `Vec<ObjId>` shape.
    ///
    /// # Errors
    ///
    /// As `redaction_mut().mark_redactions_by_search`.
    pub fn search_and_mark_redactions_by_pattern_styled(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
        appearance: &RedactAppearance,
    ) -> Result<RedactionMarking, H::Error> {
        let this = &mut *self.inner.session;
        Ok(crate::verbs::redact_mark::mark_by_pattern(
            this,
            pattern,
            case_insensitive,
            appearance,
        )?)
    }
}
