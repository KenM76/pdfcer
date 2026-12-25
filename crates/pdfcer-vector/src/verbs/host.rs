//! What an object verb needs from the session beyond [`SessionHost`].

use std::sync::Arc;

use pdfcer_model::content::{ContentError, ContentStream};
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::page_tree::Page;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use crate::PageObjects;

/// A session an object edit runs on: the commit hooks of [`SessionHost`] plus
/// three facts only the wrapping session holds.
pub trait ObjectHost: SessionHost {
    /// The page's current content and its decomposition. The wrapper memoises
    /// both across edits, so the host owns the cache.
    ///
    /// # Errors
    ///
    /// The content stream cannot be decoded.
    fn page_content_and_objects(
        &mut self,
        page: &Page,
    ) -> Result<(Arc<ContentStream>, Arc<PageObjects>), ContentError>;

    /// The memoised digest of `page`'s drawable content: it changes whenever
    /// the page's decomposition does (see `ObjectsMut::page_content_generation`).
    fn page_generation(&mut self, page: &Page) -> u64;

    /// The command that rewrites the page's first content stream to
    /// `content`, appending any disclosure the rewrite owes.
    ///
    /// # Errors
    ///
    /// The page tree cannot be walked, or object numbers are exhausted.
    fn page_edit_command(
        &mut self,
        kind: CommandKind,
        content_id: ObjId,
        page: &Page,
        content: Vec<u8>,
        disclosures: &mut Vec<String>,
    ) -> Result<Command, ObjectEditError> {
        self.page_edit_command_with(kind, content_id, page, content, Vec::new(), disclosures)
    }

    /// [`Self::page_edit_command`] committing `prior` writes in the same
    /// command (a resource bound for the new content).
    ///
    /// # Errors
    ///
    /// As [`Self::page_edit_command`].
    fn page_edit_command_with(
        &mut self,
        kind: CommandKind,
        content_id: ObjId,
        page: &Page,
        content: Vec<u8>,
        prior: Vec<ObjectWrite>,
        disclosures: &mut Vec<String>,
    ) -> Result<Command, ObjectEditError>;

    /// The command that replaces an edited form XObject's content, labelled
    /// `kind`.
    fn form_edit_command(
        &mut self,
        kind: CommandKind,
        form_id: ObjId,
        form_dict: &Dict,
        content: Vec<u8>,
    ) -> Command;
}
