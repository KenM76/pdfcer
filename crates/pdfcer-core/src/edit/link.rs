//! The `/Link` verbs (§12.5.6.5, pdfcer-gui request G161) as the session
//! surface: each delegates to `pdfcer_forms::verbs::link`, supplying what only
//! the session knows (the named-destination resolver and the quad-point order).

use super::{EditError, EditSession, Links, LinksMut};
use crate::object::{ObjId, Object};
use crate::page_tree::Rect;
use pdfcer_forms::verbs::link as body;
pub use pdfcer_forms::verbs::link::{
    LinkBorder, LinkBorderChange, LinkReading, LinkTarget, LinkTargetChange,
};

impl From<body::LinkEditError> for EditError {
    fn from(e: body::LinkEditError) -> Self {
        use body::LinkEditError as L;
        match e {
            L::Annot(e) => e.into(),
            L::Outline(e) => e.into(),
            L::LinkVerbOnOther { id, subtype } => Self::LinkVerbOnOther { id, subtype },
            L::LinkUriInvalid { reason } => Self::LinkUriInvalid { reason },
            L::LinkBorderWidthInvalid { given } => Self::LinkBorderWidthInvalid { given },
            L::EmptyGeometry => Self::EmptyGeometry,
            L::NamedDestinationNotFound { name } => Self::NamedDestinationNotFound { name },
        }
    }
}

impl EditSession {
    /// What the destination resolver names for `target`, when it is a
    /// [`LinkTarget::Named`] and something defines it.
    fn named_link_reference(&self, target: &LinkTarget) -> Option<Object> {
        let LinkTarget::Named(name) = target else {
            return None;
        };
        crate::pageops::references::DestinationResolver::new(&self.view()).reference_to(name)
    }
}

impl<'a> Links<'a> {
    /// Read the `/Link` `annot_id`'s target and border in the form
    /// [`LinksMut::set_link_target`] and [`LinksMut::set_link_border`] take.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFound`], [`EditError::LinkVerbOnOther`] for
    /// another subtype, [`EditError::NotADictionary`].
    pub fn link(self, annot_id: ObjId) -> Result<LinkReading, EditError> {
        Ok(body::read_link(&self.session.core, annot_id)?)
    }
}

impl LinksMut<'_> {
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
    /// - [`EditError::EmptyGeometry`] — `rect` has no area or a
    ///   non-finite edge.
    /// - [`EditError::LinkUriInvalid`], [`EditError::NamedDestinationNotFound`],
    ///   [`EditError::UnsupportedDestination`], [`EditError::PageOutOfRange`]
    ///   — `target` cannot be written.
    /// - [`EditError::LinkBorderWidthInvalid`].
    /// - [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::AnnotsNotAnArray`]
    ///   — as for [`EditSession::add_markup`].
    pub fn add_link(
        &mut self,
        page_index: usize,
        rect: Rect,
        target: &LinkTarget,
        border: Option<&LinkBorder>,
    ) -> Result<ObjId, EditError> {
        let this = &mut *self.session;
        let named = this.named_link_reference(target);
        let order = this.quad_point_order;
        Ok(body::add_link(
            this,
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
    /// - [`EditError::LinkVerbOnOther`] — not a `/Link`.
    /// - [`EditError::AnnotationLocked`] — Table 165 bit 8.
    /// - `target` errors as for [`Self::add_link`].
    /// - [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`],
    ///   and the encryption and certification gates.
    pub fn set_link_target(
        &mut self,
        annot_id: ObjId,
        target: &LinkTarget,
    ) -> Result<LinkTargetChange, EditError> {
        let this = &mut *self.session;
        let named = this.named_link_reference(target);
        Ok(body::set_link_target(
            this,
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
    /// [`EditError::LinkBorderWidthInvalid`], [`EditError::EmptyGeometry`]
    /// (a link whose `/Rect` has no area cannot carry a visible border),
    /// and the errors of [`Self::set_link_target`] other than its target
    /// ones.
    pub fn set_link_border(
        &mut self,
        annot_id: ObjId,
        border: Option<&LinkBorder>,
    ) -> Result<LinkBorderChange, EditError> {
        let this = &mut *self.session;
        let order = this.quad_point_order;
        Ok(body::set_link_border(this, order, annot_id, border)?)
    }
}
