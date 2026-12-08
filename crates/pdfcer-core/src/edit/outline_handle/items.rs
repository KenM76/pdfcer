//! Adding, retitling, opening and deleting outline (bookmark) items.

use super::OutlineItemsMut;
use crate::edit::*;

impl OutlineItemsMut<'_> {
    /// Rename an existing outline item — its `/Title` (`Pass 156.0`).
    ///
    /// The commonest bookmark edit and the one with no structural risk: a
    /// title is a text string (§7.9.2) on one dictionary, and nothing in the
    /// `/First`/`/Last`/`/Next`/`/Prev`/`/Count` machinery depends on it.
    ///
    /// Encoded through `crate::textstring`, so non-ASCII titles survive.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, and
    /// [`EditError::NotADictionary`] if the id is not an outline item.
    pub fn set_outline_title(&mut self, item_id: ObjId, title: &str) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        let Some(Object::Dict(dict)) = this.value(item_id) else {
            return Err(EditError::NotADictionary {
                id: item_id,
                key: "Title",
            });
        };
        let mut updated = dict.clone();
        updated.insert(
            Name::from(b"Title"),
            Object::String(encode_text_string(title)),
        );
        this.commit(Command {
            kind: CommandKind::EditOutlineItem,
            objects: vec![ObjectWrite {
                id: item_id,
                before: this.core.state.get(&item_id).cloned(),
                after: Some(Object::Dict(updated)),
            }],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(())
    }

    /// Delete an outline item **and everything under it** (`Pass 156.0`).
    ///
    /// # Why the subtree goes too, rather than being promoted
    ///
    /// Acrobat deletes the subtree, and the alternative is worse than it
    /// sounds: promoting orphaned children to the deleted item's parent
    /// silently *reorganises* a document's navigation, and an operator who
    /// deleted one chapter heading would find its ten sections spliced into
    /// the top level. Deleting what was asked for is the predictable act.
    ///
    /// # What has to stay consistent, and why this is not a `remove` call
    ///
    /// An outline is a doubly-linked sibling chain inside a tree
    /// (§12.3.3 Tables 152–153). Removing one node touches **five** other
    /// dictionaries at least:
    ///
    /// * the previous sibling's `/Next` (or the parent's `/First` if none),
    /// * the next sibling's `/Prev` (or the parent's `/Last` if none),
    /// * every OPEN ancestor's `/Count`, by the number of visible items lost,
    /// * the root's `/Count`, which counts a different quantity.
    ///
    /// Leave any one and the tree is still parseable but wrong — a reader
    /// walks `/First` then `/Next` and either stops early or revisits.
    ///
    /// # Errors
    ///
    /// As [`Self::set_outline_title`], plus a refusal if `item_id` is the
    /// outline ROOT: the root is not an item, has no `/Parent`, and deleting
    /// it means deleting the outline — a different act with a different verb.
    pub fn delete_outline_item(&mut self, item_id: ObjId) -> Result<usize, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;

        let Some(Object::Dict(item)) = this.value(item_id).cloned() else {
            return Err(EditError::NotADictionary {
                id: item_id,
                key: "Title",
            });
        };
        let parent_id = match item.get(b"Parent") {
            Some(Object::Reference(r)) => *r,
            // No `/Parent` means this IS the outline root (Table 152), not an
            // item: the root carries no `/Title` and its `/Count` counts a
            // different quantity. Deleting it deletes the whole outline, a
            // different act that gets its own verb when it is wanted.
            _ => return Err(EditError::OutlineRootIsNotAnItem { id: item_id }),
        };

        // Everything under the item, plus the item. Collected BEFORE anything
        // is unlinked, because the walk uses the links being removed.
        let subtree = this.outline_subtree(item_id);

        // `/First` and `/Next` must name outline items (§12.3.3 Tables 152-153),
        // and a `/Page` also carries `/Parent`, so the whole collected subtree is
        // guarded, not just the entry.
        this.refuse_if_in_page_tree("the outline item", &subtree)?;

        let visible_lost = this.visible_outline_count(item_id);

        let prev = match item.get(b"Prev") {
            Some(Object::Reference(r)) => Some(*r),
            _ => None,
        };
        let next = match item.get(b"Next") {
            Some(Object::Reference(r)) => Some(*r),
            _ => None,
        };

        let mut writes: Vec<ObjectWrite> = Vec::new();
        let patch = |me: &EditSession, id: ObjId, f: &dyn Fn(&mut Dict)| -> Option<ObjectWrite> {
            let Some(Object::Dict(d)) = me.value(id) else {
                return None;
            };
            let mut d = d.clone();
            f(&mut d);
            Some(ObjectWrite {
                id,
                before: me.core.state.get(&id).cloned(),
                after: Some(Object::Dict(d)),
            })
        };

        // Relink the siblings around the hole.
        if let Some(p) = prev
            && let Some(w) = patch(this, p, &|d: &mut Dict| match next {
                Some(n) => {
                    d.insert(Name::from(b"Next"), Object::Reference(n));
                }
                None => {
                    d.remove(b"Next");
                }
            })
        {
            writes.push(w);
        }
        if let Some(nx) = next
            && let Some(w) = patch(this, nx, &|d: &mut Dict| match prev {
                Some(p) => {
                    d.insert(Name::from(b"Prev"), Object::Reference(p));
                }
                None => {
                    d.remove(b"Prev");
                }
            })
        {
            writes.push(w);
        }

        // The parent's own ends, and its /Count.
        if let Some(w) = patch(this, parent_id, &|d: &mut Dict| {
            if prev.is_none() {
                match next {
                    Some(n) => {
                        d.insert(Name::from(b"First"), Object::Reference(n));
                    }
                    None => {
                        d.remove(b"First");
                    }
                }
            }
            if next.is_none() {
                match prev {
                    Some(p) => {
                        d.insert(Name::from(b"Last"), Object::Reference(p));
                    }
                    None => {
                        d.remove(b"Last");
                    }
                }
            }
            adjust_outline_count(d, -(visible_lost as i64));
        }) {
            writes.push(w);
        }

        // Then every ancestor above it, stopping at the first closed one --
        // above that nothing visible changed and rewriting would break
        // minimal-diff. Same cycle guard as `add_outline_item`.
        let mut cursor = match this.value(parent_id) {
            Some(Object::Dict(d)) => match d.get(b"Parent") {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            },
            _ => None,
        };
        let mut open = matches!(
            this.value(parent_id),
            Some(Object::Dict(d)) if !matches!(d.get(b"Count"), Some(Object::Integer(n)) if *n < 0)
        );
        let mut guard = 0usize;
        while open {
            let Some(id) = cursor else { break };
            guard += 1;
            if guard > crate::outline::MAX_OUTLINE_DEPTH {
                break;
            }
            let Some(Object::Dict(d)) = this.value(id).cloned() else {
                break;
            };
            let mut d = d;
            open = adjust_outline_count(&mut d, -(visible_lost as i64));
            cursor = match d.get(b"Parent") {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            };
            writes.push(ObjectWrite {
                id,
                before: this.core.state.get(&id).cloned(),
                after: Some(Object::Dict(d)),
            });
        }

        let removed = subtree.len();
        this.commit(Command {
            kind: CommandKind::EditOutlineItem,
            objects: writes,
            removals: subtree
                .iter()
                .map(|id| Removal {
                    id: *id,
                    was_deleted: this.core.deleted.contains(id),
                    is_deleted: true,
                })
                .collect(),
            trailer: None,
        });
        Ok(removed)
    }

    /// Append a bookmark to the document outline (§12.3.3), creating the
    /// outline itself if the document has none. Returns the new item's
    /// [`ObjId`]. One undo entry.
    ///
    /// `parent` is `None` for a top-level bookmark, or an existing item's id
    /// to nest under. The item is appended **last** among its siblings, which
    /// is the order a shell rebuilding a subtree top-down reads them in.
    ///
    /// # `/Count` IS TWO DIFFERENT QUANTITIES
    ///
    /// The spec digest opens with this because it is the single easiest
    /// thing here to get wrong:
    ///
    /// | | root `/Outlines` | an item |
    /// |---|---|---|
    /// | `/Count` counts | visible items at **every** level, **including** top-level | visible **descendants**, **excluding** itself |
    /// | absent means | no open items | the item is a **leaf** |
    ///
    /// On an item the **sign carries the open/closed state** — there is no
    /// `/Open` key, so the sign is the only carrier. Positive is open;
    /// negative is closed, the magnitude being the count it *would* have if
    /// opened, which is how a file preserves a collapsed subtree's expansion
    /// state across a save.
    ///
    /// # What that means for propagation, which is the whole of the work
    ///
    /// A new item is visible only if **every** ancestor is open, so the count
    /// does not simply increment all the way to the root:
    ///
    /// - the immediate parent's **magnitude** always gains 1 — a closed
    ///   parent's count is what it *would* be, so it grows too;
    /// - an ancestor above gains 1 only while every node **between** it and
    ///   the new item is open — a closed node contributes exactly 1 (itself)
    ///   to its own parent no matter how large its subtree becomes, so the
    ///   walk stops at the first closed node;
    /// - the root gains 1 on that same condition.
    ///
    /// A parent that was a **leaf** gains `/Count 1` and so becomes **open**.
    /// That is an authoring choice, not a spec requirement: the alternative
    /// is adding a child into a collapsed parent, which hides the thing the
    /// operator just made.
    ///
    /// # Errors
    ///
    /// - [`EditError::OutlineItemNotFound`] — `parent` is not an outline item
    ///   in this document. Refused rather than silently re-parented to the
    ///   root, which would put the bookmark somewhere nobody asked for.
    /// - [`EditError::UnsupportedDestination`] — a destination pdfcer cannot
    ///   author. [`Destination::Page`](crate::outline::Destination::Page) and
    ///   [`Destination::Named`](crate::outline::Destination::Named) are
    ///   written; `Remote`, `UnmappedPage` and `NonNavigation` are refused
    ///   **by name** rather than dropped, because a bookmark that scrolls
    ///   nowhere still looks like a working bookmark.
    /// - [`EditError::NamedDestinationNotFound`] — a `Named` destination
    ///   whose key nothing defines. Define it first with
    ///   [`LinksMut::add_named_destination`]; the order is the caller's to
    ///   choose, and refusing a forward reference is what keeps a bookmark
    ///   from silently pointing at nothing.
    /// - [`EditError::PageOutOfRange`] — the destination names a page the
    ///   document does not have.
    /// - The encryption and certification guards.
    pub fn add_outline_item(
        &mut self,
        parent: Option<ObjId>,
        title: &str,
        destination: Option<crate::outline::Destination>,
    ) -> Result<ObjId, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;

        // Resolve and refuse BEFORE allocating anything, so a refusal leaves
        // the session byte-for-byte untouched.
        let dest_obj = match &destination {
            None => None,
            Some(crate::outline::Destination::Page { page_index, view }) => {
                let slots = this.page_slots().map_err(|_| EditError::PageOutOfRange {
                    index: *page_index,
                    count: 0,
                })?;
                let slot = slots.get(*page_index).ok_or(EditError::PageOutOfRange {
                    index: *page_index,
                    count: slots.len(),
                })?;
                let array = dest_array(slot.id, view)
                    .map_err(|kind| EditError::UnsupportedDestination { kind })?;
                Some(Object::Array(array))
            }
            // A named destination is written as the KEY, not resolved to
            // the page it currently points at.
            //
            // Resolving it would bake a page that goes stale on the next page move,
            // which is what named destinations (§12.3.2.3) exist to prevent.
            // The type IS the namespace selector (§12.3.2.3): a string for
            // a `/Names` tree entry, a name object for a legacy `/Dests` one.
            Some(crate::outline::Destination::Named { name }) => {
                Some(this.named_destination_reference(name)?)
            }
            Some(other) => {
                return Err(EditError::UnsupportedDestination {
                    kind: destination_kind(other),
                });
            }
        };

        let mut writes: BTreeMap<ObjId, Object> = BTreeMap::new();

        // The root outline dictionary, created if the document has none.
        // `<< /Type /Outlines >>` with no /First, /Last or /Count is a legal
        // empty outline, so the created-from-nothing case needs no further
        // special-casing below.
        let catalog_id = this.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let mut root_dirty = false;
        let (root_id, mut root) = match this.outline_root() {
            Some(pair) => pair,
            None => {
                let Some(Object::Dict(mut catalog)) = this.value(catalog_id).cloned() else {
                    return Err(EditError::NotADictionary {
                        id: catalog_id,
                        key: "Root",
                    });
                };
                let id = ObjId::new(this.alloc_number()?, 0);
                catalog.insert(Name::from(b"Outlines"), Object::Reference(id));
                writes.insert(catalog_id, Object::Dict(catalog));
                let mut d = Dict::new();
                d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Outlines")));
                root_dirty = true;
                (id, d)
            }
        };

        let new_id = ObjId::new(this.alloc_number()?, 0);
        let parent_id = parent.unwrap_or(root_id);
        let parent_is_root = parent_id == root_id;

        let mut parent_dict = if parent_is_root {
            root.clone()
        } else {
            match this.value(parent_id).cloned() {
                Some(Object::Dict(d)) if this.is_under_outline_root(parent_id, root_id) => d,
                _ => return Err(EditError::OutlineItemNotFound { id: parent_id.num }),
            }
        };

        // --- splice in as the LAST sibling --------------------------------
        let prev_last = match parent_dict.get(b"Last") {
            Some(Object::Reference(r)) => Some(*r),
            _ => None,
        };
        let mut item = Dict::new();
        item.insert(
            Name::from(b"Title"),
            Object::String(encode_text_string(title)),
        );
        item.insert(Name::from(b"Parent"), Object::Reference(parent_id));
        if let Some(d) = dest_obj {
            item.insert(Name::from(b"Dest"), d);
        }
        if let Some(prev) = prev_last {
            item.insert(Name::from(b"Prev"), Object::Reference(prev));
            let Some(Object::Dict(mut pd)) = this.value(prev).cloned() else {
                return Err(EditError::OutlineItemNotFound { id: prev.num });
            };
            pd.insert(Name::from(b"Next"), Object::Reference(new_id));
            writes.insert(prev, Object::Dict(pd));
        } else {
            parent_dict.insert(Name::from(b"First"), Object::Reference(new_id));
        }
        parent_dict.insert(Name::from(b"Last"), Object::Reference(new_id));
        writes.insert(new_id, Object::Dict(item));

        // --- /Count up the chain, per this method's docs -------------------
        let parent_open = bump_outline_count(&mut parent_dict);
        if parent_is_root {
            root = parent_dict;
            root_dirty = true;
        } else {
            let mut cursor = match parent_dict.get(b"Parent") {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            };
            writes.insert(parent_id, Object::Dict(parent_dict));
            // Stop at the first closed node: above it nothing changes, and
            // writing an unchanged object would violate minimal-diff.
            //
            // `guard` is the cycle guard, not a nesting policy. A `/Parent`
            // chain in a damaged or hostile file can be a **cycle**, and this
            // walk follows `/Parent` unconditionally — `ARCHITECTURE.md`
            // §10's recursive-walker rule, almost verbatim.
            //
            // It reuses `outline::MAX_OUTLINE_DEPTH` so the writer never walks past
            // what the reader shows.
            let mut visible = parent_open;
            let mut guard = 0usize;
            while visible {
                let Some(id) = cursor else { break };
                guard += 1;
                if guard > crate::outline::MAX_OUTLINE_DEPTH {
                    break;
                }
                if id == root_id {
                    bump_outline_count(&mut root);
                    root_dirty = true;
                    break;
                }
                let Some(Object::Dict(mut d)) = this.value(id).cloned() else {
                    break;
                };
                visible = bump_outline_count(&mut d);
                cursor = match d.get(b"Parent") {
                    Some(Object::Reference(r)) => Some(*r),
                    _ => None,
                };
                writes.insert(id, Object::Dict(d));
            }
        }
        if root_dirty {
            writes.insert(root_id, Object::Dict(root));
        }

        let objects: Vec<ObjectWrite> = writes
            .into_iter()
            .map(|(id, value)| ObjectWrite {
                id,
                before: this.core.state.get(&id).cloned(),
                after: Some(value),
            })
            .collect();
        this.commit(Command {
            kind: CommandKind::AddOutlineItem,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(new_id)
    }

    /// Expand or collapse a bookmark, preserving the count it would have if
    /// opened (`Pass 161.0`). One undo entry. Returns whether anything
    /// changed.
    ///
    /// # Why this is a verb and not a flag on [`Self::move_outline_item`]
    ///
    /// Acrobat's behaviour on a move into a collapsed parent is unsourced, and
    /// both answers are defensible. A shell wanting reveal-on-drop calls both
    /// verbs and gets two undo entries, so the expansion can be undone alone.
    ///
    /// # `/Count` is two quantities and this touches both
    ///
    /// On the item, the **sign** carries the state and the magnitude is what
    /// would be visible (§12.3.3 Table 153). Flipping the sign therefore
    /// changes what the item contributes to its parent by exactly the
    /// magnitude: a closed node contributes 1 (itself); an open one
    /// contributes `1 + magnitude`. So expanding a node with magnitude 7 adds
    /// **7** to every ancestor up to the first closed one — not 1, and not 8.
    ///
    /// # A leaf is not "collapsed"
    ///
    /// An item with no descendants carries no `/Count` at all (Table 153
    /// makes it *"required if the item has any descendants"*), and there is
    /// nothing to expand or collapse. Reported as `false` — no change — not
    /// as an error: asking a leaf to expand is what a "collapse all" sweep
    /// does to every row it walks, and refusing would make the sweep's caller
    /// filter first for no gain.
    ///
    /// # Errors
    ///
    /// As [`Self::move_outline_item`]: the encryption and certification
    /// guards, [`EditError::NotADictionary`], and
    /// [`EditError::OutlineRootIsNotAnItem`] — the ROOT's `/Count` is the
    /// other quantity (it counts visible items at every level and *"cannot be
    /// negative"*), so it has no open/closed state to set.
    pub fn set_outline_open(&mut self, item_id: ObjId, open: bool) -> Result<bool, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;

        let Some((root_id, _)) = this.outline_root() else {
            return Err(EditError::OutlineItemNotFound { id: item_id.num });
        };
        let Some(Object::Dict(item)) = this.value(item_id).cloned() else {
            return Err(EditError::NotADictionary {
                id: item_id,
                key: "Count",
            });
        };
        let parent_id = match item.get(b"Parent") {
            Some(Object::Reference(r)) => *r,
            _ => return Err(EditError::OutlineRootIsNotAnItem { id: item_id }),
        };
        if !this.is_under_outline_root(item_id, root_id) {
            return Err(EditError::OutlineItemNotFound { id: item_id.num });
        }

        let current = match item.get(b"Count") {
            Some(Object::Integer(n)) => *n,
            // A leaf: nothing to expand, nothing to collapse.
            _ => return Ok(false),
        };
        if current == 0 || (current > 0) == open {
            return Ok(false);
        }
        let magnitude = current.saturating_abs();

        let mut work: BTreeMap<ObjId, Dict> = BTreeMap::new();
        let mut flipped = item.clone();
        flipped.insert(
            Name::from(b"Count"),
            Object::Integer(if open { magnitude } else { -magnitude }),
        );
        work.insert(item_id, flipped);

        // Opening reveals `magnitude` more items to every ancestor that can
        // see them; closing hides the same number. THE MAGNITUDE, not 1: a
        // closed node contributes 1 to its parent and an open one contributes
        // `1 + magnitude`, so flipping the sign moves exactly `magnitude`.
        let delta = if open { magnitude } else { -magnitude };
        for id in this.outline_count_chain(parent_id, root_id) {
            let Some(Object::Dict(d)) = this.value(id) else {
                continue;
            };
            let mut d = d.clone();
            adjust_outline_count(&mut d, delta);
            work.insert(id, d);
        }

        let mut objects: Vec<ObjectWrite> = Vec::new();
        for (id, d) in work {
            let after = Object::Dict(d);
            if this.value(id) == Some(&after) {
                continue;
            }
            objects.push(ObjectWrite {
                id,
                before: this.core.state.get(&id).cloned(),
                after: Some(after),
            });
        }
        if objects.is_empty() {
            return Ok(false);
        }
        this.commit(Command {
            kind: CommandKind::EditOutlineItem,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(true)
    }
}
