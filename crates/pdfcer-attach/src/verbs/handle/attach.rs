//! Embedding a file as a document-level attachment, and removing one.

use super::{AttachFileOptions, AttachHost, AttachmentsMut};
use crate::verbs;
use pdfcer_model::object::ObjId;
use pdfcer_model::writer::UnencryptedAttachments;

impl<H: AttachHost> AttachmentsMut<'_, H> {
    /// Choose whether a document opened without the password that encrypts
    /// its attachments may gain a new one, stored unencrypted
    /// ([`UnencryptedAttachments::Allow`], the default), or refuses one
    /// ([`UnencryptedAttachments::Refuse`]). A session setting,
    /// not an undoable edit; no effect on a plain document or one opened
    /// with its password.
    ///
    /// Under `Allow` the new embedded file stream is written with an
    /// `/Identity` crypt filter (ISO 32000-1 §7.4.10, §7.6.5), so any
    /// reader shows it without the password. Every save that writes one
    /// names it in `SaveReport::keyless`, and a shell must tell the operator
    /// each time.
    pub fn set_unencrypted_attachments(&mut self, policy: UnencryptedAttachments) {
        let core = self.session.core_mut();
        std::sync::Arc::make_mut(&mut core.base).set_unencrypted_attachments(policy);
    }

    /// Embed a file into the document as a document-level attachment
    /// (ISO 32000-1 §7.11.4.1, inclusion **route 2**).
    ///
    /// # What gets written, and why each piece is required
    ///
    /// Three objects, in the indirection order the standard mandates:
    ///
    /// 1. An **embedded file stream** — `/Type /EmbeddedFile` (Table 45,
    ///    Optional but written), the bytes `FlateDecode`-compressed, and a
    ///    `/Params` dictionary carrying `/Size` (Table 46). §7.11.4.1 is
    ///    explicit that `/Size` is *"the size of the **uncompressed**
    ///    embedded file"*, so it is the plain length, never the encoded one.
    /// 2. A **file specification dictionary** — `/Type /Filespec`, `/F` and
    ///    `/UF` naming the file, `/EF << /F … /UF … >>` pointing at the
    ///    stream. Table 44 is emphatic here: *"If this entry is present, the
    ///    `Type` entry is required and the file specification dictionary
    ///    **shall be indirectly referenced**"* — hence its own object number
    ///    rather than an inline dictionary.
    /// 3. A patch to the catalog's `/Names /EmbeddedFiles` **name tree**,
    ///    whose values are file specifications, *not* streams — the stream is
    ///    one `/EF` hop further down (§7.11.4.1's note on route 2).
    ///
    /// `/CheckSum` (Table 46) is deliberately **omitted**. It is Optional, it
    /// is defined as MD5, and pdfcer has no MD5 implementation — adding a
    /// hash dependency to write an optional field would be a licence and
    /// supply-chain decision taken for no functional gain (project rule 13).
    ///
    /// # Name-tree handling, including the case this refuses
    ///
    /// §7.9.6: the root *"shall contain a single entry: either `Kids` or
    /// `Names` but not both"*, and *"if the root node has a `Names` entry, it
    /// shall be the only node in the tree"*. Keys in a `Names` array *"shall
    /// be sorted lexically in ascending order"*.
    ///
    /// - No tree yet → a root node holding only `/Names` is created.
    /// - A root holding `/Names` → the new key is inserted at its sorted
    ///   position, preserving every existing entry.
    /// - A root holding `/Kids` → **refused by name**
    ///   (`EditError::AttachmentTreeUnsupported`). Inserting into a
    ///   multi-node tree means choosing a leaf and repairing every `/Limits`
    ///   range up the chain, and getting that subtly wrong produces a
    ///   document whose *existing* attachments stop resolving. Refusing is
    ///   the honest outcome until that is built and tested; silently writing
    ///   a tree that violates the "single contiguous range" `shall` would be
    ///   worse than declining.
    ///
    /// # Errors
    ///
    /// `EditError::DocumentEncrypted` for an encrypted document (pdfcer can
    /// decrypt but not yet write encryption), the certification refusal when
    /// a signature forbids the change, and
    /// `EditError::ObjectCreationWouldExposeHiddenObjects` when a filtering
    /// `/Size` would be raised — the same three guards every object-creating
    /// verb in this type applies, in the same order.
    /// `AttachmentKeyRefusal::NewAttachment` (as `EditError::AttachmentKey`)
    /// when the document was opened without the password that encrypts its
    /// attachments and [`Self::set_unencrypted_attachments`] has refused an
    /// unencrypted one.
    pub fn attach_file(
        &mut self,
        name: &str,
        bytes: &[u8],
        description: Option<&str>,
    ) -> Result<ObjId, H::Error> {
        let options = AttachFileOptions {
            description: description.map(str::to_owned),
            ..AttachFileOptions::default()
        };
        self.attach_file_with(name, bytes, &options)
    }

    /// [`Self::attach_file`], with the options a caller may add: the
    /// description, and the date written as the embedded file's
    /// `/Params /ModDate` and `/CreationDate`. The stream's `/Subtype` media
    /// type comes from the name's extension on both verbs.
    ///
    /// # Errors
    ///
    /// Those of [`Self::attach_file`], and
    /// `EditError::MarkupDateMalformed` for a malformed date, before
    /// anything is written.
    pub fn attach_file_with(
        &mut self,
        name: &str,
        bytes: &[u8],
        options: &AttachFileOptions,
    ) -> Result<ObjId, H::Error> {
        options.validate()?;
        Ok(verbs::attach_file_with(
            self.session,
            name,
            bytes,
            (options.description.as_deref(), options.modified.as_deref()),
        )?)
    }

    /// Remove a document-level attachment, by its `/EmbeddedFiles` name-tree
    /// key (ISO 32000-1 §7.11.4.1 route 2).
    ///
    /// # What is removed
    ///
    /// The name-tree entry, the file specification dictionary, and the
    /// embedded file stream — all three, as ONE undo entry. Removing only the
    /// tree entry would leave the bytes in the file with nothing pointing at
    /// them: invisible to every reader, still fully present on disk. That is
    /// the worst outcome for the operator whose reason for deleting was that
    /// the attachment should not be there.
    ///
    /// # ⚠️ What "removed" means under an incremental save
    ///
    /// This frees the objects; it does not rewrite history. Under the default
    /// incremental save (§7.5.6) every prior revision is still in the file by
    /// design — that is what makes existing signatures survive — so the
    /// attachment's bytes remain recoverable from the earlier revision. Only
    /// a full rewrite drops superseded revisions.
    ///
    /// This is NOT a redaction verb and must not be described as one. If the
    /// attachment was sensitive, the operator needs a full rewrite (and, for
    /// page content, `pdfcer_redact`). Shells are expected to say so rather
    /// than let "delete" imply erasure — the same disclosure obligation every
    /// other deletion in this type carries.
    ///
    /// # Associated files
    ///
    /// A file the catalog's `/AF` array lists (ISO 32000-2 §14.13.3,
    /// Table 29) is dropped from that array in the same undo entry, so the
    /// array never points at a freed object; an `/AF` left empty is removed.
    /// `/AF` on a page, an annotation or any other holder is not searched.
    ///
    /// # Errors
    ///
    /// `EditError::AttachmentNotFound` when no entry has that key — which
    /// includes the case of a page-level file-attachment ANNOTATION, since
    /// those live on a page's `/Annots` and are removed with
    /// `EditSession::delete_annotation` instead.
    /// `AttachmentKeyRefusal::SharedTreeKey` (as `EditError::AttachmentKey`)
    /// when more than one entry has that key; nothing is removed.
    pub fn detach_file(&mut self, key: &[u8]) -> Result<(), H::Error> {
        Ok(verbs::detach_file(self.session, key)?)
    }
}
