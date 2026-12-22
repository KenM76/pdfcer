//! The per-session memo of a page's decoded content and decomposition, keyed
//! on everything the decomposition is a function of, and resumable when only
//! later `/Contents` streams changed.
//!
//! `pdfcer-core`'s `EditSession` owns one [`PageMemo`] and feeds it the
//! session core; the memo never reads the base document directly, so it is
//! always the page as the session has it.

use pdfcer_model::content::{ContentError, ContentStream};
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_model::span::ByteSpan;
use pdfcer_session::session::SessionCore;
use std::sync::Arc;

use crate::PageObjects;

mod build;

/// One memoised page decode + decomposition (`Pass 181.0`).
///
/// See `EditSession::page_objects` for what it is worth and why the key is
/// a span rather than a digest of the content.
#[derive(Debug)]
pub(crate) struct PageObjectsCache {
    /// Everything the PAGE-level decomposition depends on. See
    /// [`PageModelKey`].
    key: PageModelKey,
    /// Every form XObject the model descended into, with its staged span at
    /// fill time (`Pass 188.0`).
    ///
    /// Kept beside the key rather than inside it because it cannot be computed
    /// before the decomposition: which forms a page reaches is an OUTPUT of
    /// the walk, not an input to it. So the lookup compares the key first and
    /// then re-reads these ids -- which is exact, because a fill that reached
    /// a different set of forms must have had a different key to begin with.
    ///
    /// Without this, editing a form stream leaves the page key untouched (the
    /// page's `/Contents`, `/Resources` and dictionary are all unchanged) and
    /// the memo serves the pre-edit model straight back. The verbs then
    /// address objects by index into a model of the document as it was before
    /// their own edit -- and every one of the six form verbs returned `Ok`
    /// while the model said nothing had happened.
    forms: Vec<(ObjId, Option<ByteSpan>)>,
    /// The decoded content — the expensive half, cached so a hit does not
    /// repeat the flate decode.
    stream: Arc<ContentStream>,
    /// The decomposition of that content.
    objects: Arc<PageObjects>,
    /// Where a later fill may resume instead of starting over.
    resume: build::PageModelResume,
}

/// **What a page's decomposition is a function of**, captured cheaply enough
/// to compare on every call (`Pass 186.0`).
///
/// # Why this is not just the first content stream's staged span
///
/// It was, and that was wrong in a way nothing reported. The old key was
/// `(content_id, staged span of content_id)`, on the reasoning that the only
/// thing that could change a page's model was a rewrite of its content
/// object. `EditSession::add_image` disproves it: it appends a **new**
/// content stream and adds an `/XObject` resource, touching neither
/// `content_id` nor its span. The memo therefore served the pre-insert model
/// back to every caller — including the editing verbs, which address objects
/// by INDEX into that model. A stale index is not a stale answer; it is an
/// edit applied to the wrong object.
///
/// So the key is the whole dependency set:
///
/// - **`page_id`** — two pages can share a first content object (a template
///   page invoked twice), and their `/Resources` need not agree.
/// - **`contents`** — every `/Contents` entry with its staged span, in
///   order. Catches a rewrite, an append, a removal and a reorder. `None` is
///   "this object is the base document's", which is immutable by definition.
/// - **`resources`** — the page's effective `/Resources`, because that is
///   what resolves an `XObject`'s `Do` and a font's `Tf`. Adding an
///   `/XObject` entry changes the model without changing a single byte of
///   content.
///
/// # Cost
///
/// One `Dict` clone and a short `Vec` per cache fill, and an `==` per lookup.
/// The thing being avoided is a flate decode plus a full decomposition —
/// measured at 292 ms and 482 ms respectively on a 130k-object CAD drawing
/// — so the comparison is three orders of magnitude cheaper than the miss it
/// prevents. A page's `/Resources` is a handful of name→reference entries
/// even on that drawing; the 130k objects live in the content stream, which
/// this never touches.
#[derive(Debug, Clone, PartialEq)]
pub struct PageModelKey {
    /// The page object itself.
    page_id: ObjId,
    /// Each `/Contents` entry and its staged span (`None` = base, immutable).
    contents: Vec<(ObjId, Option<ByteSpan>)>,
    /// The page's effective `/Resources` as this session has them.
    resources: Dict,
}

impl PageModelKey {
    /// A 64-bit FNV-1a digest of this key PLUS the descended-form set, for
    /// `EditSession::page_content_generation`.
    ///
    /// # Why it hashes the `Debug` rendering rather than walking the fields
    ///
    /// The property that has to hold is **`a == b` implies
    /// `a.fingerprint() == b.fingerprint()`**, and the cheapest way to
    /// guarantee it is to derive both from the same structural description.
    /// `PartialEq` here is `derive`d, and [`Dict`] is a `Vec`-backed,
    /// order-preserving type whose `PartialEq` is therefore order-sensitive
    /// in exactly the way its `Debug` is — so the two agree by construction.
    /// A hand-written field walk would be a *second* definition of equality,
    /// and the failure mode of the two drifting is a fingerprint that says
    /// "unchanged" about a page that changed, which is the one answer this
    /// must never give.
    ///
    /// It allocates nothing: [`FnvWriter`] implements [`std::fmt::Write`], so
    /// the formatter's output is consumed byte by byte and never assembled
    /// into a `String`.
    ///
    /// FNV-1a rather than `DefaultHasher` because `DefaultHasher`'s output is
    /// explicitly not guaranteed stable across Rust releases, and a shell
    /// comparing this number across a rebuild deserves better than a silent
    /// change of meaning. It is **not** a cryptographic digest and is not
    /// used as one.
    /// The digest, folding in the DESCENDED-FORM set the walk found
    /// (`Pass 197.0`).
    ///
    /// # Why the forms cannot simply live in the key
    ///
    /// For the reason [`PageObjectsCache::forms`] gives: which forms a page
    /// reaches is an OUTPUT of the decomposition, not an input to it, so it
    /// cannot be computed before the walk that finds it. The internal memo
    /// handles that by comparing the key and then re-reading the form spans
    /// separately.
    ///
    /// # And why the PUBLISHED number has to fold them in anyway
    ///
    /// Because a caller has only the number. `Pass 188.0` gave the memo its
    /// form check and left `page_content_generation` publishing the key alone,
    /// so the crate's own staleness test became STRICTLY STRONGER than the one
    /// it hands out. Measured and reported by the consuming shell: an edit
    /// inside a form XObject rewrote an invocation and the number did not move,
    /// so a cache keyed on it served a stale model -- and `PageObjects`
    /// addresses content by INDEX, which is the silent-corruption shape.
    ///
    /// A fix applied to one route is not a fix to the other. The memo was
    /// repaired; the accessor that publishes the same judgement was not.
    pub(crate) fn fingerprint_with_forms(&self, forms: &[(ObjId, Option<ByteSpan>)]) -> u64 {
        use std::fmt::Write as _;
        let mut w = FnvWriter(0xcbf2_9ce4_8422_2325);
        // Infallible: `FnvWriter::write_str` never returns `Err`.
        let _ = write!(w, "{self:?}");
        // Same construction as above -- digest the `Debug` rendering, so
        // equality and the digest cannot drift apart.
        let _ = write!(w, "{forms:?}");
        w.0
    }
}

/// A [`std::fmt::Write`] sink that folds every byte into an FNV-1a hash.
///
/// Exists so [`PageModelKey::fingerprint`] can digest a `Debug` rendering
/// without materialising it — a page's `/Resources` on a large drawing is a
/// few kilobytes of text that would otherwise be allocated and thrown away on
/// every call, and a front end may call it once per frame.
struct FnvWriter(u64);

impl std::fmt::Write for FnvWriter {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for b in s.as_bytes() {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Ok(())
    }
}

/// The staged span of `id` when the session has rewritten it, `None` when the
/// object is still the base document's and therefore immutable.
///
/// One definition, used by both halves of the decomposition memo: the page's
/// `/Contents` entries and the forms it paints. Two spellings of "has this
/// stream changed" is how the two halves come to disagree.
fn staged_span(core: &SessionCore, id: ObjId) -> Option<ByteSpan> {
    match core.state.get(&id) {
        Some(Object::Stream(st)) => Some(st.data_span),
        _ => None,
    }
}

impl PageModelKey {
    /// The dependency set a page's decomposition is a function of, built from
    /// the SESSION's view of the page.
    ///
    /// `page` must come from the session's page list; a base-derived page
    /// would key the cache to the file on disk.
    #[must_use]
    pub fn of(core: &SessionCore, page: &Page) -> Self {
        Self {
            page_id: page.id,
            contents: page
                .contents
                .iter()
                .map(|id| (*id, staged_span(core, *id)))
                .collect(),
            resources: page.resources.clone(),
        }
    }
}

/// The session's page-model memo: one entry, the page last decomposed.
#[derive(Debug, Default)]
pub struct PageMemo {
    cache: Option<PageObjectsCache>,
}

/// A page's decoded content and its decomposition.
pub type PageModel = (Arc<ContentStream>, Arc<PageObjects>);

impl PageMemo {
    /// Forget the entry (after the session's history is replaced).
    pub fn clear(&mut self) {
        self.cache = None;
    }

    /// The decoded content cached for exactly `key`, if that is the entry.
    #[must_use]
    pub fn stream_for(&self, key: &PageModelKey) -> Option<Arc<ContentStream>> {
        match &self.cache {
            Some(c) if c.key == *key => Some(Arc::clone(&c.stream)),
            _ => None,
        }
    }

    /// The page's content and decomposition through the memo.
    ///
    /// A second implementation of this would be a second answer to "is the
    /// cached model current", and the two would eventually disagree: for a
    /// cache keyed to object INDICES, an edit addressing the wrong objects.
    ///
    /// # Errors
    ///
    /// The content error when the page's content cannot be decoded.
    pub fn content_and_objects(
        &mut self,
        core: &SessionCore,
        page: &Page,
    ) -> Result<PageModel, ContentError> {
        // The key, computed WITHOUT decoding anything; see `PageModelKey`.
        let key = PageModelKey::of(core, page);
        if let Some(c) = &self.cache
            && c.key == key
            && c.forms
                .iter()
                .all(|(id, span)| staged_span(core, *id) == *span)
        {
            return Ok((Arc::clone(&c.stream), Arc::clone(&c.objects)));
        }
        // The SESSION view throughout: `add_image`/`add_text` rewrite
        // `/Resources` to name objects that live only in the overlay, and a
        // base resolver would drop their `Do` from the model. Leaves are
        // collected too, so this is the model `decompose_page` returns, not
        // that model minus every form's contents. After an edit confined to
        // later `/Contents` streams the walk resumes where they begin
        // (`build.rs`).
        let (stream, objects, resume) = self.build(core, page, &key)?;
        // Which forms the walk actually reached, taken from its OUTPUT.
        // `containment` names every form above a leaf, so the union over all
        // leaves is exactly the set whose bytes this model depends on.
        let mut form_ids: Vec<ObjId> = objects
            .leaves
            .iter()
            .flat_map(|l| l.containment.iter().copied())
            .collect();
        form_ids.sort_unstable();
        form_ids.dedup();
        let forms = form_ids
            .into_iter()
            .map(|id| (id, staged_span(core, id)))
            .collect();
        self.cache = Some(PageObjectsCache {
            key,
            forms,
            stream: Arc::clone(&stream),
            objects: Arc::clone(&objects),
            resume,
        });
        Ok((stream, objects))
    }

    /// A cheap number that changes whenever the page's drawable content
    /// changes: the FNV-1a digest of the page's key plus the descended-form
    /// set the memoised walk found.
    ///
    /// A page whose content will not decode has no model to be stale against,
    /// so the decode error is discarded and the digest is of the key alone.
    pub fn generation(&mut self, core: &SessionCore, page: &Page) -> u64 {
        let _ = self.content_and_objects(core, page);
        let key = PageModelKey::of(core, page);
        // Only THIS page's forms: the memo holds one entry, so a failed walk
        // can leave another page's entry in it.
        let forms = self
            .cache
            .as_ref()
            .filter(|c| c.key == key)
            .map(|c| c.forms.clone())
            .unwrap_or_default();
        key.fingerprint_with_forms(&forms)
    }
}
