//! The link feature handles, over any [`LinkHost`]: link annotations, their
//! targets and borders, and named destinations.
//!
//! `pdfcer_core::edit` re-exports them as `Links`/`LinksMut` fixed to
//! `EditSession`, reached as `session.links()` (queries) and
//! `session.links_mut()` (edits). The verb bodies are in [`super::link`] and
//! `pdfcer_annot::verbs::outline::add_named_destination`.

use pdfcer_annot::outline::Destination;
use pdfcer_annot::verbs::outline::{OutlineHost, add_named_destination};
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::Rect;

use super::link::{
    self as body, LinkBorder, LinkBorderChange, LinkEditError, LinkReading, LinkTarget,
    LinkTargetChange,
};
use super::markup_author::MarkupAuthorHost;

/// What the link handles need of the session: the outline host's
/// named-destination lookup and error type, and the markup host's quad-point
/// order. Implemented for every host that has both.
pub trait LinkHost: OutlineHost + MarkupAuthorHost {}

impl<H: OutlineHost + MarkupAuthorHost> LinkHost for H {}

/// Read-only verbs; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Links<'a, H> {
    session: &'a H,
}

impl<H> Clone for Links<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Links<'_, H> {}

impl<'a, H> Links<'a, H> {
    /// The read-only link verbs of `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// Edits, over a mutable borrow of the host.
#[derive(Debug)]
pub struct LinksMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> LinksMut<'a, H> {
    /// The link edits of `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

/// What the destination resolver names for `target`, when it is a
/// [`LinkTarget::Named`] and something defines it.
fn named_reference<H: OutlineHost>(host: &H, target: &LinkTarget) -> Option<Object> {
    let LinkTarget::Named(name) = target else {
        return None;
    };
    host.named_destination_object(name)
}

impl<H: LinkHost> Links<'_, H>
where
    H::Error: From<LinkEditError>,
{
    /// Read the `/Link` `annot_id`'s target and border in the form
    /// [`LinksMut::set_link_target`] and [`LinksMut::set_link_border`] take.
    ///
    /// # Errors
    ///
    /// `AnnotationNotFound`, `LinkVerbOnOther` for another subtype,
    /// `NotADictionary`.
    pub fn link(self, annot_id: ObjId) -> Result<LinkReading, H::Error> {
        Ok(body::read_link(self.session.core(), annot_id)?)
    }
}

impl<H: LinkHost> LinksMut<'_, H>
where
    H::Error: From<LinkEditError>,
{
    /// Define a **named destination** in the catalog's `/Names` `/Dests`
    /// name tree (§12.3.2.3, §7.9.6), creating the tree if absent. One undo
    /// entry.
    ///
    /// A named destination is a level of indirection: a bookmark, link or
    /// action refers to the *name*, and the name resolves to an explicit
    /// `[page /Fit …]` array. That is what lets a document's internal links
    /// survive page reordering — the name moves with the destination, and
    /// nothing that points at it has to be rewritten.
    ///
    /// # Keys are BYTES, deliberately, and not `&str`
    ///
    /// §7.9.6 imposes **no character encoding** on name-tree keys at this
    /// level: *"any encoding of the keys may be used as long as it is
    /// self-consistent."* Real keys are UTF-16BE-with-BOM, PDFDocEncoded, a
    /// legacy platform encoding, or opaque. Taking `&str` would force a
    /// lossy round trip through UTF-8 and destroy pdfcer's ability to match a
    /// key byte-for-byte against one already in the file — so a caller with
    /// ASCII passes `b"chapter1"` or `s.as_bytes()`, and a caller carrying a
    /// key read out of another document passes it through untouched.
    ///
    /// # Which namespace, and why only one
    ///
    /// §12.3.2.3 defines **two**: the PDF 1.1 catalog `/Dests` *dictionary*
    /// (keys are name objects) and the PDF 1.2 `/Names` → `/Dests` *name
    /// tree* (keys are strings). pdfcer's reader searches both, because
    /// real files put keys in the wrong one and a type-strict resolver fails
    /// on documents other readers open.
    ///
    /// The **writer** authors only the name tree. Adding to the PDF 1.1
    /// dictionary would put new content in a form deprecated since 1996, and
    /// — the operative reason — the two namespaces have **no defined
    /// precedence**, so a document with the same key in both is one pdfcer's
    /// own reader already reports as an anomaly through
    /// `cross_namespace_resolutions`. Writing into the legacy dictionary
    /// would be pdfcer manufacturing that anomaly.
    ///
    /// So a collision is checked against **both** namespaces and refused,
    /// even though only one is written to.
    ///
    /// # The tree pdfcer writes
    ///
    /// A **single root node** carrying `Names` only — legal per Table 36
    /// (*"present in the root node if and only if `Kids` is not present"*),
    /// and the shape every reader handles.
    ///
    /// No `/Limits` is written. Table 36 scopes that key to *"intermediate
    /// and leaf nodes"*, and the spec digest's `NT-A1` lists **a root with
    /// `Limits`** among the malformed shapes readers have to tolerate.
    /// Writing one would be emitting a shape pdfcer's own reader classifies
    /// as an anomaly.
    ///
    /// Entries are re-sorted on every insert. §7.9.6 requires keys *"sorted
    /// in lexical order"*, byte-by-byte, *"shorter keys shall appear before
    /// longer ones beginning with the same byte sequence"* — which is
    /// exactly `[u8]`'s own `Ord`, so the sort needs no comparator and
    /// cannot drift from the spec's rule.
    ///
    /// # Errors
    ///
    /// - `NamedDestinationTaken` — the key already resolves, in either
    ///   namespace.
    /// - `FieldNameEmpty` — an empty key. §7.9.6 does not forbid one, but a
    ///   destination nothing can name is a destination nothing can reach.
    /// - `UnsupportedDestination` — as `add_outline_item`; only explicit page
    ///   destinations are authored, and a named destination that resolved to
    ///   *another* named destination would be a chain the spec does not
    ///   define.
    /// - `NameTreeUnsupported` — the existing `/Dests` tree has `/Kids`.
    ///   pdfcer reads a multi-node tree and will not restructure one:
    ///   inserting correctly means splitting a leaf and fixing every
    ///   ancestor's `/Limits`, and doing it wrong yields a tree whose lookups
    ///   silently miss. Refused rather than attempted.
    /// - The encryption and certification guards.
    pub fn add_named_destination(
        &mut self,
        name: &[u8],
        destination: Destination,
    ) -> Result<(), H::Error> {
        Ok(add_named_destination(self.session, name, &destination)?)
    }

    /// Create a `/Link` over `rect` on page `page_index` that goes to
    /// `target`, with `border` or no visible border. One undo entry,
    /// `CommandKind::AddAnnotation` with `AnnotKind::Link`.
    ///
    /// `rect` is in unrotated page space, y-up. A visible border is drawn
    /// by a generated `/AP` (pdfcer's renderer never synthesises one, so
    /// a border without it would show elsewhere and not here) and also
    /// described by `/BS` and `/C`. No border is written as
    /// `/Border [0 0 0]`, since Table 164's default is a 1-point border.
    /// The link prints (`/F` Print).
    ///
    /// # Errors
    ///
    /// - `EmptyGeometry` — `rect` has no area or a non-finite edge.
    /// - `LinkUriInvalid`, `NamedDestinationNotFound`,
    ///   `UnsupportedDestination`, `PageOutOfRange` — `target` cannot be
    ///   written.
    /// - `LinkBorderWidthInvalid`.
    /// - `DocumentEncrypted`, `CertificationForbidsChange`,
    ///   `ObjectCreationWouldExposeHiddenObjects`, `ObjectNumbersExhausted`,
    ///   `AnnotsNotAnArray` — as for `add_markup`.
    pub fn add_link(
        &mut self,
        page_index: usize,
        rect: Rect,
        target: &LinkTarget,
        border: Option<&LinkBorder>,
    ) -> Result<ObjId, H::Error> {
        let named = named_reference(&*self.session, target);
        let order = self.session.quad_point_order();
        Ok(body::add_link(
            self.session,
            order,
            named.as_ref(),
            page_index,
            rect,
            target,
            border,
        )?)
    }

    /// Point the link `annot_id` at `target`, removing its old `/Dest` or
    /// `/A`. Border, `/Rect`, `/H`, `/PA` and identity are kept. One undo
    /// entry, `CommandKind::SetLinkTarget`.
    ///
    /// # Errors
    ///
    /// - `LinkVerbOnOther` — not a `/Link`.
    /// - `AnnotationLocked` — Table 165 bit 8.
    /// - `target` errors as for [`Self::add_link`].
    /// - `AnnotationNotFound`, `NotADictionary`, and the encryption and
    ///   certification gates.
    pub fn set_link_target(
        &mut self,
        annot_id: ObjId,
        target: &LinkTarget,
    ) -> Result<LinkTargetChange, H::Error> {
        let named = named_reference(&*self.session, target);
        Ok(body::set_link_target(
            self.session,
            named.as_ref(),
            annot_id,
            target,
        )?)
    }

    /// Give the link `annot_id` the visible `border`, or none. One undo
    /// entry, `CommandKind::SetLinkBorder`. The written keys are as for
    /// [`Self::add_link`]; `/Border`, `/BS`, `/C` and `/AP` are replaced.
    ///
    /// # Errors
    ///
    /// `LinkBorderWidthInvalid`, `EmptyGeometry` (a link whose `/Rect` has no
    /// area cannot carry a visible border), and the errors of
    /// [`Self::set_link_target`] other than its target ones.
    pub fn set_link_border(
        &mut self,
        annot_id: ObjId,
        border: Option<&LinkBorder>,
    ) -> Result<LinkBorderChange, H::Error> {
        let order = self.session.quad_point_order();
        Ok(body::set_link_border(
            self.session,
            order,
            annot_id,
            border,
        )?)
    }
}
