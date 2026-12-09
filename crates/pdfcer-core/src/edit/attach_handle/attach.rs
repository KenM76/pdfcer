//! Embedding a file as a document-level attachment, and removing one.

use super::AttachmentsMut;
use crate::edit::*;

impl AttachmentsMut<'_> {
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
    ///   ([`EditError::AttachmentTreeUnsupported`]). Inserting into a
    ///   multi-node tree means choosing a leaf and repairing every `/Limits`
    ///   range up the chain, and getting that subtly wrong produces a
    ///   document whose *existing* attachments stop resolving. Refusing is
    ///   the honest outcome until that is built and tested; silently writing
    ///   a tree that violates the "single contiguous range" `shall` would be
    ///   worse than declining.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] for an encrypted document (pdfcer can
    /// decrypt but not yet write encryption), the certification refusal when
    /// a signature forbids the change, and
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`] when a filtering
    /// `/Size` would be raised — the same three guards every object-creating
    /// verb in this type applies, in the same order.
    pub fn attach_file(
        &mut self,
        name: &str,
        bytes: &[u8],
        description: Option<&str>,
    ) -> Result<ObjId, EditError> {
        let this = &mut *self.session;
        let options = AttachFileOptions {
            description: description.map(str::to_owned),
            ..AttachFileOptions::default()
        };
        this.attachments_mut()
            .attach_file_with(name, bytes, &options)
    }

    /// [`Self::attach_file`], with the options a caller may add: the
    /// description, and the date written as the embedded file's
    /// `/Params /ModDate` and `/CreationDate`. The stream's `/Subtype` media
    /// type comes from the name's extension on both verbs.
    ///
    /// # Errors
    ///
    /// Those of [`Self::attach_file`], and
    /// [`EditError::MarkupDateMalformed`] for a malformed date, before
    /// anything is written.
    pub fn attach_file_with(
        &mut self,
        name: &str,
        bytes: &[u8],
        options: &AttachFileOptions,
    ) -> Result<ObjId, EditError> {
        let this = &mut *self.session;
        options.validate()?;
        let (catalog_id, catalog) = this.attachment_catalog()?;

        // Resolve the existing tree FIRST, so a refusal happens before any
        // object number is allocated.
        let names_dict = this.deref_dict(catalog.get(b"Names")).unwrap_or_default();
        let (existing_tree, entries) = this.embedded_files_entries(&names_dict)?;

        let file_id = ObjId::new(this.alloc_number()?, 0);
        let spec_id = ObjId::new(this.alloc_number()?, 0);

        let (file_stream, spec) = this.embedded_file_objects(
            name,
            bytes,
            (options.description.as_deref(), options.modified.as_deref()),
            file_id,
        );
        let name_bytes = name.as_bytes().to_vec();

        // -- 3. The name-tree patch, sorted per §7.9.6.
        let tree_node =
            attach_meta::name_tree_root(entries, name_bytes, Object::Reference(spec_id));

        let mut objects = vec![
            ObjectWrite {
                id: file_id,
                before: None,
                after: Some(file_stream),
            },
            ObjectWrite {
                id: spec_id,
                before: None,
                after: Some(Object::Dict(spec)),
            },
        ];

        // The tree node may be an object of its own (the usual shape) or
        // inline in /Names. Both are written back the way they were found, so
        // this never restructures a document to suit itself (rule 3).
        let mut new_names = names_dict.clone();
        if let Some(Object::Reference(node_id)) = existing_tree {
            objects.push(ObjectWrite {
                id: node_id,
                before: this.value(node_id).cloned(),
                after: Some(Object::Dict(tree_node)),
            });
        } else {
            new_names.insert(Name::from(b"EmbeddedFiles"), Object::Dict(tree_node));
        }
        let mut new_catalog = catalog.clone();
        new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
        objects.push(ObjectWrite {
            id: catalog_id,
            before: Some(Object::Dict(catalog)),
            after: Some(Object::Dict(new_catalog)),
        });

        this.commit(Command {
            kind: CommandKind::AttachFile,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(spec_id)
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
    /// page content, [`crate::redact`]). Shells are expected to say so rather
    /// than let "delete" imply erasure — the same disclosure obligation every
    /// other deletion in this type carries.
    ///
    /// # Errors
    ///
    /// [`EditError::AttachmentNotFound`] when no entry has that key — which
    /// includes the case of a page-level file-attachment ANNOTATION, since
    /// those live on a page's `/Annots` and are removed with
    /// [`EditSession::delete_annotation`] instead.
    pub fn detach_file(&mut self, key: &[u8]) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification_for_annotation()?;

        let catalog_id = this.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let catalog = match this.value(catalog_id) {
            Some(Object::Dict(d)) => d.clone(),
            _ => {
                return Err(EditError::NotADictionary {
                    id: catalog_id,
                    key: "Root",
                });
            }
        };
        let names_dict = this.deref_dict(catalog.get(b"Names")).unwrap_or_default();
        let tree_obj = names_dict
            .get(b"EmbeddedFiles")
            .cloned()
            .ok_or(EditError::AttachmentNotFound)?;
        let node = this
            .deref_dict(Some(&tree_obj))
            .ok_or(EditError::AttachmentTreeUnsupported)?;
        if node.contains_key(b"Kids") {
            return Err(EditError::AttachmentTreeUnsupported);
        }
        let Some(Object::Array(arr)) = this.deref_value(node.get(b"Names")) else {
            return Err(EditError::AttachmentNotFound);
        };

        // Split the flat [key value key value ...] array, keeping everything
        // that is not the target and capturing the target's filespec so its
        // objects can be freed.
        let mut kept: Vec<Object> = Vec::with_capacity(arr.len());
        let mut victim: Option<Object> = None;
        for pair in arr.as_chunks::<2>().0 {
            if let [Object::String(k), value] = pair {
                if k.as_slice() == key {
                    victim = Some(value.clone());
                    continue;
                }
                kept.push(Object::String(k.clone()));
                kept.push(value.clone());
            }
        }
        let victim = victim.ok_or(EditError::AttachmentNotFound)?;

        // Collect the objects the entry owned. Only ones that actually
        // resolve are freed — a dangling reference is a malformed document
        // pdfcer reports rather than repairs, and freeing an id it never had
        // would be inventing a change.
        let mut doomed: Vec<ObjId> = Vec::new();
        if let Object::Reference(spec_id) = victim {
            // The name-tree value must be a file specification (§7.11.3). Refused
            // rather than filtered, because this id IS the target and detaching
            // nothing would report success for a no-op.
            this.refuse_if_in_page_tree("the embedded file", &[spec_id])?;
            doomed.push(spec_id);
            if let Some(spec) = this.deref_dict(Some(&Object::Reference(spec_id)))
                && let Some(ef) = this.deref_dict(spec.get(b"EF"))
            {
                // /F and /UF routinely point at the SAME stream (that is what
                // this crate's own writer emits), so dedup before freeing —
                // deleting one id twice would produce two removal entries for
                // one object and make the undo record disagree with reality.
                for k in [&b"F"[..], &b"UF"[..]] {
                    if let Some(Object::Reference(id)) = ef.get(k)
                        && !doomed.contains(id)
                        // §7.11.4 Table 45 defines `/EF` `/F` and `/UF` as
                        // embedded file STREAMS. Anything else is not this
                        // attachment's to free -- COLLATERAL, so filtered
                        // rather than refused: the attachment is what the
                        // operator asked to remove, and a malformed `/EF` must
                        // not make it permanently undetachable.
                        && this.core.resolves_to_stream(*id)
                    {
                        doomed.push(*id);
                    }
                }
            }
        }

        let mut new_node = node.clone();
        new_node.insert(Name::from(b"Names"), Object::Array(kept));
        let mut objects = Vec::new();
        let mut new_names = names_dict.clone();
        if let Object::Reference(node_id) = tree_obj {
            objects.push(ObjectWrite {
                id: node_id,
                before: this.value(node_id).cloned(),
                after: Some(Object::Dict(new_node)),
            });
        } else {
            new_names.insert(Name::from(b"EmbeddedFiles"), Object::Dict(new_node));
            let mut new_catalog = catalog.clone();
            new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
            objects.push(ObjectWrite {
                id: catalog_id,
                before: Some(Object::Dict(catalog)),
                after: Some(Object::Dict(new_catalog)),
            });
        }

        let removals: Vec<Removal> = doomed
            .into_iter()
            .filter(|id| this.core.base.get(*id).is_some() || this.core.state.contains_key(id))
            .map(|id| Removal {
                id,
                was_deleted: this.core.deleted.contains(&id),
                is_deleted: true,
            })
            .collect();

        this.commit(Command {
            kind: CommandKind::DetachFile,
            objects,
            removals,
            trailer: None,
        });
        Ok(())
    }
}
