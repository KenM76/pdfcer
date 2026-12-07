//! Page geometry: media and crop boxes, resizing and rotation.

use super::PageOpsMut;
use crate::edit::*;

impl PageOpsMut<'_> {
    /// Set one page's `/MediaBox` — the sheet size (§7.7.3.3).
    ///
    /// The entry is written on the **page object itself**, which overrides
    /// any value inherited from an ancestor `Pages` node (§7.7.3.4). That
    /// is both the correct semantics and the minimal-diff choice, and it is
    /// the half of this verb that is easy to get wrong: `MediaBox` is one
    /// of exactly four inheritable attributes, so a "simpler" implementation
    /// that wrote the new size onto the ancestor that currently supplies it
    /// would **resize every sibling page** that inherits from the same node.
    /// `set_media_box_leaves_siblings_alone` is the test that holds it.
    ///
    /// Returns a [`MediaBoxChange`] (see "What this discloses"), even when nothing
    /// was written because the page already had that size.
    ///
    /// # What this verb deliberately does NOT do
    ///
    /// 1. **Content does not move.** Every mark on the page keeps its
    ///    default-user-space coordinates; only the sheet boundary moves.
    ///    Re-centring content on the new sheet is a translation of page
    ///    content and is not this verb.
    /// 2. **Content is not scaled.** Resizing the sheet and rescaling the
    ///    drawing on it are different operations, and conflating them is
    ///    how a "resize" silently alters CAD geometry — the pdf-dimension
    ///    half of project rule 15, which must not happen.
    /// 3. **`/CropBox` is not adjusted**, and §14.11.2.1 is what settles
    ///    it rather than taste. ISO 32000-2 splits the rule onto named
    ///    actors: a writer *"**should** not ordinarily"* let the crop box
    ///    extend beyond the media box, but *"a processor **shall** treat
    ///    the box as its intersection with the media box"* (32000-1
    ///    states the same reader consequence in the bare indicative:
    ///    *"they are effectively reduced to their intersection"*).
    ///
    ///    Because **every** conforming reader intersects, the clamped
    ///    file and the unclamped file **render identically** — so
    ///    clamping buys no behavioural difference at all, and costs a
    ///    byte-diff on an object the operator did not name. §5 wins
    ///    outright. The overhang is **disclosed** in
    ///    [`MediaBoxChange::crop_box_outside`] instead.
    ///
    ///    ⚠️ Nothing in either edition says what a reader does when that
    ///    intersection is **empty** — the corpus files it as a permanent
    ///    ambiguity — so a front end should treat "crop box now disjoint
    ///    from the sheet" as a state to warn about, not one to rely on.
    ///
    /// The standard says nothing about *changing* a boundary box; every choice
    /// here is pdfcer's (§5, rule 4), and the citations support consequences only.
    ///
    /// # The three-way write choice, and why the order matters
    ///
    /// Identical in shape to [`EditSession::set_page_rotation`]'s, for the
    /// identical reason — both write an inheritable Table 30 attribute:
    ///
    /// 1. **The base file's own spelling wins if it means the same
    ///    rectangle.** Resizing a page and resizing it back writes nothing,
    ///    so the document reports itself unmodified and a save is
    ///    byte-identical — §11.1's net-zero rule reached without undo. The
    ///    entry is looked up **physically** rather than through
    ///    [`Dict::get`], which collapses a `null` value to absent
    ///    (§7.3.7); a base `/MediaBox null` must be restored as `null`, or
    ///    "restore" is still a byte change. It also preserves an unusual
    ///    but legal spelling: a base `[841.89 0 0 595.276]` (§7.9.5 permits
    ///    corners in either order) asked for the rectangle it already
    ///    denotes keeps its own corner order, because rewriting it to the
    ///    normalized form would be exactly the silent normalization R33
    ///    forbids.
    /// 2. **Otherwise, if the target equals what the page would
    ///    *inherit*, the page's own entry is removed.** Writing a
    ///    redundant `/MediaBox` onto a page whose ancestor already says
    ///    the same thing modifies an object pdfcer was not asked to modify
    ///    (§5). The inherited value is read from the **current** slot
    ///    walk, not the base one, so this stays correct after a reorder
    ///    has moved the page under a different ancestor. This branch can
    ///    only fire when an ancestor actually supplies a `MediaBox`, so it
    ///    cannot strand a page with no resolvable one — which would break
    ///    §7.7.3.4's *"shall be inherited from an ancestor node"*
    ///    requirement for this Required attribute.
    /// 3. **Otherwise** an explicit normalized entry is written.
    ///
    /// # What this discloses (project rule 4)
    ///
    /// Nothing here is inferred — the operator named the rectangle — but
    /// two consequences of it are invisible in the page view and are
    /// therefore reported rather than left to be discovered:
    ///
    /// * [`MediaBoxChange::crop_box_outside`] — the page's resolved
    ///   `/CropBox`, when the new media box no longer contains it. Table
    ///   30 makes the crop box *"the visible region of default user
    ///   space"* and content *"shall be clipped to"* it, so a crop box
    ///   larger than its medium is a state readers disagree about, and
    ///   the operator cannot see which reading they will get.
    /// * [`MediaBoxChange::lost_area`] — set when the previous media box
    ///   is **not contained** in the new one, i.e. the sheet lost area.
    ///   pdfcer removes no content-stream operator, so this is not
    ///   redaction — **but it is not safely reversible either**, and the
    ///   asymmetry is the part worth reporting. §14.11.2.1's media-box
    ///   bullet says content outside the media box *"**may** safely be
    ///   discarded without affecting the meaning of the PDF file"*: an
    ///   unusually strong permission, because it asserts the discard is
    ///   meaning-preserving. Any other tool the file passes through is
    ///   thereby licensed to drop the overhang for good. Shrinking is
    ///   reversible **in pdfcer**; it is not reversible **in the
    ///   ecosystem**.
    ///
    /// `lost_area` reports that the *sheet* shrank, not that any *content* was in
    /// the lost region: pdfcer has no page-content bounding box to check it with.
    ///
    /// # Errors
    ///
    /// - [`EditError::MediaBoxDegenerate`] — zero-area or non-finite.
    /// - [`EditError::CertificationForbidsChange`] — the same gate
    ///   [`EditSession::rotate_pages`] applies; a page-attribute change is
    ///   a document modification.
    /// - [`EditError::PageOutOfRange`], [`EditError::PageTree`],
    ///   [`EditError::NotADictionary`].
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::document::Document;
    /// use pdfcer_core::edit::{EditSession, MediaBoxEntry};
    /// use pdfcer_core::paper::{Orientation, PaperSize};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let bytes: Vec<u8> =
    ///     include_bytes!("../../../../../fixtures/synthetic/hello.pdf").to_vec();
    /// let mut session = EditSession::new(Document::from_bytes(bytes)?);
    /// let was = session.pages()?[0].media_box;
    ///
    /// // A1 landscape — a drawing sheet.
    /// let sheet = PaperSize::A1.rect_with(Orientation::Landscape);
    /// let change = session.page_ops_mut().set_media_box(0, sheet)?;
    ///
    /// assert_eq!(change.entry, MediaBoxEntry::ExplicitWritten);
    /// assert_eq!(session.pages()?[0].media_box, sheet);
    /// // Growing the sheet loses nothing, and there is no /CropBox to
    /// // strand, so there is nothing to disclose.
    /// assert!(!change.lost_area);
    /// assert_eq!(change.crop_box_outside, None);
    ///
    /// // Back to the original size writes nothing at all: §11.1's
    /// // net-zero rule, reached without undo.
    /// session.page_ops_mut().set_media_box(0, was)?;
    /// assert!(!session.is_modified());
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_media_box(
        &mut self,
        page_index: usize,
        rect: page_tree::Rect,
    ) -> Result<MediaBoxChange, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        // A page-attribute change is a document modification, so it takes
        // the same certification gate `rotate_pages` takes.
        this.check_certification()?;
        let target = normalize_media_box(rect)?;
        let slots = this.page_slots()?;
        let (change, write) = this.media_box_write(page_index, target, &slots)?;
        if let Some(write) = write {
            this.commit(Command {
                kind: CommandKind::SetMediaBox { page_index },
                objects: vec![write],
                removals: Vec::new(),
                trailer: None,
            });
        }
        Ok(change)
    }

    /// Set the **same** `/MediaBox` on several pages as **one** undoable
    /// command.
    ///
    /// The drawing-set operation: a sheet set is resized as a set, and
    /// §11.3 makes one operator gesture one undo entry however many pages
    /// it touched. Calling [`EditSession::set_media_box`] in a loop would
    /// be functionally identical and would leave the operator pressing
    /// Undo once per page — which is why this exists rather than being
    /// left to the caller, and why it mirrors
    /// [`EditSession::rotate_pages`] exactly.
    ///
    /// Returns one [`MediaBoxChange`] per **requested** page, in
    /// ascending page order, including pages whose entry needed no write
    /// (a page already that size still has a crop box and a size
    /// advisory worth reporting, and dropping it would make the returned
    /// list impossible to line up with the requested one).
    ///
    /// `indices` is sorted and de-duplicated first, so a caller may pass
    /// a selection in click order without the same page being written
    /// twice.
    ///
    /// # Errors
    ///
    /// As [`EditSession::set_media_box`]. Refusals are raised **before
    /// anything is committed**: an out-of-range index anywhere in
    /// `indices` leaves the document untouched rather than half-resized.
    pub fn set_media_boxes(
        &mut self,
        indices: &[usize],
        rect: page_tree::Rect,
    ) -> Result<Vec<MediaBoxChange>, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        let target = normalize_media_box(rect)?;

        let mut targets: Vec<usize> = indices.to_vec();
        targets.sort_unstable();
        targets.dedup();

        let slots = this.page_slots()?;
        let mut changes = Vec::with_capacity(targets.len());
        let mut writes: Vec<ObjectWrite> = Vec::new();
        for index in &targets {
            // Every page is computed against the SAME `slots` snapshot,
            // which is correct precisely because none of these writes can
            // change the page tree's shape: `set_media_box` only ever
            // rewrites a leaf page's own dictionary. A verb that could
            // move a page would have to re-walk between writes.
            let (change, write) = this.media_box_write(*index, target, &slots)?;
            changes.push(change);
            if let Some(write) = write {
                writes.push(write);
            }
        }
        if !writes.is_empty() {
            this.commit(Command {
                kind: CommandKind::SetMediaBoxes {
                    count: writes.len(),
                },
                objects: writes,
                removals: Vec::new(),
                trailer: None,
            });
        }
        Ok(changes)
    }

    /// Set or reset `/CropBox` on several pages as **one** undoable
    /// command (ISO 32000-2 §14.11.2, Table 30).
    ///
    /// The crop box is the region every reader shows. Writes go on the
    /// **leaf page**; an inherited value on a `Pages` node is never edited,
    /// because siblings share it (§7.7.3.4). The rules mirror
    /// [`EditSession::set_media_box`]: the base file's own spelling is kept
    /// when it already denotes the result; the own entry is removed when an
    /// ancestor supplies exactly the result.
    ///
    /// Returns one [`CropBoxChange`] per requested page, ascending,
    /// including no-ops. `indices` is sorted and de-duplicated.
    ///
    /// # Errors
    ///
    /// Raised before anything is committed:
    /// - [`EditError::CropBoxEmpty`] — the rectangle has no area, is not
    ///   finite, or misses a page's media box.
    /// - [`EditError::PageOutOfRange`], [`EditError::NotADictionary`].
    /// - the certification gate [`EditSession::rotate_pages`] also takes.
    ///
    /// # Example
    ///
    /// ```
    /// # use pdfcer_core::document::Document;
    /// # use pdfcer_core::edit::{CropBoxEdit, CropBoxEntry, EditSession};
    /// # use pdfcer_core::page_tree::Rect;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let bytes: Vec<u8> =
    ///     include_bytes!("../../../../../fixtures/synthetic/hello.pdf").to_vec();
    /// let mut session = EditSession::new(Document::from_bytes(bytes)?);
    /// let window = Rect::from_corners(10.0, 10.0, 100.0, 100.0);
    /// let changes = session.page_ops_mut().set_crop_boxes(&[0], CropBoxEdit::Set(window))?;
    /// assert_eq!(changes[0].after, window);
    /// assert_eq!(changes[0].entry, CropBoxEntry::ExplicitWritten);
    /// assert_eq!(session.pages()?[0].crop_box, window);
    /// session.page_ops_mut().set_crop_boxes(&[0], CropBoxEdit::Reset)?;
    /// assert!(!session.is_modified(), "set then reset is net zero");
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_crop_boxes(
        &mut self,
        indices: &[usize],
        edit: CropBoxEdit,
    ) -> Result<Vec<CropBoxChange>, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        let mut targets: Vec<usize> = indices.to_vec();
        targets.sort_unstable();
        targets.dedup();

        let slots = this.page_slots()?;
        let pages = this.pages()?;
        let mut changes = Vec::with_capacity(targets.len());
        let mut writes: Vec<ObjectWrite> = Vec::new();
        for &index in &targets {
            let (slot, page) = match (slots.get(index), pages.get(index)) {
                (Some(slot), Some(page)) => (slot, page),
                _ => {
                    return Err(EditError::PageOutOfRange {
                        index,
                        count: slots.len(),
                    });
                }
            };
            let id = slot.id;
            let Some(Object::Dict(current)) = this.value(id) else {
                return Err(EditError::NotADictionary { id, key: "CropBox" });
            };
            let current = current.clone();
            let mut updated = current.clone();
            let change = this.crop_box_update(
                index,
                slot,
                &current,
                &mut updated,
                page.media_box,
                page.media_box,
                edit,
            )?;
            changes.push(change);
            if updated != current {
                writes.push(ObjectWrite {
                    id,
                    before: this.core.state.get(&id).cloned(),
                    after: Some(Object::Dict(updated)),
                });
            }
        }
        if !writes.is_empty() {
            this.commit(Command {
                kind: CommandKind::SetCropBoxes {
                    count: writes.len(),
                },
                objects: writes,
                removals: Vec::new(),
                trailer: None,
            });
        }
        Ok(changes)
    }

    /// Set the same `/MediaBox` on several pages **and** move their
    /// `/CropBox` with it per `follow`, as **one** undoable command.
    ///
    /// The "make the page this size" verb. [`EditSession::set_media_boxes`]
    /// leaves `/CropBox` alone, and since readers show crop ∩ media
    /// (§14.11.2.1), growing a sheet whose crop box equals it shows nothing
    /// new — the shape Word, Acrobat and most CAD exporters write. Each
    /// page gets one write carrying both entries.
    ///
    /// # Errors
    ///
    /// As [`EditSession::set_media_boxes`]. Nothing is committed on error.
    pub fn resize_pages(
        &mut self,
        indices: &[usize],
        rect: page_tree::Rect,
        follow: CropFollow,
    ) -> Result<Vec<PageResize>, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        let target = normalize_media_box(rect)?;
        let mut targets: Vec<usize> = indices.to_vec();
        targets.sort_unstable();
        targets.dedup();

        let slots = this.page_slots()?;
        let pages = this.pages()?;
        let mut results = Vec::with_capacity(targets.len());
        let mut writes: Vec<ObjectWrite> = Vec::new();
        for &index in &targets {
            let (mut media, write) = this.media_box_write(index, target, &slots)?;
            // `media_box_write` has already range-checked `index`.
            let (Some(slot), Some(page)) = (slots.get(index), pages.get(index)) else {
                return Err(EditError::PageOutOfRange {
                    index,
                    count: slots.len(),
                });
            };
            let id = slot.id;
            let Some(Object::Dict(current)) = this.value(id) else {
                return Err(EditError::NotADictionary { id, key: "CropBox" });
            };
            let current = current.clone();
            let mut updated = match write.and_then(|w| w.after) {
                Some(Object::Dict(d)) => d,
                _ => current.clone(),
            };
            let crop = if crop_follows_resize(page, follow) {
                let change = this.crop_box_update(
                    index,
                    slot,
                    &current,
                    &mut updated,
                    page.media_box,
                    target,
                    CropBoxEdit::Set(target),
                )?;
                media.crop_box_outside = None;
                Some(change)
            } else {
                None
            };
            results.push(PageResize { media, crop });
            if updated != current {
                writes.push(ObjectWrite {
                    id,
                    before: this.core.state.get(&id).cloned(),
                    after: Some(Object::Dict(updated)),
                });
            }
        }
        if !writes.is_empty() {
            this.commit(Command {
                kind: CommandKind::ResizePages {
                    count: writes.len(),
                },
                objects: writes,
                removals: Vec::new(),
                trailer: None,
            });
        }
        Ok(results)
    }

    /// Set one page's `/Rotate` to an absolute value (Table 30).
    ///
    /// `degrees` must be a multiple of 90; negative and ≥360 values are
    /// accepted and normalized with a **positive** modulo, because Table
    /// 30 says only *"a multiple of 90"* and `-90` is one (the spec RAG
    /// records this explicitly as a real-world shape).
    ///
    /// The entry is written on the **page object itself**, which
    /// overrides any value inherited from an ancestor `Pages` node
    /// (§7.7.3.4). That is both the correct semantics and the
    /// minimal-diff choice: rotating one page must not rewrite an
    /// ancestor node that governs its siblings.
    ///
    /// ## Rotating back to where you started writes nothing
    ///
    /// When the requested rotation equals the page's **base** effective
    /// rotation, the page object's own `/Rotate` is restored to exactly
    /// what the base file carried — present, absent, or oddly spelled —
    /// rather than an explicit normalized entry being written. Three
    /// things follow, and all three matter:
    ///
    /// - Four quarter-turns net to nothing, so the document reports
    ///   itself unmodified and a save is byte-identical. That is the same
    ///   §11.1 net-zero rule undo relies on, reached without undo.
    /// - A page whose 90° is *inherited* from an ancestor and is set to
    ///   90° does not gain a redundant explicit entry. Writing one would
    ///   be modifying an object pdfcer was not asked to modify — §5's
    ///   invariant, not a nicety.
    /// - A base `/Rotate 450` set to 90° keeps its `450`. It means the
    ///   same thing (Table 30 constrains only "a multiple of 90"), and
    ///   rewriting it to `90` would be exactly the silent normalization
    ///   R33 forbids.
    ///
    /// # Errors
    ///
    /// [`EditError::RotationNotMultipleOf90`], [`EditError::PageOutOfRange`],
    /// [`EditError::PageTree`], or [`EditError::NotADictionary`].
    pub fn set_page_rotation(&mut self, page_index: usize, degrees: i32) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        let write = this.rotation_write(page_index, degrees)?;
        let Some((write, normalized)) = write else {
            return Ok(()); // no-op
        };
        this.commit(Command {
            kind: CommandKind::SetPageRotation {
                page_index,
                degrees: normalized,
            },
            objects: vec![write],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(())
    }

    /// Rotate one page **relative to its current effective rotation**.
    ///
    /// The turn-it-90°-clockwise operation a toolbar button performs.
    /// "Effective" matters: the base value may be inherited from an
    /// ancestor `Pages` node rather than written on the page, and a
    /// relative rotation computed from a missing entry (i.e. from 0)
    /// would visibly jump.
    ///
    /// # Errors
    ///
    /// As [`EditSession::set_page_rotation`].
    pub fn rotate_page_by(&mut self, page_index: usize, delta: i32) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        if delta % 90 != 0 {
            return Err(EditError::RotationNotMultipleOf90 { degrees: delta });
        }
        let pages = this.pages()?;
        let count = pages.len();
        let current = pages
            .get(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })?
            .rotate;
        let target = i64::from(current) + i64::from(delta);
        this.page_ops_mut()
            .set_page_rotation(page_index, i32::from(normalize_rotation(target)))
    }

    /// Turn several pages by the same amount, as **one** undoable
    /// operation.
    ///
    /// `delta` is a relative turn in degrees (a multiple of 90), applied
    /// to each page's own current effective rotation — so a selection of
    /// pages at 0°, 90° and 180° turned by 90° lands at 90°, 180° and
    /// 270°, not all at 90°. That is what a toolbar turn-right button
    /// means, and `core_ops__rotate_pages.md` confirms Acrobat persists
    /// the *"absolute `/Rotate` (existing value + applied increment, mod
    /// 360) — net effect only, not a stored delta."*
    ///
    /// Returns how many pages actually changed; a page already at the
    /// requested rotation contributes nothing, and if none of them
    /// changed, no command reaches the undo stack.
    ///
    /// # Errors
    ///
    /// - [`EditError::CertificationForbidsChange`] — rotating a page is a
    ///   page-attribute change, which Table 254 permits at no `P` value.
    /// - [`EditError::RotationNotMultipleOf90`] (Table 30),
    ///   [`EditError::PageOutOfRange`], [`EditError::PageTree`].
    pub fn rotate_pages(&mut self, indices: &[usize], delta: i32) -> Result<usize, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        if delta % 90 != 0 {
            return Err(EditError::RotationNotMultipleOf90 { degrees: delta });
        }
        let mut targets: Vec<usize> = indices.to_vec();
        targets.sort_unstable();
        targets.dedup();

        let pages = this.pages()?;
        let count = pages.len();
        let mut writes: Vec<ObjectWrite> = Vec::new();
        for index in &targets {
            let current = pages
                .get(*index)
                .ok_or(EditError::PageOutOfRange {
                    index: *index,
                    count,
                })?
                .rotate;
            let target = i64::from(current) + i64::from(delta);
            if let Some((write, _)) =
                this.rotation_write(*index, i32::from(normalize_rotation(target)))?
            {
                writes.push(write);
            }
        }
        let changed = writes.len();
        if changed == 0 {
            return Ok(0);
        }
        this.commit(Command {
            kind: CommandKind::RotatePages {
                count: changed,
                delta,
            },
            objects: writes,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(changed)
    }
}
