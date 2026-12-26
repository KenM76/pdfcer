//! What a page's content carries beyond its objects: hand-signature tags and
//! the content-change digest.

use super::*;
use crate::hand_sig::{HandSignatureMark, marks_in};
use crate::verbs::surgery::page_at;

impl<H: ObjectsHost> ObjectsMut<'_, H> {
    /// The hand signatures still painting on page `page_index` in the edited
    /// state, in content order ([`crate::hand_sig`]).
    ///
    /// A page with no content has none. A field signed by more than one verb
    /// call, or by one call that wrote several streams, appears once per
    /// sequence.
    ///
    /// # Errors
    ///
    /// `PageOutOfRange` for an unknown page; `VectorEditContent` if the
    /// content cannot be decoded.
    pub fn hand_signatures(
        &mut self,
        page_index: usize,
    ) -> Result<Vec<HandSignatureMark>, H::Error> {
        let page = page_at(self.session.core(), page_index)?;
        if page.contents.is_empty() {
            return Ok(Vec::new());
        }
        let (stream, objects) = self
            .session
            .page_content_and_objects(&page)
            .map_err(ObjectEditError::VectorEditContent)?;
        Ok(marks_in(&stream, &objects))
    }

    /// **A cheap number that changes whenever a page's drawable content
    /// changes**, so a front end can tell that its own decomposition has gone
    /// stale without paying for a second one.
    ///
    /// A 64-bit FNV-1a hash of the [`PageModelKey`](crate::page_memo::PageModelKey)
    /// the decomposition cache is keyed on (the page's identity, every
    /// `/Contents` entry with its staged span, the effective `/Resources`)
    /// plus the descended-form set the key cannot contain, so an edit inside a
    /// form XObject changes it.
    ///
    /// - Not a content digest: two different pages can collide. It answers
    ///   "has this page's model changed since I last looked".
    /// - Not stable across sessions or saves: compare it only against a value
    ///   from the same session.
    /// - It can change on an edit that does not change the picture; a false
    ///   "changed" costs a redundant re-decomposition.
    /// - Annotations are addressed by id, never by index, so it says nothing
    ///   about them.
    ///
    /// # Errors
    ///
    /// `PageOutOfRange` for an index outside the document as this session has
    /// it.
    pub fn page_content_generation(&mut self, page_index: usize) -> Result<u64, H::Error> {
        let page = page_at(self.session.core(), page_index)?;
        Ok(self.session.page_generation(&page))
    }
}
