//! Moving an outline item, with its subtree, to a new place in the outline.

use super::{OutlineHost, OutlineItemsMut};
use crate::outline_change::{OutlineMove, OutlinePlacement};
use crate::verbs::outline as verbs;
use pdfcer_model::object::ObjId;

impl<H: OutlineHost> OutlineItemsMut<'_, H> {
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
    /// * **Every ancestor above the first closed one** — including, on a pure reorder,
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
    /// * `EditError::OutlineRootIsNotAnItem` — `item_id` is the outline
    ///   root, which has no `/Parent` and cannot be positioned relative to
    ///   anything. Also raised for a `Before`/`After` anchor that is the
    ///   root, for the same reason: the root has no siblings.
    /// * `EditError::OutlineItemNotFound` — `item_id`, or the destination
    ///   parent or anchor, is not reachable from this document's outline
    ///   root. Checked by walking `/Parent`, not by guessing from keys: a page
    ///   carries `/Parent` too.
    /// * `EditError::OutlineMoveIntoOwnSubtree` — the destination lies
    ///   under the item being moved, which would make `/Parent` a cycle.
    ///   Refused unconditionally; the Acrobat reference could not source what
    ///   Acrobat does here, and a cycle is a defect whatever Acrobat does.
    /// * `EditError::NotADictionary` — `item_id` does not resolve to a
    ///   dictionary at all.
    /// * The encryption and certification guards, as every editing verb.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_annot::outline_change::OutlinePlacement;
    /// use pdfcer_annot::verbs::outline::{OutlineHost, OutlineItemsMut};
    /// use pdfcer_model::object::ObjId;
    /// # fn demo<H: OutlineHost>(session: &mut H, chapter: ObjId, part: ObjId)
    /// #     -> Result<(), H::Error> {
    /// // Nest a chapter (and its sections) under a part, at the end.
    /// let report = OutlineItemsMut::new(&mut *session).move_outline_item(
    ///     chapter,
    ///     OutlinePlacement::LastChild { parent: Some(part) },
    /// )?;
    /// if report.moved && report.reparented {
    ///     println!("nested {} bookmark(s)", report.visible_items);
    /// }
    /// // Promote it back to the top level, first position.
    /// OutlineItemsMut::new(&mut *session).move_outline_item(chapter, OutlinePlacement::FirstChild { parent: None })?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn move_outline_item(
        &mut self,
        item_id: ObjId,
        to: OutlinePlacement,
    ) -> Result<OutlineMove, H::Error> {
        Ok(verbs::move_outline_item(self.session, item_id, to)?)
    }
}
