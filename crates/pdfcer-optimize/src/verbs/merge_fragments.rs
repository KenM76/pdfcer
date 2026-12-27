//! The image-fragment merge of an optimize run: each run of image strips on
//! a page is merged into one image through [`FragmentHost`], then the strips'
//! names are unbound so nothing keeps them in the file.

use std::collections::BTreeSet;
use std::sync::Arc;

use pdfcer_model::content::ContentStream;
use pdfcer_model::object::{ObjId, Object, Stream};
use pdfcer_model::page_tree::{Page, PageTreeError};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;

use super::fold::Fold;
use crate::fragments::{self, Referrers};

/// A ceiling on merges per page; each merge removes at least one placement,
/// so a page cannot need more than it has `Do` operators.
const MAX_MERGES: usize = 100_000;

/// The session operations a fragment merge needs beyond [`SessionHost`].
pub trait FragmentHost: SessionHost + Sized {
    /// The host's edit error.
    type Error: From<PageTreeError> + std::fmt::Display;

    /// The pages as the session now has them.
    ///
    /// # Errors
    ///
    /// The page tree is damaged.
    fn pages(&self) -> Result<Vec<Page>, PageTreeError>;
    /// `page`'s decoded content stream.
    ///
    /// # Errors
    ///
    /// The content cannot be decoded.
    fn page_content(&mut self, page: &Page) -> Result<Arc<ContentStream>, Self::Error>;
    /// A fresh object number.
    ///
    /// # Errors
    ///
    /// The object numbers are exhausted.
    fn next_object_number(&mut self) -> Result<u32, Self::Error>;
    /// Replace the placement at `span` on page `page_index` by
    /// `invocation(name)`, `name` being a fresh `/XObject` name bound to
    /// `image_id`; `prior` holds the writes that created the image. One undo
    /// entry.
    ///
    /// # Errors
    ///
    /// The page has no content, or the content edit is refused.
    fn repoint_image_placement(
        &mut self,
        page_index: usize,
        span: ByteSpan,
        image_id: ObjId,
        prior: Vec<ObjectWrite>,
        invocation: &dyn Fn(&[u8]) -> Vec<u8>,
    ) -> Result<(), Self::Error>;
    /// The writes that drop `names` from `page`'s `/XObject` resources.
    fn remove_xobject_entries(&self, page: ObjId, names: &[Vec<u8>]) -> Vec<(ObjId, Object)>;
    /// Every object reachable from `seeds`.
    fn reachable_from(&self, seeds: &[ObjId]) -> Vec<ObjId>;
    /// Every object reachable from the trailer's `/Root` and `/Info`.
    fn live_objects(&self) -> BTreeSet<ObjId>;
}

/// Merge every run of image strips on `page` as the run now holds it, each
/// into one new image, folding each merge into `fold`. A run that no longer
/// merges (not smaller, or undecodable) is left as it is, and so is a page
/// whose `/XObject` dictionary something other than a page draws from
/// (`refs` says who holds what).
///
/// # Errors
///
/// The page tree, the content or a commit failed.
pub fn merge_page_fragments<H: FragmentHost>(
    host: &mut H,
    page: ObjId,
    refs: &Referrers,
    fold: &mut Fold,
) -> Result<(), H::Error> {
    let Some(sharers) = fragments::sharers(&host.core().view(), refs, page) else {
        return Ok(());
    };
    let mut merged = BTreeSet::new();
    let mut refused: BTreeSet<Vec<ObjId>> = BTreeSet::new();
    for _ in 0..MAX_MERGES {
        let pages = host.pages()?;
        let Some((index, page)) = pages.iter().enumerate().find(|(_, p)| p.id == page) else {
            break;
        };
        let content = host.page_content(page)?;
        let Some((run, image)) = next_merge(host, &content, page, &mut refused) else {
            break;
        };
        merged.extend(run.ids.iter().copied());
        let id = ObjId::new(host.next_object_number()?, 0);
        let data_span = host.core_mut().stage_bytes(&image.data);
        let prior = vec![ObjectWrite {
            id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: image.dict,
                data_span,
            })),
        }];
        let matrix = run.matrix;
        host.repoint_image_placement(index, run.span, id, prior, &|name| {
            fragments::invocation(matrix, name)
        })?;
        fold.absorb(host);
    }
    unbind_strips(host, page, &merged, &sharers)?;
    fold.absorb(host);
    delete_unreachable(host, &merged);
    fold.absorb(host);
    Ok(())
}

/// The first run on `page` that still merges; runs that do not are added to
/// `refused` so they are not tried again.
fn next_merge<H: FragmentHost>(
    host: &H,
    content: &ContentStream,
    page: &Page,
    refused: &mut BTreeSet<Vec<ObjId>>,
) -> Option<(fragments::Run, fragments::Merged)> {
    let view = host.core().view();
    for run in fragments::runs(&view, content, &page.resources) {
        if refused.contains(&run.ids) {
            continue;
        }
        match fragments::merge(&view, &run, &page.resources) {
            Some(m) => return Some((run, m)),
            None => {
                refused.insert(run.ids);
            }
        }
    }
    None
}

/// Delete `strips`, and what only they reached, that nothing live still
/// reaches: a full save writes every object the session holds.
fn delete_unreachable<H: FragmentHost>(host: &mut H, strips: &BTreeSet<ObjId>) {
    let seeds: Vec<ObjId> = strips.iter().copied().collect();
    let candidates = host.reachable_from(&seeds);
    let live = host.live_objects();
    let core = host.core();
    let removals: Vec<Removal> = candidates
        .into_iter()
        .filter(|id| !live.contains(id) && !core.deleted.contains(id) && core.value(*id).is_some())
        .map(|id| Removal {
            id,
            was_deleted: false,
            is_deleted: true,
        })
        .collect();
    if removals.is_empty() {
        return;
    }
    apply::commit(
        host,
        Command {
            kind: CommandKind::ReplaceImage,
            objects: Vec::new(),
            removals,
            trailer: None,
        },
    );
}

/// Remove from `page`'s `/XObject` dictionary every name bound to one of
/// `strips` that no page of `sharers` still draws.
fn unbind_strips<H: FragmentHost>(
    host: &mut H,
    page: ObjId,
    strips: &BTreeSet<ObjId>,
    sharers: &BTreeSet<ObjId>,
) -> Result<(), H::Error> {
    if strips.is_empty() {
        return Ok(());
    }
    let pages = host.pages()?;
    let Some(page) = pages.iter().find(|p| p.id == page) else {
        return Ok(());
    };
    let Some(names) = fragments::unused_names(&host.core().view(), page, strips, sharers) else {
        return Ok(());
    };
    if names.is_empty() {
        return Ok(());
    }
    let writes = host.remove_xobject_entries(page.id, &names);
    let objects = writes
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: host.core().state.get(&id).cloned(),
            after: Some(value),
        })
        .collect();
    apply::commit(
        host,
        Command {
            kind: CommandKind::ReplaceImage,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(())
}
