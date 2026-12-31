//! `ObjectSource`: the read surface a page renderer needs, over any
//! [`ObjectGraph`].
//!
//! A renderer asks a document six things: resolve a reference, list the
//! pages with their inherited attributes, get a page's content bytes,
//! decode a stream through its filters, and look up a named resource.
//! [`ObjectGraph`] already answers the first (it is the one trait every
//! view implements); this trait adds the rest as provided methods, with a
//! blanket implementation, so there is exactly one definition of each.
//!
//! **Implementing it for another object model.** Implement
//! [`ObjectGraph`]: [`value`](ObjectGraph::value),
//! [`trailer_entry`](ObjectGraph::trailer_entry) and
//! [`stream_raw`](ObjectGraph::stream_raw), the last returning a stream's
//! still-encoded bytes. `ObjectSource` then comes for free. A model that
//! holds streams already decoded returns those bytes from `stream_raw` and
//! omits `/Filter` from the stream dictionary.
//!
//! # Spec basis
//!
//! - ISO 32000-2 §7.7.3.4: `Resources`, `MediaBox`, `CropBox` and `Rotate`
//!   are inherited from the nearest ancestor that has them
//!   ([`page_tree::pages_in`], which also carries the depth and cycle guards).
//! - §14.11.2 Table 31: `UserUnit` is a page entry and is not inherited.
//! - §7.8.2: a `/Contents` array is one stream split at token boundaries.
//! - §7.8.3 Table 34: the named-resource categories.
//! - §7.3.10: a dangling reference resolves to `null`.

use crate::filters::{self, FilterError};
use crate::graph::ObjectGraph;
use crate::object::{Dict, Object, Stream};
use crate::page_tree::{self, Page, PageTreeError};

/// Why [`ObjectSource`] could not produce a stream's bytes.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SourceError {
    /// The source holds no bytes for this stream
    /// ([`ObjectGraph::stream_raw`] returned `None`).
    #[error("stream data is not available")]
    MissingData,
    /// A `/Contents` entry is not a stream.
    #[error("page Contents object is not a stream")]
    NotAStream,
    /// The stream's filter chain failed.
    #[error("stream decode failed: {0}")]
    Filter(#[from] FilterError),
}

/// A category of named resource in a resource dictionary (§7.8.3 Table 34).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum ResourceCategory {
    /// `/ExtGState`: graphics state parameter dictionaries.
    ExtGState,
    /// `/ColorSpace`: colour spaces.
    ColorSpace,
    /// `/Pattern`: patterns.
    Pattern,
    /// `/Shading`: shadings.
    Shading,
    /// `/XObject`: external objects (images and forms).
    XObject,
    /// `/Font`: fonts.
    Font,
    /// `/Properties`: marked-content property lists.
    Properties,
}

impl ResourceCategory {
    /// The resource-dictionary key for this category, e.g. `b"XObject"`.
    #[must_use]
    pub const fn as_key(self) -> &'static [u8] {
        match self {
            Self::ExtGState => b"ExtGState",
            Self::ColorSpace => b"ColorSpace",
            Self::Pattern => b"Pattern",
            Self::Shading => b"Shading",
            Self::XObject => b"XObject",
            Self::Font => b"Font",
            Self::Properties => b"Properties",
        }
    }
}

/// The read surface a page renderer needs. Implemented for every
/// [`ObjectGraph`]; see the module docs for implementing it on another
/// object model.
///
/// # Examples
///
/// ```
/// use pdfcer_model::document::Document;
/// use pdfcer_model::source::ObjectSource;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let doc = Document::from_bytes(
///     include_bytes!("../../../fixtures/synthetic/hello.pdf").to_vec(),
/// )?;
/// let page = doc.page_list()?.remove(0);
/// let content = doc.page_content(&page)?;
/// assert!(!content.is_empty());
/// # Ok(())
/// # }
/// ```
pub trait ObjectSource: ObjectGraph {
    /// Every page in document order, with inherited attributes resolved
    /// (§7.7.3.4).
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] when there is no page tree, it has a cycle, or it
    /// exceeds [`page_tree::MAX_TREE_NODES`] / [`page_tree::MAX_PAGES`].
    fn page_list(&self) -> Result<Vec<Page>, PageTreeError> {
        page_tree::pages_in(self)
    }

    /// A stream's bytes with its `/Filter` chain applied.
    ///
    /// # Errors
    ///
    /// [`SourceError::MissingData`] when the source has no bytes for the
    /// stream; [`SourceError::Filter`] when a filter fails.
    fn decoded_stream(&self, stream: &Stream) -> Result<Vec<u8>, SourceError> {
        let raw = self.stream_raw(stream).ok_or(SourceError::MissingData)?;
        let dict = filters::with_direct_filter_entries(self, &stream.dict);
        Ok(filters::decode_stream(&dict, raw)?)
    }

    /// A page's content streams, decoded and concatenated (§7.8.2).
    ///
    /// A `\n` separates two streams only where the later one is non-empty,
    /// so a page whose extra streams were emptied re-reads byte-identical.
    ///
    /// # Errors
    ///
    /// [`SourceError::NotAStream`] when a `/Contents` entry is missing or
    /// not a stream, [`SourceError::MissingData`] / [`SourceError::Filter`]
    /// as for [`decoded_stream`](Self::decoded_stream).
    fn page_content(&self, page: &Page) -> Result<Vec<u8>, SourceError> {
        let mut buf = Vec::new();
        for (i, id) in page.contents.iter().enumerate() {
            let Some(Object::Stream(stream)) = self.value(*id) else {
                return Err(SourceError::NotAStream);
            };
            let decoded = self.decoded_stream(stream)?;
            if i > 0 && !decoded.is_empty() {
                buf.push(b'\n');
            }
            buf.extend_from_slice(&decoded);
        }
        Ok(buf)
    }

    /// The entry named `name` in `resources`' `category` subdictionary,
    /// **unresolved**, so a caller can read an indirect reference's
    /// identity. The subdictionary itself may be indirect.
    fn resource_entry<'a>(
        &'a self,
        resources: &'a Dict,
        category: ResourceCategory,
        name: &[u8],
    ) -> Option<&'a Object> {
        resources
            .get(category.as_key())
            .map(|o| self.resolve(o))
            .and_then(Object::as_dict)
            .and_then(|d| d.get(name))
    }

    /// [`resource_entry`](Self::resource_entry), resolved (§7.3.10: a
    /// dangling reference is `null`).
    fn named_resource<'a>(
        &'a self,
        resources: &'a Dict,
        category: ResourceCategory,
        name: &[u8],
    ) -> Option<&'a Object> {
        self.resource_entry(resources, category, name)
            .map(|o| self.resolve(o))
    }
}

impl<G: ObjectGraph + ?Sized> ObjectSource for G {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests;
