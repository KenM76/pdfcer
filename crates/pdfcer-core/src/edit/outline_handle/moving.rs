//! Moving an outline item, with its subtree, to a new place in the outline.

use super::OutlineItemsMut;
use crate::edit::*;

impl OutlineItemsMut<'_> {
    /// Move an existing bookmark within the outline — **reorder** it among
    /// its siblings, or **re-parent** it under a different one, carrying its
    /// whole subtree (`Pass 161.0`). One undo entry.
    ///
    /// # What moves
    ///
    /// **The subtree travels with the item.** This matches
    /// [`Self::delete_outline_item`]'s subtree semantics and, per the Acrobat
    /// reference, Acrobat's own model: its `PDBookmark` unlink/add-child pair
    /// operates on the node, which owns its children wherever `/Parent`
    /// points, and there is no API path that leaves them behind. A chapter
    /// dragged under a different part takes its sections with it.
    ///
    /// # What does NOT change, deliberately
    ///
    /// * **The destination.** A bookmark's `/Dest` or `/A` is where it
    ///   *goes*, not where it *sits*; a move changes position in the tree
    ///   only, and nothing here reads or writes either key. Acrobat agrees —
    ///   moved bookmarks continue to point at the same pages.
    /// * **The item's own expansion state.** Its `/Count` sign is preserved,
    ///   so a collapsed branch arrives collapsed.
    /// * **The destination parent's expansion state**, when it already has
    ///   children. A parent the operator deliberately collapsed stays
    ///   collapsed, and [`Self::set_outline_open`] is the verb for the other
    ///   answer — see its docs for why this is split by verb rather than
    ///   offered as a flag. (The Acrobat reference records this specific case
    ///   as an unsourced GAP, so it is pdfcer's own default, chosen and stated
    ///   rather than inherited.)
    /// * **Every ancestor above the first closed one**, per
    ///   [`EditSession::outline_count_chain`] — including, on a pure reorder,
    ///   *every* ancestor: moving an item among its own siblings changes no
    ///   visible count anywhere, so only the four link keys are rewritten.
    /// * **A `/Count` that was ALREADY WRONG.** This applies a **delta**; it
    ///   does not recompute. A document whose producer wrote a bad count stays
    ///   wrong by exactly the same amount after a move — verified on
    ///   `pdfium`'s `bookmarks.pdf`, which carries a root-count disagreement
    ///   before and after. That is deliberate on two grounds: recomputing
    ///   would rewrite objects the operator did not touch (project rule 3,
    ///   *do not normalise as a side effect of an unrelated edit*), and it
    ///   would **silently mask a producer defect** that
    ///   [`crate::outline::OutlineDiagnostics`] already reports by name. A
    ///   shell wanting the repair should offer it as its own verb, so the
    ///   operator knows a rewrite happened.
    ///
    /// # What DOES change beyond position, and is disclosed
    ///
    /// A destination parent that was a **leaf** becomes **open**, exactly as
    /// in [`Self::add_outline_item`], and the Acrobat reference sources the
    /// same behaviour: a parent with no prior children is left open after one
    /// is added. The alternative is dropping the bookmark into a collapsed
    /// parent where it is invisible the instant the operator put it there.
    /// [`OutlineMove`] carries the facts a shell needs to say so.
    ///
    /// # The dictionaries a move touches, and why none can be skipped
    ///
    /// An outline is a doubly-linked sibling chain inside a tree (§12.3.3
    /// Tables 152–153). Unlinking touches the old `/Prev`'s `/Next` (or the
    /// old parent's `/First`) and the old `/Next`'s `/Prev` (or the old
    /// parent's `/Last`); splicing touches the same four on the new side; the
    /// item's own `/Parent`, `/Prev` and `/Next` are rewritten; and `/Count`
    /// propagates up **both** branches. Leave any one and the tree still
    /// parses — a reader walking `/First` then `/Next` either stops early,
    /// revisits an item, or never terminates.
    ///
    /// The whole edit is computed in a scratch copy first and only the
    /// dictionaries that genuinely differ are committed, so a common ancestor
    /// that loses and regains the same count is **not** rewritten.
    ///
    /// # Errors
    ///
    /// * [`EditError::OutlineRootIsNotAnItem`] — `item_id` is the outline
    ///   root, which has no `/Parent` and cannot be positioned relative to
    ///   anything. Also raised for a `Before`/`After` anchor that is the
    ///   root, for the same reason: the root has no siblings.
    /// * [`EditError::OutlineItemNotFound`] — `item_id`, or the destination
    ///   parent or anchor, is not reachable from this document's outline
    ///   root. Checked by walking `/Parent`, not by guessing from keys — see
    ///   [`EditSession::is_under_outline_root`] for the page-tree bug that motivated
    ///   that choice.
    /// * [`EditError::OutlineMoveIntoOwnSubtree`] — the destination lies
    ///   under the item being moved, which would make `/Parent` a cycle.
    ///   Refused unconditionally; the Acrobat reference could not source what
    ///   Acrobat does here, and a cycle is a defect whatever Acrobat does.
    /// * [`EditError::NotADictionary`] — `item_id` does not resolve to a
    ///   dictionary at all.
    /// * The encryption and certification guards, as every editing verb.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, OutlinePlacement};
    /// # fn demo(session: &mut EditSession, chapter: pdfcer_core::object::ObjId,
    /// #         part: pdfcer_core::object::ObjId)
    /// #     -> Result<(), Box<dyn std::error::Error>> {
    /// // Nest a chapter (and its sections) under a part, at the end.
    /// let report = session.outline_mut().move_outline_item(
    ///     chapter,
    ///     OutlinePlacement::LastChild { parent: Some(part) },
    /// )?;
    /// if report.moved && report.reparented {
    ///     println!("nested {} bookmark(s)", report.visible_items);
    /// }
    /// // Promote it back to the top level, first position.
    /// session.outline_mut().move_outline_item(chapter, OutlinePlacement::FirstChild { parent: None })?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn move_outline_item(
        &mut self,
        item_id: ObjId,
        to: OutlinePlacement,
    ) -> Result<OutlineMove, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;

        // A document with no outline has no item to move, so whatever id the
        // caller is holding did not come from this document's outline.
        let Some((root_id, _)) = this.outline_root() else {
            return Err(EditError::OutlineItemNotFound { id: item_id.num });
        };

        let Some(Object::Dict(item)) = this.value(item_id).cloned() else {
            return Err(EditError::NotADictionary {
                id: item_id,
                key: "Title",
            });
        };
        let old_parent = match item.get(b"Parent") {
            Some(Object::Reference(r)) => *r,
            _ => return Err(EditError::OutlineRootIsNotAnItem { id: item_id }),
        };
        if !this.is_under_outline_root(item_id, root_id) {
            return Err(EditError::OutlineItemNotFound { id: item_id.num });
        }

        let visible = this.visible_outline_count(item_id);
        let unchanged = |from: ObjId| OutlineMove {
            moved: false,
            from_parent: from,
            to_parent: from,
            reparented: false,
            visible_items: visible,
        };

        // "Before/after myself" is where the item already is. Answered here
        // rather than left to fall through, because the anchor's `/Prev` is
        // read AFTER unlinking below and the item's own links are stale by
        // then -- it would resolve to the wrong slot rather than to nothing.
        if let OutlinePlacement::Before { sibling } | OutlinePlacement::After { sibling } = to
            && sibling == item_id
        {
            return Ok(unchanged(old_parent));
        }

        // --- resolve the destination parent -------------------------------
        let new_parent = match to {
            OutlinePlacement::FirstChild { parent } | OutlinePlacement::LastChild { parent } => {
                let p = parent.unwrap_or(root_id);
                if !matches!(this.value(p), Some(Object::Dict(_)))
                    || (p != root_id && !this.is_under_outline_root(p, root_id))
                {
                    return Err(EditError::OutlineItemNotFound { id: p.num });
                }
                p
            }
            OutlinePlacement::Before { sibling } | OutlinePlacement::After { sibling } => {
                if !this.is_under_outline_root(sibling, root_id) {
                    return Err(EditError::OutlineItemNotFound { id: sibling.num });
                }
                match this.value(sibling) {
                    Some(Object::Dict(d)) => match d.get(b"Parent") {
                        Some(Object::Reference(r)) => *r,
                        _ => return Err(EditError::OutlineRootIsNotAnItem { id: sibling }),
                    },
                    _ => return Err(EditError::OutlineItemNotFound { id: sibling.num }),
                }
            }
        };

        // --- the cycle refusal --------------------------------------------
        //
        // Asked UPWARD -- "does the destination's `/Parent` chain reach the
        // item I am moving?" -- and bounded by `MAX_OUTLINE_DEPTH` (32).
        //
        // Not the downward `outline_subtree` test: that walk truncates at
        // `MAX_OUTLINE_ITEMS`, so a destination past the cut would pass as outside
        // the subtree and the move would author a cycle.
        //
        // The upward walk is COMPLETE for anything that can reach here:
        // `is_under_outline_root` has already established that `new_parent` is
        // at most `MAX_OUTLINE_DEPTH` links below the root, so a walk of that
        // many steps from it must pass through every one of its ancestors --
        // including `item_id`, if `item_id` is one.
        let mut cursor = Some(new_parent);
        for _ in 0..=crate::outline::MAX_OUTLINE_DEPTH {
            let Some(id) = cursor else { break };
            if id == item_id {
                return Err(EditError::OutlineMoveIntoOwnSubtree {
                    item: item_id,
                    target: new_parent,
                });
            }
            cursor = match this.value(id) {
                Some(Object::Dict(d)) => match d.get(b"Parent") {
                    Some(Object::Reference(r)) if *r != id => Some(*r),
                    _ => None,
                },
                _ => None,
            };
        }

        let reparented = new_parent != old_parent;

        // --- `/Count` deltas, computed BEFORE anything is mutated ---------
        // Openness does not change during a move (the sign is preserved), so
        // both chains can be walked against the pre-move state and merged.
        // A pure reorder moves nothing between branches, so it has no deltas
        // at all -- not "deltas that cancel", none computed.
        let mut deltas: BTreeMap<ObjId, i64> = BTreeMap::new();
        if reparented {
            let carried = i64::try_from(visible).unwrap_or(i64::MAX);
            for id in this.outline_count_chain(old_parent, root_id) {
                *deltas.entry(id).or_insert(0) -= carried;
            }
            for id in this.outline_count_chain(new_parent, root_id) {
                *deltas.entry(id).or_insert(0) += carried;
            }
        }

        // --- the scratch copy ---------------------------------------------
        // Every read and write below goes through `work`, so the splice sees
        // the POST-unlink state. That is what makes the ordinary case of
        // nudging an item one slot along its own chain correct: the anchor's
        // `/Next` must be the one it has after the hole closed, not before.
        let mut work: BTreeMap<ObjId, Dict> = BTreeMap::new();
        let load = |me: &EditSession, work: &mut BTreeMap<ObjId, Dict>, id: ObjId| -> bool {
            if work.contains_key(&id) {
                return true;
            }
            match me.value(id) {
                Some(Object::Dict(d)) => {
                    let d = d.clone();
                    work.insert(id, d);
                    true
                }
                _ => false,
            }
        };
        let link = |work: &BTreeMap<ObjId, Dict>, id: ObjId, key: &[u8]| -> Option<ObjId> {
            match work.get(&id)?.get(key) {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            }
        };
        let set_or_clear = |d: &mut Dict, key: &[u8], v: Option<ObjId>| match v {
            Some(r) => {
                d.insert(Name::from(key), Object::Reference(r));
            }
            None => {
                d.remove(key);
            }
        };

        load(this, &mut work, item_id);
        load(this, &mut work, old_parent);
        load(this, &mut work, new_parent);
        let old_prev = link(&work, item_id, b"Prev");
        let old_next = link(&work, item_id, b"Next");
        if let Some(p) = old_prev {
            load(this, &mut work, p);
        }
        if let Some(n) = old_next {
            load(this, &mut work, n);
        }

        // --- unlink from the old chain ------------------------------------
        match old_prev {
            Some(p) => {
                if let Some(d) = work.get_mut(&p) {
                    set_or_clear(d, b"Next", old_next);
                }
            }
            None => {
                if let Some(d) = work.get_mut(&old_parent) {
                    set_or_clear(d, b"First", old_next);
                }
            }
        }
        match old_next {
            Some(n) => {
                if let Some(d) = work.get_mut(&n) {
                    set_or_clear(d, b"Prev", old_prev);
                }
            }
            None => {
                if let Some(d) = work.get_mut(&old_parent) {
                    set_or_clear(d, b"Last", old_prev);
                }
            }
        }

        // --- where does it go, in post-unlink terms? -----------------------
        // All four placements reduce to "insert after `anchor`, or become
        // first when there is none", which is the one splice they share.
        let anchor = match to {
            OutlinePlacement::FirstChild { .. } => None,
            OutlinePlacement::LastChild { .. } => link(&work, new_parent, b"Last"),
            OutlinePlacement::After { sibling } => Some(sibling),
            OutlinePlacement::Before { sibling } => {
                load(this, &mut work, sibling);
                link(&work, sibling, b"Prev")
            }
        };

        // A request for the position the item already occupies. Discarding
        // `work` here is what makes a no-op cost nothing: no objects, no undo
        // entry, no dirty set -- see [`OutlineMove::moved`].
        if !reparented && anchor == old_prev {
            return Ok(unchanged(old_parent));
        }

        // --- splice into the new chain ------------------------------------
        if let Some(a) = anchor {
            load(this, &mut work, a);
        }
        let new_next = match anchor {
            Some(a) => link(&work, a, b"Next"),
            None => link(&work, new_parent, b"First"),
        };
        if let Some(n) = new_next {
            load(this, &mut work, n);
        }
        if let Some(d) = work.get_mut(&item_id) {
            d.insert(Name::from(b"Parent"), Object::Reference(new_parent));
            set_or_clear(d, b"Prev", anchor);
            set_or_clear(d, b"Next", new_next);
        }
        match anchor {
            Some(a) => {
                if let Some(d) = work.get_mut(&a) {
                    d.insert(Name::from(b"Next"), Object::Reference(item_id));
                }
            }
            None => {
                if let Some(d) = work.get_mut(&new_parent) {
                    d.insert(Name::from(b"First"), Object::Reference(item_id));
                }
            }
        }
        match new_next {
            Some(n) => {
                if let Some(d) = work.get_mut(&n) {
                    d.insert(Name::from(b"Prev"), Object::Reference(item_id));
                }
            }
            None => {
                if let Some(d) = work.get_mut(&new_parent) {
                    d.insert(Name::from(b"Last"), Object::Reference(item_id));
                }
            }
        }

        // --- apply the merged `/Count` deltas ------------------------------
        for (id, delta) in deltas {
            if delta == 0 {
                continue;
            }
            if !load(this, &mut work, id) {
                continue;
            }
            if let Some(d) = work.get_mut(&id) {
                adjust_outline_count(d, delta);
            }
        }

        // --- commit only what actually differs -----------------------------
        //
        // Not the minimal-diff guard (`dirty_set` diffs against the base revision
        // at save time, §11.1): it keeps `before == after` pairs out of the undo
        // entry. Such a filter is unobservable through the public API, so no test
        // covers it.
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
            return Ok(unchanged(old_parent));
        }
        this.commit(Command {
            kind: CommandKind::EditOutlineItem,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(OutlineMove {
            moved: true,
            from_parent: old_parent,
            to_parent: new_parent,
            reparented,
            visible_items: visible,
        })
    }
}
