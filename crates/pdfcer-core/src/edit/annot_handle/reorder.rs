//! Reordering annotations on a page.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Put a page's annotations — its `/Annots` array — in a new order,
    /// **moving the references and nothing else**, with three disclosed
    /// exceptions the standard's own `shall`s impose.
    ///
    /// `new_order` lists, in the wanted order, the object id of every
    /// indirect entry the page's `/Annots` currently holds, each exactly
    /// once. The verb rewrites the array so those references appear in that
    /// order. No annotation dictionary is read, written, recreated or
    /// re-registered: a widget keeps its id, its `/Parent` chain, its `/AA`
    /// triggers and its place in `/AcroForm /Fields`, because none of those
    /// live in the array being permuted.
    ///
    /// # Why this verb exists — `/Annots` order and the tab order
    ///
    /// ISO 32000-1 §7.7.3.3 Table 30 defines the page's `/Tabs` entry and
    /// §12.5.1 its values; ISO 32000-2 Table 31 adds `/A`, under which the
    /// `/Annots` array order **is** the tab order. When `/Tabs` is absent —
    /// nearly every page in the wild — **neither edition states any tab
    /// order at all** (no default on the row, no fallback sentence; see the
    /// spec corpus `iso32000__ref__annots_array_order.md` `TAB-N1`), and
    /// readers in practice fall back to the array. So "drag this field above
    /// that one in the tab order" is, at the file level, "swap two references
    /// in one array": one permutation, one undo entry, as
    /// [`crate::edit::PageOpsMut::reorder_pages`]. Cut-and-paste or delete-and-re-add would
    /// lose properties and the object id.
    ///
    /// # Why ids and not indices
    ///
    /// [`crate::edit::PageOpsMut::reorder_pages`] takes indices because a page has no other
    /// stable name. Annotations do — and the index a shell holds is almost
    /// never a raw `/Annots` index: [`crate::annot::page_annotations`] skips
    /// null and non-dictionary entries, so its positions and the array's
    /// diverge on exactly the malformed files where a wrong guess costs
    /// most. An id is checked against the array rather than trusted.
    ///
    /// # What is validated, and what is pinned
    ///
    /// `new_order` must be a permutation of the page's **indirect** entries:
    /// same ids, each once — [`EditError::AnnotsNotAPermutation`] otherwise,
    /// naming the missing, unknown and repeated ids. An array that lists one
    /// object twice is refused as [`EditError::AnnotsDuplicateReference`]
    /// rather than silently de-duplicated.
    ///
    /// Entries that are *not* references — a dictionary written directly
    /// into the array, a stray number — have no id to be named by. They stay
    /// at the index they had, and the reference entries are laid into the
    /// remaining slots in the order given. Their count is disclosed as
    /// [`AnnotsReorder::pinned`], because a list that "did not fully take"
    /// must say so rather than be discovered by tabbing.
    ///
    /// # The three `shall`s a permutation can break, and what is done
    ///
    /// None of them lives in the annotation clause, and all three fail
    /// silently — §7.3.10 turns the damage into `null`, never an error.
    ///
    /// 1. **A `/TrapNet` annotation shall be the last element** (§12.5.6.21,
    ///    restated §14.11.6.2 with the reason: the trap network prints after
    ///    everything else). It is **pinned** to its slot and is not part of
    ///    the permutation. A caller may list it — only as the **last** id,
    ///    which is accepted and dropped — or omit it; listing it anywhere
    ///    else is [`EditError::TrapNetMustStayLast`]. Disclosed as
    ///    [`AnnotsReorder::trap_net_pinned`].
    /// 2. **`/AnnotStates` is an index-parallel array to `/Annots`** (Table
    ///    366 / 2.0 Table 403: *"shall be listed in the same order as the
    ///    annotations in the page's `Annots` array"*, the trap network's own
    ///    entry excluded). It lives in the `/TrapNet` dictionary, so honouring
    ///    it means writing that one annotation — the first exception to "no
    ///    annotation dictionary is written", and the one that keeps a
    ///    prepress staleness check comparing the right states. A present
    ///    array of the wrong length is refused as
    ///    [`EditError::AnnotStatesMismatch`]. Disclosed as
    ///    [`AnnotsReorder::annot_states_permuted`].
    /// 3. **A `/GoToE` target dictionary's `/A` may be a zero-based index
    ///    into this page's `/Annots`** (Table 202 / 2.0 Table 205). Every
    ///    such integer in the document whose `/P` names this page is
    ///    **re-indexed** to the annotation's new position — the second
    ///    exception, and a pure re-index: the smallest change under rule 3
    ///    that keeps an attachment link pointing where its author aimed it.
    ///    Counted in [`AnnotsReorder::goto_e_targets_reindexed`].
    ///
    /// # What is NOT done, deliberately
    ///
    /// **`/Tabs` is read, not written.** The page's entry is reported as
    /// [`AnnotsReorder::tabs`], and under `/R`, `/C` or `/S` the caller is
    /// told that array order is not what a reader tabs by — but the entry
    /// itself is left alone. Writing `/Tabs /A` would state the operator's
    /// order in the file, and that is a change to the page dictionary with
    /// standards consequences of its own: `/A` is a PDF 2.0 value, so
    /// writing it into a 1.x file is a version defect (§7.5.2); and PDF/UA-1
    /// (ISO 14289-1 §7.18.3) requires `/S` on every annotated page, so the
    /// same write turns a conforming document into a non-conforming one.
    /// (PDF/UA-2 §8.9.3.3 permits `A`, `W` or `S`; PDF/A says nothing.)
    /// Recording the order is therefore a separate, explicit act with its
    /// own verb, [`crate::edit::PageOpsMut::set_page_tabs`], not a side effect of a drag — which is also what the parity
    /// reference does: Acrobat's manual tab order is an `/Annots` permutation
    /// with no `/Tabs` written.
    ///
    /// Nothing in the structure tree, `/AcroForm /Fields` or `/CO` is
    /// touched: §14.8.2.3.2 makes logical order independent of array order,
    /// `/Fields` carries no ordering semantics, and `/CO` is calculation
    /// order — sorting it would change arithmetic, not tabbing.
    ///
    /// # One command
    ///
    /// However many entries moved, this is one undo entry — `ARCHITECTURE.md`
    /// §11.3's *"reordering 50 pages in one drag"* case, one level down. An
    /// order identical to the current one records nothing and returns
    /// `moved == 0`.
    ///
    /// # The three shapes of `/Annots`
    ///
    /// Same handling as the append path: an **inline** array is rewritten in
    /// the page dictionary; an **indirect** array owned by this page alone is
    /// rewritten in place, page dictionary untouched; an indirect array
    /// **shared** with another page is copied and this page repointed
    /// ([`AnnotsReorder::array_copied`]), so the other page's order is not
    /// changed behind its back. A page with no `/Annots` has nothing to
    /// reorder: an empty `new_order` succeeds with `entries == 0`, anything
    /// else is not a permutation of nothing.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`].
    /// - [`EditError::PageOutOfRange`].
    /// - [`EditError::AnnotsNotAnArray`] — `/Annots` is present but neither
    ///   an array nor a reference to one.
    /// - [`EditError::AnnotsDuplicateReference`].
    /// - [`EditError::AnnotsNotAPermutation`].
    /// - [`EditError::TrapNetMustStayLast`].
    /// - [`EditError::AnnotStatesMismatch`].
    pub fn reorder_annotations(
        &mut self,
        page_index: usize,
        new_order: &[ObjId],
    ) -> Result<AnnotsReorder, EditError> {
        reorder_annotations(self.session, page_index, new_order)
    }
}

fn reorder_annotations(
    this: &mut EditSession,
    page_index: usize,
    new_order: &[ObjId],
) -> Result<AnnotsReorder, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    let slots = this.page_slots()?;
    let page_id = slots
        .get(page_index)
        .map(|s| s.id)
        .ok_or(EditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?;
    let Some(Object::Dict(page)) = this.value(page_id) else {
        return Err(EditError::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let page = page.clone();
    let tabs = PageTabs::from_entry(page.get(b"Tabs"));

    // The array's current entries, and where they live.
    enum Holder {
        Missing,
        Inline,
        Indirect(ObjId),
    }
    let (entries, holder): (Vec<Object>, Holder) = match page.get(b"Annots") {
        None => (Vec::new(), Holder::Missing),
        Some(Object::Array(arr)) => (arr.clone(), Holder::Inline),
        Some(Object::Reference(array_id)) => match this.value(*array_id) {
            Some(Object::Array(arr)) => (arr.clone(), Holder::Indirect(*array_id)),
            // A dangling reference resolves to null (§7.3.10): no
            // annotations, not a malformed array.
            None | Some(Object::Null) => (Vec::new(), Holder::Missing),
            Some(_) => return Err(EditError::AnnotsNotAnArray { page: page_id }),
        },
        Some(_) => return Err(EditError::AnnotsNotAnArray { page: page_id }),
    };

    // ---- classify every entry: movable reference, pinned trap network,
    //      or pinned non-reference.
    let subtype_of = |s: &EditSession, id: ObjId| -> Option<Vec<u8>> {
        s.value(id)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Subtype"))
            .and_then(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
    };
    let mut movable: Vec<ObjId> = Vec::new();
    let mut seen: HashSet<ObjId> = HashSet::new();
    let mut trap_nets: Vec<(usize, ObjId)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(id) = entry.as_reference() {
            if !seen.insert(id) {
                return Err(EditError::AnnotsDuplicateReference { page_index, id });
            }
            if subtype_of(this, id).as_deref() == Some(b"TrapNet") {
                trap_nets.push((index, id));
            } else {
                movable.push(id);
            }
        }
    }

    // ---- the trap network may be listed LAST, and only last
    // (§12.5.6.21). Anywhere else is a request to print the trap network
    // under the page's other content, which the standard does not allow
    // and the operator did not mean.
    let mut order: Vec<ObjId> = new_order.to_vec();
    let trap_ids: HashSet<ObjId> = trap_nets.iter().map(|(_, id)| *id).collect();
    while let Some(last) = order.last().copied() {
        if trap_ids.contains(&last) {
            order.pop();
        } else {
            break;
        }
    }
    if let Some(id) = order.iter().copied().find(|id| trap_ids.contains(id)) {
        return Err(EditError::TrapNetMustStayLast { page_index, id });
    }

    // ---- validate: the order is a permutation of the movable entries
    let mut listed: HashSet<ObjId> = HashSet::new();
    let mut repeated: Vec<ObjId> = Vec::new();
    let mut unknown: Vec<ObjId> = Vec::new();
    for id in &order {
        if !listed.insert(*id) {
            if !repeated.contains(id) {
                repeated.push(*id);
            }
        } else if !seen.contains(id) {
            unknown.push(*id);
        }
    }
    let missing: Vec<ObjId> = movable
        .iter()
        .copied()
        .filter(|id| !listed.contains(id))
        .collect();
    if !missing.is_empty() || !unknown.is_empty() || !repeated.is_empty() {
        return Err(EditError::AnnotsNotAPermutation {
            page_index,
            expected: movable.len(),
            listed: new_order.len(),
            missing,
            unknown,
            repeated,
        });
    }

    // ---- lay the references into the movable slots, in the new order.
    // `from[p]` is the OLD index of the entry that now sits at `p` — the
    // permutation, kept so the two index-parallel structures below can
    // be moved by exactly the same map rather than a re-derivation.
    let old_index: HashMap<ObjId, usize> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.as_reference().map(|id| (id, i)))
        .collect();
    let mut next = order.iter().copied();
    let mut moved = 0usize;
    let mut non_widgets_moved = 0usize;
    let mut pinned = 0usize;
    let mut reordered: Vec<Object> = Vec::with_capacity(entries.len());
    let mut from: Vec<usize> = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        match entry.as_reference() {
            Some(was) if !trap_ids.contains(&was) => {
                let Some(now) = next.next() else {
                    // Unreachable after validation (same count); kept as
                    // a guard rather than an unwrap so a future edit to
                    // the check above cannot turn this into a panic.
                    reordered.push(entry.clone());
                    from.push(index);
                    continue;
                };
                if now != was {
                    moved += 1;
                    if subtype_of(this, now).as_deref() != Some(b"Widget") {
                        non_widgets_moved += 1;
                    }
                }
                reordered.push(Object::Reference(now));
                from.push(old_index.get(&now).copied().unwrap_or(index));
            }
            Some(_) => {
                // The trap network stays where it is.
                reordered.push(entry.clone());
                from.push(index);
            }
            None => {
                pinned += 1;
                reordered.push(entry.clone());
                from.push(index);
            }
        }
    }
    let trap_net_pinned = !trap_nets.is_empty();

    let unmoved = |tabs: PageTabs, pinned: usize| AnnotsReorder {
        entries: entries.len(),
        moved: 0,
        non_widgets_moved: 0,
        pinned,
        tabs,
        array_copied: false,
        trap_net_pinned,
        annot_states_permuted: false,
        goto_e_targets_reindexed: 0,
    };
    if moved == 0 {
        return Ok(unmoved(tabs, pinned));
    }

    // ---- the write, in whichever object holds the array
    let mut array_copied = false;
    let mut objects: Vec<ObjectWrite> = match holder {
        // Unreachable with moved > 0 (no entries ⇒ nothing moved), but
        // the match must be total and "write nothing" is the honest arm.
        Holder::Missing => Vec::new(),
        Holder::Inline => {
            let mut updated = page.clone();
            updated.insert(Name::from(b"Annots"), Object::Array(reordered));
            vec![this.page_write(page_id, updated)]
        }
        Holder::Indirect(array_id) => {
            if this.annots_array_is_shared(array_id, &slots) {
                array_copied = true;
                let new_id = ObjId::new(this.alloc_number()?, 0);
                let mut updated = page.clone();
                updated.insert(Name::from(b"Annots"), Object::Reference(new_id));
                vec![
                    ObjectWrite {
                        id: new_id,
                        before: None,
                        after: Some(Object::Array(reordered)),
                    },
                    this.page_write(page_id, updated),
                ]
            } else {
                vec![ObjectWrite {
                    id: array_id,
                    before: this.core.state.get(&array_id).cloned(),
                    after: Some(Object::Array(reordered)),
                }]
            }
        }
    };
    if objects.is_empty() {
        return Ok(unmoved(tabs, pinned));
    }

    // ---- `/AnnotStates` follows the same permutation (Table 366/403).
    // The array describes every entry EXCEPT the trap network itself, in
    // `/Annots` order, so its index space is the array's with the
    // trap-network slot removed.
    let mut annot_states_permuted = false;
    if let Some(&(trap_index, trap_id)) = trap_nets.first()
        && let Some(Object::Dict(trap)) = this.value(trap_id)
        && let Some(states) = trap
            .get(b"AnnotStates")
            .map(|o| this.resolve_value(o))
            .and_then(Object::as_array)
            .map(<[Object]>::to_vec)
    {
        let expected = entries.len().saturating_sub(trap_nets.len());
        if states.len() != expected {
            return Err(EditError::AnnotStatesMismatch {
                page_index,
                expected,
                got: states.len(),
            });
        }
        // Map an `/Annots` index to its `/AnnotStates` index: identical
        // below the trap network's slot, one less above it.
        let state_index = |annots_index: usize| -> Option<usize> {
            if annots_index == trap_index {
                None
            } else if annots_index > trap_index {
                Some(annots_index - 1)
            } else {
                Some(annots_index)
            }
        };
        let mut permuted: Vec<Object> = Vec::with_capacity(states.len());
        for (new_index, &old) in from.iter().enumerate() {
            if state_index(new_index).is_none() {
                continue;
            }
            let value = state_index(old)
                .and_then(|i| states.get(i))
                .cloned()
                .unwrap_or(Object::Null);
            permuted.push(value);
        }
        let mut updated = trap.clone();
        updated.insert(Name::from(b"AnnotStates"), Object::Array(permuted));
        objects.push(ObjectWrite {
            id: trap_id,
            before: this.core.state.get(&trap_id).cloned(),
            after: Some(Object::Dict(updated)),
        });
        annot_states_permuted = true;
    }

    // ---- `/GoToE` target dictionaries indexing this page's `/Annots`
    // (Table 202/205): re-index every integer `/A` whose `/P` is this
    // page, wherever in the document the action lives.
    let mut new_index_of_old: Vec<usize> = vec![0; from.len()];
    for (new_index, &old) in from.iter().enumerate() {
        if let Some(slot) = new_index_of_old.get_mut(old) {
            *slot = new_index;
        }
    }
    let goto_e_targets_reindexed =
        this.reindex_goto_e_targets(page_id, page_index, &new_index_of_old, &mut objects);

    this.commit(Command {
        kind: CommandKind::ReorderAnnotations { count: moved },
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(AnnotsReorder {
        entries: entries.len(),
        moved,
        non_widgets_moved,
        pinned,
        tabs,
        array_copied,
        trap_net_pinned,
        annot_states_permuted,
        goto_e_targets_reindexed,
    })
}
