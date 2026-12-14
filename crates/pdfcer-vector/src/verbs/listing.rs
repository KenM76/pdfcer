//! A page's objects.

use std::sync::Arc;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::surgery::page_objects;
use crate::PageObjects;

/// The page's vector objects as the session currently has them, memoised by
/// the host.
///
/// # Errors
///
/// The page is missing, has no content, or its content cannot be decoded.
pub fn list_page_objects<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
) -> Result<Arc<PageObjects>, ObjectEditError> {
    page_objects(host, page_index)
}
