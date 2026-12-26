//! The deprecated forwarder for `clear_page_content`.

use super::{EditError, EditSession};

impl EditSession {
    /// Moved: [`PageOpsMut::clear_page_content`](crate::edit::PageOpsMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.page_ops_mut().clear_page_content(..); forwarder: gui"
    )]
    pub fn clear_page_content(
        &mut self,
        keep_annotation: impl Fn(&[u8]) -> bool,
    ) -> Result<usize, EditError> {
        self.page_ops_mut().clear_page_content(keep_annotation)
    }
}
