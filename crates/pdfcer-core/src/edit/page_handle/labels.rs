//! Page labels and named pages, reordering, and cut and paste.

use super::PageOpsMut;
use crate::edit::*;

impl PageOpsMut<'_> {
    /// Write the document catalog's `/Names` → `/Pages` name tree, making this
    /// document a stamp collection Acrobat will recognise (`Pass 288.0`).
    ///
    /// `names` is the flattened tree: alternating name string and the page
    /// reference it names, **already sorted by name** — §7.9.6 requires
    /// lexicographic order, and a conforming reader may binary-search it.
    ///
    /// The category name is the file's `/Info` `/Title`; set it with
    /// [`EditSession::set_info_field`]. The two are separate verbs because
    /// `/Title` is an ordinary metadata edit that this one has no business
    /// owning.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] on an encrypted document;
    /// [`EditError::NotADictionary`] if the catalog is missing or malformed.
    ///
    /// # What it preserves, and why that matters here specifically
    ///
    /// A `/Names` dictionary that already exists keeps its other trees.
    /// Acrobat's own `Dynamic.pdf` carries a `/Names` dictionary holding
    /// BOTH a `/JavaScript` tree and a `/Pages` tree — replacing the
    /// dictionary wholesale would silently delete the document-level
    /// JavaScript that makes its dynamic stamps work.
    pub fn set_named_pages(&mut self, names: Vec<Object>) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }

        let catalog_id = this.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let Some(Object::Dict(catalog)) = this.value(catalog_id) else {
            return Err(EditError::NotADictionary {
                id: catalog_id,
                key: "Root",
            });
        };
        let catalog = catalog.clone();

        // The name-tree node: one flat `/Names` array. Acrobat's own files use
        // a single node for a dozen stamps, and §7.9.6's `/Kids` split exists
        // for trees far larger than any stamp collection will be.
        let mut tree = Dict::new();
        tree.insert(Name::from(b"Names"), Object::Array(names));
        let tree_num = this.alloc_number()?;
        let tree_id = ObjId::new(tree_num, 0);

        let mut names_dict = this.deref_dict(catalog.get(b"Names")).unwrap_or_default();
        names_dict.insert(Name::from(b"Pages"), Object::Reference(tree_id));

        let mut updated = catalog.clone();
        updated.insert(Name::from(b"Names"), Object::Dict(names_dict));

        let before_catalog = this.core.state.get(&catalog_id).cloned();
        this.commit(Command {
            kind: CommandKind::SetNamedPages,
            objects: vec![
                ObjectWrite {
                    id: tree_id,
                    before: None,
                    after: Some(Object::Dict(tree)),
                },
                ObjectWrite {
                    id: catalog_id,
                    before: before_catalog,
                    after: Some(Object::Dict(updated)),
                },
            ],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(())
    }

    /// Give pages `first..=last` (0-based) the labels `format` numbers
    /// them with (Acrobat's Number Pages; ISO 32000-1 §12.4.2), as one
    /// undoable command, returning how many ranges the label tree then
    /// holds.
    ///
    /// Every page outside the range keeps the label it displayed: the
    /// range that covered page `last + 1` is re-opened there with its
    /// `/St` advanced. A document without a tree gains one, decimal from 1
    /// outside the range. Setting a range to what it already shows still
    /// writes the tree.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`].
    /// - [`EditError::InvertedPageRange`] — `first > last`.
    /// - [`EditError::PageOutOfRange`] — `last` is not a page.
    /// - [`EditError::PageTree`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// use pdfcer_core::page_labels::{LabelFormat, LabelStyle};
    /// # fn run(session: &mut EditSession) -> Result<(), pdfcer_core::edit::EditError> {
    /// // Front matter i–iv, then the body from 1.
    /// session.page_ops_mut().set_page_labels(0, 3, &LabelFormat::new(LabelStyle::LowerRoman))?;
    /// session.page_ops_mut().set_page_labels(4, 4, &LabelFormat::new(LabelStyle::Decimal))?;
    /// # Ok(()) }
    /// ```
    pub fn set_page_labels(
        &mut self,
        first: usize,
        last: usize,
        format: &crate::page_labels::LabelFormat,
    ) -> Result<usize, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        if first > last {
            return Err(EditError::InvertedPageRange { first, last });
        }
        let count = this.page_slots()?.len();
        if last >= count {
            return Err(EditError::PageOutOfRange { index: last, count });
        }
        let Some(catalog_id) = this.graph().catalog_id() else {
            return Err(EditError::PageTree(PageTreeError::NoPageTreeRoot));
        };
        let scratch = BTreeMap::new();
        let Some(mut catalog) = this.staged_catalog(catalog_id, &scratch) else {
            return Err(EditError::PageTree(PageTreeError::NoPageTreeRoot));
        };
        let target = catalog
            .get(b"PageLabels")
            .map(|t| crate::page_labels::ranges(&this.graph(), t))
            .unwrap_or_default();
        let ranges = crate::page_labels::relabelled(&target, count, first, last, format.to_dict());
        catalog.insert(Name::from(b"PageLabels"), crate::page_labels::tree(&ranges));
        this.commit(Command {
            kind: CommandKind::SetPageLabels {
                ranges: ranges.len(),
            },
            objects: vec![ObjectWrite {
                id: catalog_id,
                before: this.core.state.get(&catalog_id).cloned(),
                after: Some(Object::Dict(catalog)),
            }],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(ranges.len())
    }

    /// Remove the document's page labels, so every page is numbered
    /// decimal from 1, as one undoable command. Returns `false`, committing
    /// nothing, when the document has none.
    ///
    /// # Errors
    ///
    /// [`EditError::CertificationForbidsChange`].
    pub fn clear_page_labels(&mut self) -> Result<bool, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        let Some(catalog_id) = this.graph().catalog_id() else {
            return Ok(false);
        };
        let Some(mut catalog) = this.staged_catalog(catalog_id, &BTreeMap::new()) else {
            return Ok(false);
        };
        if catalog.remove(b"PageLabels").is_none() {
            return Ok(false);
        }
        this.commit(Command {
            kind: CommandKind::ClearPageLabels,
            objects: vec![ObjectWrite {
                id: catalog_id,
                before: this.core.state.get(&catalog_id).cloned(),
                after: Some(Object::Dict(catalog)),
            }],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(true)
    }

    /// Put the document's pages in a new order.
    ///
    /// `new_order[i]` is the **current** 0-based index of the page that
    /// should end up at position `i`. It must be a permutation of
    /// `0..page_count`.
    ///
    /// Page labels stay with positions ([`ReorderedPageLabels::Positional`]);
    /// [`EditSession::reorder_pages_with_labels`] can carry them with the
    /// pages instead.
    ///
    /// ## One command, however many pages moved
    ///
    /// ARCHITECTURE §11.3's sanctioned coarse command: one undo entry whose
    /// object writes each carry their prior value, like every other command.
    ///
    /// ## How the tree is rewritten, and what it deliberately does not do
    ///
    /// pdfcer **permutes which page sits in each existing leaf slot**
    /// rather than flattening the tree. A document whose 900 pages are
    /// balanced across intermediate `Pages` nodes keeps that shape, and a
    /// reorder touches only the nodes whose `Kids` actually changed. The
    /// obvious alternative — rebuild one flat root `Kids` array — would
    /// rewrite the whole tree for a two-page swap and orphan every
    /// intermediate node, which is normalization by another name (R33).
    ///
    /// The cost of keeping the shape is that a page can land under a
    /// **different ancestor**, and §7.7.3.4's inheritable attributes
    /// resolve from ancestors. So any page whose parent changes has the
    /// attributes it *used* to resolve written onto it explicitly, raw,
    /// and only where they would otherwise change. That is the same
    /// materialization rule [`mod@crate::pageops::assemble`] applies, for the
    /// same reason.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`].
    /// - [`EditError::NotAPermutation`] — `new_order` is not one.
    /// - [`EditError::PageTree`].
    pub fn reorder_pages(&mut self, new_order: &[usize]) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.page_ops_mut()
            .reorder_pages_with_labels(new_order, ReorderedPageLabels::default())
            .map(|_| ())
    }

    /// [`EditSession::reorder_pages`], with an explicit answer for the
    /// labels the pages show afterwards ([`ReorderedPageLabels`]). Under
    /// [`ReorderedPageLabels::FollowPages`] the `/PageLabels` tree
    /// (§12.4.2) is rewritten in the same command, so one undo restores it
    /// with the order. Returns the range count written; `0` when the tree
    /// was left alone (the positional policy, no tree, or an identity
    /// order).
    ///
    /// # Errors
    ///
    /// As [`EditSession::reorder_pages`].
    pub fn reorder_pages_with_labels(
        &mut self,
        new_order: &[usize],
        labels: ReorderedPageLabels,
    ) -> Result<usize, EditError> {
        reorder_pages_with_labels(self.session, new_order, labels)
    }
}

fn reorder_pages_with_labels(
    this: &mut EditSession,
    new_order: &[usize],
    labels: ReorderedPageLabels,
) -> Result<usize, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    let slots = this.page_slots()?;
    let count = slots.len();
    let distinct: BTreeSet<usize> = new_order.iter().copied().filter(|i| *i < count).collect();
    if new_order.len() != count || distinct.len() != count {
        return Err(EditError::NotAPermutation {
            expected: count,
            got: distinct.len(),
        });
    }
    if new_order.iter().copied().eq(0..count) {
        return Ok(0); // identity — nothing to record
    }

    let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
    let mut moved = 0usize;

    // Each leaf slot keeps its position in the tree; the page that
    // occupies it changes.
    for (position, source) in new_order.iter().copied().enumerate() {
        let (Some(target_slot), Some(source_slot)) = (slots.get(position), slots.get(source))
        else {
            continue;
        };
        if target_slot.id == source_slot.id {
            continue;
        }
        moved += 1;

        // Rewrite the destination slot's parent /Kids entry.
        if let Some(parent_id) = target_slot.parent {
            let current_parent = scratch
                .get(&parent_id)
                .and_then(Object::as_dict)
                .cloned()
                .or_else(|| this.value(parent_id).and_then(Object::as_dict).cloned());
            if let Some(mut parent) = current_parent {
                let kids = parent
                    .get(b"Kids")
                    .map(|o| this.resolve_value(o))
                    .and_then(Object::as_array)
                    .map(<[Object]>::to_vec);
                if let Some(mut kids) = kids {
                    if let Some(entry) = kids.get_mut(target_slot.index_in_parent) {
                        *entry = Object::Reference(source_slot.id);
                    }
                    parent.insert(Name::from(b"Kids"), Object::Array(kids));
                    scratch.insert(parent_id, Object::Dict(parent));
                }
            }
        }

        // The moved page's own /Parent, and any attributes it is
        // about to stop inheriting.
        if source_slot.parent == target_slot.parent {
            continue;
        }
        let Some(page) = this
            .value(source_slot.id)
            .and_then(Object::as_dict)
            .cloned()
        else {
            continue;
        };
        let mut updated = page.clone();
        if let Some(new_parent) = target_slot.parent {
            updated.insert(Name::from(b"Parent"), Object::Reference(new_parent));
        }
        for (key, replacement) in
            preserve_inherited(&page, &source_slot.inherited, &target_slot.inherited)
        {
            updated.insert(Name::from(key), replacement);
        }
        scratch.insert(source_slot.id, Object::Dict(updated));
    }

    if scratch.is_empty() {
        return Ok(0);
    }
    let ranges = match labels {
        ReorderedPageLabels::FollowPages => {
            this.reorder_page_labels(count, new_order, &mut scratch)
        }
        _ => 0, // Positional, or a later policy: labels stay by position.
    };
    let objects: Vec<ObjectWrite> = scratch
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: this.core.state.get(&id).cloned(),
            after: Some(value),
        })
        .collect();
    this.commit(Command {
        kind: CommandKind::ReorderPages { count: moved },
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(ranges)
}

impl PageOpsMut<'_> {
    /// **Cut whole pages** — copy them to the clipboard and remove them, as
    /// ONE undo entry (`Pass 171.0`).
    ///
    /// The copy runs first, so a page set that cannot be carried is refused
    /// with nothing deleted — the same contract every other cut verb states.
    ///
    /// # Errors
    ///
    /// Everything [`PageOps::copy_pages`] or [`Self::delete_pages`] raises,
    /// including [`EditError::WouldRemoveEveryPage`]: a document with no pages
    /// is not a document, so cutting all of them is refused rather than
    /// producing one.
    pub fn cut_pages(&mut self, indices: &[usize]) -> Result<crate::pageops::PageClip, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        let clip = this.page_ops().copy_pages(indices)?;
        this.page_ops_mut().delete_pages(indices)?;
        // One command; the relabel is why a count of 1 is passed rather than
        // nothing -- an undo control after a page cut should say "undo cut".
        let _ = this.coalesce_last(1, CommandKind::CutSelection);
        Ok(clip)
    }

    /// **Paste whole pages into this document** (`Pass 171.0`).
    ///
    /// The clip's bytes are parsed as the document they are and every page in
    /// them is spliced in at `position`, through [`Self::insert_pages`] — so
    /// this inherits that verb's entire contract, including its form-field
    /// carry, its disclosure counters and its ONE-undo-entry guarantee.
    ///
    /// # Read the outcome. Two of its fields are invisible in the result.
    ///
    /// `orphaned_widgets` is the one that bites: a field whose widgets were
    /// not all on the pasted pages is not carried (`fields_split`), but its
    /// pasted widgets still arrive through `/Annots`. They draw like fields
    /// and nothing can fill them. `orphaned_widgets_unrecoverable` is the
    /// subset `adopt_widget` cannot even register, because the widget carries
    /// no name or type of its own.
    ///
    /// `source_outline_dropped` and the page-label pair are the others.
    ///
    /// # Errors
    ///
    /// [`EditError::Clip`] when the payload is not a readable PDF — which for
    /// this clip means "not a PDF at all", since the clip format IS one; plus
    /// everything [`Self::insert_pages`] raises.
    pub fn paste_pages(
        &mut self,
        clip: &crate::pageops::PageClip,
        position: crate::pageops::InsertPosition,
    ) -> Result<InsertOutcome, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        let doc = crate::document::Document::from_bytes(clip.bytes.clone())
            .map_err(|e| EditError::Clip(crate::vector::ClipError::Content(e.to_string())))?;
        let view = DocumentView::new(&doc, doc.bytes(), doc.version());
        let pages: Vec<usize> = (0..crate::page_tree::pages_in(&doc)
            .map_err(EditError::PageTree)?
            .len())
            .collect();
        this.page_ops_mut().insert_pages(&view, &pages, position)
    }
}
