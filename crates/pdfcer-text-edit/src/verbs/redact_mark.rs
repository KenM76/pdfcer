//! Mark every text match for redaction: the engine behind the find-and-mark
//! verbs (ISO 32000-1 §12.5.6.23).

use crate::literal_find::{find_matches, find_pattern_matches};
use crate::scan::{TextScanFault, scan_text_matches};
use crate::search::{RedactionMarking, TextMatch, TextSearchOptions, WordBoundary};
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation};
use pdfcer_forms::annot_author::RedactAppearance;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_redact::quad_inset::inset_ends;
use pdfcer_redact::verbs::{MarkError, add_redaction};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::session::encryption_forbids;

/// Why marking text matches was refused. Workspace-internal: core maps each
/// variant onto its `EditError` twin.
#[derive(Debug, Clone)]
pub enum RedactMarkError {
    /// A document-wide gate refused (encryption, certification).
    Annot(AnnotEditError),
    /// The document's text could not be extracted.
    Scan(TextScanFault),
    /// Authoring a mark was refused.
    Mark(MarkError),
}

impl From<AnnotEditError> for RedactMarkError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<TextScanFault> for RedactMarkError {
    fn from(e: TextScanFault) -> Self {
        Self::Scan(e)
    }
}

impl From<MarkError> for RedactMarkError {
    fn from(e: MarkError) -> Self {
        Self::Mark(e)
    }
}

/// Shared engine for search/pattern redaction: extract the document's
/// text, run `matcher` over each glyph run, turn each match's glyph
/// geometry into a `/Redact` mark. The view borrow is released
/// before any mark is authored.
///
/// # SESSION READ, and why it has to be (Pass 17.1, decision 018 §8)
///
/// This extracted from `self.document()` — the BASE revision — until
/// Pass 17.1, and the page-index mismatch that created was a genuine
/// mis-targeting hazard, not just staleness:
///
/// - the page indices in `extracted.pages` were **base** page indices;
/// - `add_redaction`, immediately below, resolves its
///   `page_index` through `page_slots` — the **session** page
///   list.
///
/// Those two agree only while the session has not deleted, inserted or
/// reordered a page. After `delete_pages` or `reorder_pages`, a search
/// redaction would have placed its mark on a **different page than the
/// one holding the matched text** — silently, with correct-looking
/// geometry, on the operation whose entire purpose is removing content
/// the operator must not leak. Reading `self.view()` puts both sides in
/// the same page-index space by construction.
///
/// It also makes the search itself honest: text the operator typed this
/// session is findable, and text they deleted is not offered for
/// redaction.
///
/// `whole_word` is passed straight through to
/// [`scan_text_matches`] and is `None` for every caller that
/// predates the option — a redaction authored without it covers
/// exactly what it always covered.
pub fn author_text_matches<H, F>(
    host: &mut H,
    matcher: F,
    whole_word: Option<WordBoundary>,
    appearance: &RedactAppearance,
) -> Result<RedactionMarking, RedactMarkError>
where
    H: SessionHost + ?Sized,
    F: Fn(&str) -> Vec<(usize, usize)>,
{
    // R179: the two DOCUMENT-WIDE gates, hoisted ahead of the scan.
    //
    // `add_redaction` re-checks both, so this is not the thing that
    // enforces them — it is what makes the loop below *provably* safe
    // and the refusal cheap. Two distinct reasons, both load-bearing:
    //
    // 1. **The loop mutates and uses `?`.** That is the exact shape of
    //    the `import_form_data` defect (`b2574f6`): a call that reports
    //    failure having already changed the document. It is harmless
    //    *here* only because every reachable failure is document-wide —
    //    `spec.quads` is always `vec![quad]` so `EmptyGeometry` cannot
    //    fire, and `page_index` comes from the scan so `PageOutOfRange`
    //    cannot either — meaning `add_redaction` fails on the FIRST
    //    iteration or never, and a partial mark set is unreachable.
    //    That argument depends on facts outside this function. Checking
    //    the gates here makes it hold locally instead: whatever
    //    per-entry errors `add_redaction` may grow later, the ones that
    //    exist today are already excluded before the first mutation.
    //
    // 2. **A refusal should not cost a full-document text extraction.**
    //    Without this, `mark_redactions_by_search` on an encrypted file
    //    extracts and scans every page, then throws all of it away at
    //    the first `add_redaction`. On a large document that is a long
    //    stall with no output — the worst shape of "no" there is.
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    check_certification_for_annotation(host.core())?;

    // The SCAN is `scan_text_matches` — shared with `find_text`, which
    // wants exactly this and mutates nothing. Two copies of
    // glyph-span-to-quad geometry would drift, and the way they would
    // drift is the worst possible: a redaction covering a slightly
    // different box than the search that found it.
    // `Pass 127.1`: the diagnostics are no longer dropped here.
    //
    // The comment this replaces said the drop was deliberate and that
    // wiring it through was "a separate, operator-facing change". It was
    // right about that, and this is that change — the drop lasted one
    // Pass. Recorded rather than silently removed, because the interval
    // between "we know this is missing" and "it is missing" is exactly
    // where a disclosure stops happening.
    let found = scan_text_matches(&host.core().view(), &matcher, whole_word)?;
    let matches: Vec<TextMatch> = found.matches;

    let mut created = Vec::with_capacity(matches.len());
    for m in matches {
        // The appearance is the CALLER's, not this function's. It used
        // to be hard-coded here, which meant every operator choice on
        // the find-and-mark path was discarded before it reached a
        // file.
        let spec = appearance.to_spec(vec![inset_ends(m.quad)]);
        created.push(add_redaction(host, m.page_index, &spec)?);
    }
    Ok(RedactionMarking {
        created,
        diagnostics: found.diagnostics,
    })
}

/// Mark every literal occurrence of `query` for redaction, honouring the
/// case and whole-word choices in `options`. An empty `query` marks nothing.
///
/// # Errors
///
/// As [`author_text_matches`].
pub fn mark_by_search<H>(
    host: &mut H,
    query: &str,
    options: &TextSearchOptions,
    appearance: &RedactAppearance,
) -> Result<RedactionMarking, RedactMarkError>
where
    H: SessionHost + ?Sized,
{
    if query.is_empty() {
        return Ok(RedactionMarking::default());
    }
    let case_insensitive = options.case_insensitive;
    author_text_matches(
        host,
        |text| find_matches(text, query, case_insensitive),
        options.boundary_rule(),
        appearance,
    )
}

/// Mark every match of the wildcard `pattern` for redaction. An empty
/// `pattern` marks nothing.
///
/// No whole-word option is offered on the pattern route: nothing calls for
/// it, and the plumbing is generic over the rule if a caller ever does.
///
/// # Errors
///
/// As [`author_text_matches`].
pub fn mark_by_pattern<H>(
    host: &mut H,
    pattern: &str,
    case_insensitive: bool,
    appearance: &RedactAppearance,
) -> Result<RedactionMarking, RedactMarkError>
where
    H: SessionHost + ?Sized,
{
    if pattern.is_empty() {
        return Ok(RedactionMarking::default());
    }
    author_text_matches(
        host,
        |text| find_pattern_matches(text, pattern, case_insensitive),
        None,
        appearance,
    )
}
