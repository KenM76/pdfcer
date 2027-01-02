//! What an attachment edit did, beyond what its caller asked for.

use pdfcer_model::object::ObjId;

use crate::{Attachment, AttachmentClip, AttachmentKind};

/// Where a file taken off the attachment list is still in the document.
///
/// Its data was kept because something else uses it. At least one of the
/// three fields is set.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct StillInDocument {
    /// Zero-based indices of the pages with a file attachment annotation
    /// that opens the file, ascending, each once.
    pub pages: Vec<usize>,
    /// The shown names of the entries still on the attachment list that open
    /// the same data, in list order.
    pub listed_as: Vec<String>,
    /// The data was kept for a use that is neither of those: associated
    /// files (`/AF`) of a page or another object, a file specification in an
    /// action, or an object pdfcer could not read and so cannot rule out.
    /// Only set when `pages` and `listed_as` are empty.
    pub elsewhere: bool,
}

/// What `AttachmentsMut::detach_file_reporting` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[must_use = "a file that is still in the document has to be disclosed"]
#[non_exhaustive]
pub struct DetachOutcome {
    /// Set when the file left the attachment list but not the document.
    pub still_in_document: Option<StillInDocument>,
}

/// What `AttachmentsMut::cut_attachment_reporting` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "a file that is still in the document has to be disclosed"]
#[non_exhaustive]
pub struct CutAttachmentOutcome {
    /// The file that was cut.
    pub clip: AttachmentClip,
    /// Set when the file left the attachment list but not the document.
    pub still_in_document: Option<StillInDocument>,
}

/// What `AttachmentsMut::attach_file_reporting` or
/// `AttachmentsMut::paste_attachment_reporting` did.
#[derive(Debug, Clone, PartialEq)]
#[must_use = "a file that was replaced has to be disclosed"]
#[non_exhaustive]
pub struct AttachOutcome {
    /// The new file specification.
    pub spec_id: ObjId,
    /// The name-tree key the file is filed under: what `detach_file`,
    /// `cut_attachment` and `copy_attachment` take. It may differ from the
    /// file's name.
    pub tree_key: Vec<u8>,
    /// The attachment the new file took the place of, as it was listed
    /// before the edit. Its `filespec_id` and `stream_id` no longer resolve
    /// unless `replaced_still_in_document` is set.
    pub replaced: Option<Attachment>,
    /// Set when the replaced file left the attachment list but not the
    /// document.
    pub replaced_still_in_document: Option<StillInDocument>,
}

/// The attachment that attaching a file named `name` would replace.
///
/// `listed` is what [`list_attachments`](crate::list_attachments) gives for
/// the document. An attachment is replaced when its shown name
/// ([`Attachment::name`]) is exactly `name`, whatever its name-tree key;
/// file attachment annotations are never replaced. When several attachments
/// show the name one is replaced and the others stay: the one whose key is
/// also `name`, or else the first listed.
///
/// # Examples
///
/// ```
/// use pdfcer_attach::list_attachments;
/// use pdfcer_attach::verbs::entry_replaced_by;
/// use pdfcer_model::document::Document;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let doc = Document::from_bytes(
///     include_bytes!("../../../../fixtures/synthetic/attachments/duplicate-tree-key.pdf")
///         .to_vec(),
/// )?;
/// let listed = list_attachments(&doc);
/// assert!(entry_replaced_by(&listed, "unique.txt").is_some());
/// assert!(entry_replaced_by(&listed, "new.txt").is_none());
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn entry_replaced_by<'a>(listed: &'a [Attachment], name: &str) -> Option<&'a Attachment> {
    replaced_row(listed, name).map(|(_, attachment)| attachment)
}

/// [`entry_replaced_by`], with the attachment's position among the
/// document-level ones.
pub(super) fn replaced_row<'a>(
    listed: &'a [Attachment],
    name: &str,
) -> Option<(usize, &'a Attachment)> {
    let shown = || {
        document_level(listed)
            .enumerate()
            .filter(|(_, (_, attachment))| attachment.name == name)
    };
    shown()
        .find(|(_, (key, _))| *key == name.as_bytes())
        .or_else(|| shown().next())
        .map(|(row, (_, attachment))| (row, attachment))
}

/// The document-level attachments with their name-tree keys, in list order.
fn document_level(listed: &[Attachment]) -> impl Iterator<Item = (&[u8], &Attachment)> {
    listed
        .iter()
        .filter_map(|attachment| match &attachment.kind {
            AttachmentKind::DocumentLevel { tree_key } => Some((tree_key.as_slice(), attachment)),
            AttachmentKind::PageAnnotation { .. } => None,
        })
}

impl StillInDocument {
    /// Find, in the document as the edit leaves it, the file whose
    /// specification is `spec` and whose embedded streams are `streams`.
    pub(super) fn locate(listed: &[Attachment], spec: Option<ObjId>, streams: &[ObjId]) -> Self {
        let mut found = Self::default();
        for attachment in listed {
            let same = (spec.is_some() && attachment.filespec_id == spec)
                || attachment.stream_id.is_some_and(|id| streams.contains(&id));
            if !same {
                continue;
            }
            match &attachment.kind {
                AttachmentKind::PageAnnotation { page_index, .. } => found.pages.push(*page_index),
                AttachmentKind::DocumentLevel { .. } => {
                    found.listed_as.push(attachment.name.clone());
                }
            }
        }
        found.pages.sort_unstable();
        found.pages.dedup();
        found.elsewhere = found.pages.is_empty() && found.listed_as.is_empty();
        found
    }
}
