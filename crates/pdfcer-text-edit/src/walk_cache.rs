//! The memoised text-edit record walk of one page.

use std::sync::{Arc, Mutex, PoisonError};

use pdfcer_model::content::ContentStream;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::Page;
use pdfcer_session::session::SessionCore;
use pdfcer_vector::page_memo::{PageMemo, PageModelKey};

use crate::edit::{EditError, OpRec, walk_records};
use crate::walk_deps::text_walk_deps;

/// The last page walked.
///
/// The records depend on the page's content bytes and resources (the
/// [`PageModelKey`]) and on every font and property-list object those
/// resources reach: a font's widths and `/ToUnicode` are baked into each
/// record. `deps` holds the session's CURRENT value of each such object, `None`
/// for one no edit has touched, so an in-place change to any of them misses.
/// The keys are spans and values, never a counter a mutation site would have
/// to remember to bump.
pub struct TextWalkCache {
    key: PageModelKey,
    deps: Vec<(ObjId, Option<Object>)>,
    stream: Arc<ContentStream>,
    recs: Arc<Vec<OpRec>>,
}

impl std::fmt::Debug for TextWalkCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextWalkCache")
            .field("key", &self.key)
            .field("deps", &self.deps.len())
            .field("records", &self.recs.len())
            .finish_non_exhaustive()
    }
}

/// A page's decoded content and its text-edit operator records, memoised in
/// `cache`. Reuses `memo`'s decode when it is current for the page.
///
/// The content is read through the session view, so a stream appended this
/// session (image, paste, flatten, text) is seen before any save; `page` must
/// be an overlay-derived page (`EditSession::pages`), or its `/Contents` list
/// is the base's and the appended stream is lost.
///
/// # Errors
///
/// [`EditError::Content`] when the page's content does not decode.
pub fn page_text_walk(
    core: &SessionCore,
    memo: &PageMemo,
    cache: &Mutex<Option<TextWalkCache>>,
    page: &Page,
) -> Result<(Arc<ContentStream>, Arc<Vec<OpRec>>), EditError> {
    let key = PageModelKey::of(core, page);
    let deps = text_walk_deps(core, &page.resources);
    {
        let slot = cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(c) = slot.as_ref()
            && c.key == key
            && c.deps == deps
        {
            return Ok((Arc::clone(&c.stream), Arc::clone(&c.recs)));
        }
    }
    let view = core.view();
    let stream = match memo.stream_for(&key) {
        Some(s) => s,
        None => Arc::new(ContentStream::from_page(&view, page).map_err(EditError::Content)?),
    };
    let recs = Arc::new(walk_records(&view, &page.resources, &stream));
    *cache.lock().unwrap_or_else(PoisonError::into_inner) = Some(TextWalkCache {
        key,
        deps,
        stream: Arc::clone(&stream),
        recs: Arc::clone(&recs),
    });
    Ok((stream, recs))
}
