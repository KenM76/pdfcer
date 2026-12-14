//! What the field delete and rename verbs report.

/// What a field or widget deletion actually did (decision 020 §3.6.3).
///
/// Returned rather than inferred, because the two facts an operator cannot
/// see afterwards — that a selection was cleared, and that emptied grouping
/// nodes went with it — are exactly the ones that change what the document
/// means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldDeletion {
    /// Widget annotations un-listed from their pages and deleted.
    pub widgets_removed: usize,
    /// The field itself was removed from the form — either because the whole
    /// field was the target, or because its last widget was.
    pub field_removed: bool,
    /// **§3.6.3's disclosure.** The deleted widget held the field's `/V`, so
    /// the value pointed at a state no remaining widget could display. `/V`
    /// was set to `/Off` and every remaining kid's `/AS` with it.
    ///
    /// Silently leaving the dangling `/V` would be sneaky; silently clearing
    /// it would also be. Hence a fact the caller must surface.
    pub selection_cleared: bool,
    /// Grouping nodes that became childless and were pruned with the field.
    ///
    /// Not cosmetic: a named node with nothing under it still occupies its
    /// slot in the §12.7.3.2 FQN space, so leaving one behind would refuse a
    /// later field that wanted the name.
    pub emptied_parents: usize,
    /// **Button actions left naming a field that no longer exists**
    /// (`Pass 184.0`), counted as name strings.
    ///
    /// `/ResetForm` and `/SubmitForm` name their targets in `/Fields`, and
    /// `/Hide` names its in `/T`, as fully-qualified **name strings**. This
    /// deletion did not repair them, so each one is a button that will do
    /// less than it says when pressed.
    ///
    /// # Counted and NOT repaired, and that asymmetry is the point
    ///
    /// [`FieldRename::action_targets_retargeted`] uses the same traversal and
    /// **does** repair, because a rename supplies the new name and the
    /// rewrite is a substitution. A deletion supplies nothing: *"what should
    /// this button reset instead?"* has no correct answer, and removing the
    /// name from the list would silently change what the button does to the
    /// remaining fields. pdfcer reports and leaves it, which is the same
    /// posture `DeleteOutcome::dangling` takes for bookmarks and links.
    ///
    /// # And `census_dangling` CANNOT SEE THIS
    ///
    /// A name string leaves **no dangling object reference**, so the graph
    /// census — which `Pass 183.0` widened from link annotations to every
    /// annotation subtype — is structurally blind to it. The two counts
    /// answer different questions about the same deletion and neither
    /// subsumes the other.
    ///
    /// **JavaScript is not counted.** A script naming the deleted field is
    /// equally broken and pdfcer neither reads nor rewrites script bodies
    /// (`R55`), so this number is a floor for scripted forms rather than a
    /// total.
    pub action_targets_orphaned: usize,
}

/// What deleting a **grouping node** would remove, or did remove.
///
/// # Why this is a named type and not a `usize`
///
/// Deleting a terminal field removes the thing the operator pointed at.
/// Deleting a grouping node removes **fields they did not name** — every
/// terminal beneath it, however deep. `Personal` looks like one row in a
/// tree and may be five fields, eleven widgets and three intermediate
/// nodes. A caller that reports "deleted Personal" has told the operator
/// almost nothing about what just happened to their document.
///
/// So the terminals are carried **by name**, not counted. A count answers
/// "how much went"; only the names answer "did the right thing go", which
/// is the question an operator asks before confirming a destructive act on
/// a subtree they cannot see the inside of. This is `R181`'s principle
/// applied at the point a count would have been the easy choice.
///
/// # The three numbers are genuinely different quantities
///
/// `terminals` and `nodes_removed` do not overlap and neither implies the
/// other: a grouping node has no type and no presence of its own (Table
/// 220), so it is an object that vanishes without being a field anyone
/// could have filled. `widgets_removed` is a third count again — a
/// terminal may carry several widgets across several pages, so it is
/// bounded below by `terminals.len()` and not by anything above.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldGroupDeletion {
    /// The fully-qualified name of the grouping node itself.
    pub group_name: String,
    /// Fully-qualified names of every **terminal** field removed, in the
    /// deepest-first order [`crate::forms::AcroForm::groups`] uses.
    ///
    /// By name rather than by count — see the type's own documentation.
    /// Empty is impossible for a resolvable group: a node with no terminals
    /// beneath it is not a grouping node, it is a node the last deletion
    /// failed to prune, and `EditError::FieldNotFound` is the honest
    /// answer for a name that reaches one.
    pub terminals: Vec<String>,
    /// Widget annotations un-listed from their pages and deleted.
    ///
    /// Not derivable from `terminals.len()`: one terminal may own several
    /// widgets on several pages (§12.7.3.1's split field/widget shape).
    pub widgets_removed: usize,
    /// Grouping-node objects removed, **including the named node itself**
    /// and every intermediate node the removal emptied.
    ///
    /// This is what the cascade ACTUALLY emptied, not a prediction.
    pub nodes_removed: usize,
    /// **Button actions left naming a field this deletion removed**
    /// (`Pass 184.0`), counted as name strings.
    ///
    /// The subtree version of
    /// [`FieldDeletion::action_targets_orphaned`] — read that field for why
    /// this counts and does not repair, and for why
    /// `crate::pageops::references::census_dangling` cannot see any of it.
    ///
    /// Matched by **prefix**, not by exact name: deleting `Address` takes
    /// `Address.City` with it, so an action naming either is orphaned. That
    /// is the same subtree [`Self::terminals`] lists, reached through a
    /// different door.
    ///
    /// # Always `0` on a preview
    ///
    /// **Not a count of zero — a "not measured".**
    /// `EditSession::field_group_deletion_preview` answers *"what would go"*
    /// from the field tree alone, and this number needs a sweep of every
    /// object in the document. Running one for a question nothing displays
    /// yet would make the preview cost scale with the file rather than with
    /// the subtree. Read it from the deletion, never from the preview.
    pub action_targets_orphaned: usize,
    /// The fully-qualified names of those grouping nodes, deepest-first.
    pub nodes: Vec<String>,
}

/// What a `EditSession::rename_field` changed.
///
/// # Why a rename is ONE object write, and this struct exists to say what
/// else moved
///
/// §12.7.3.2 builds the fully-qualified name by walking DOWN the tree and
/// appending each node's partial name `/T`. So changing one node's `/T`
/// re-derives the FQN of that node **and of every descendant**, without
/// touching a single descendant object. The write is one dictionary; the
/// consequence is a subtree.
///
/// That is exactly the shape rule 4 exists for. An operator who renames
/// `Address` and is not told that `Address.City` is now `Location.City` has
/// had six fields renamed by a one-field request.
/// [`descendants_renamed`](Self::descendants_renamed) is that disclosure, and
/// it is why the count is returned rather than discarded.
///
/// **What that breaks, narrowed 2026-08-30.** This paragraph used to end
/// *"every FDF, every JavaScript reference and every submit mapping that
/// named them is now pointing at nothing"*, and the last third stopped being
/// true when `Pass 184.0` taught a rename to repair its own button actions —
/// see [`Self::action_targets_retargeted`]. An **FDF** and a **JavaScript**
/// still break, and still silently.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldRename {
    /// The fully-qualified name before the rename.
    pub from: String,
    /// The fully-qualified name after it.
    pub to: String,
    /// Descendant fields whose fully-qualified name changed as a consequence,
    /// **without any of their own objects being written**.
    ///
    /// Zero for a terminal field with no children — the common case, and the
    /// one where the operator's mental model and the effect coincide.
    pub descendants_renamed: usize,
    /// **How many action target names this rename REPAIRED**
    /// (`Pass 184.0`).
    ///
    /// # This field replaced a categorical one, six hours old, and the
    /// supersession is recorded rather than silently applied
    ///
    /// It shipped that morning as `actions_not_retargeted`: *every* action in
    /// the document, an upper bound, because pdfcer could not yet tell which
    /// of them named this field. That was the honest number available without
    /// a traversal, and it is now the wrong one — an upper bound is worth
    /// stating only while the exact answer does not exist. **A shell reading
    /// the old name will not compile**, which is the outcome to want: a
    /// renamed field whose meaning changed is worse than one that vanished.
    ///
    /// `/ResetForm` and `/SubmitForm` name their targets in `/Fields`, and
    /// `/Hide` names its in `/T`, as **fully-qualified name strings** —
    /// pdfcer's own deliberate choice (`EditSession::set_button_action`),
    /// because a name survives a field being renumbered or copied between
    /// documents where an indirect reference does not.
    ///
    /// **A rename is the one operation that breaks that choice.** So this
    /// rename repairs them, in the same undoable command as the `/T` write,
    /// and this is how many name strings it rewrote.
    ///
    /// # Why repair is right HERE and refusing to repair is right on a delete
    ///
    /// pdfcer knows both the old name and the new one exactly, so rewriting
    /// the string is a **substitution, not a guess**. A *deleted* field has no
    /// such answer — "what did the author mean this button to reset now?" has
    /// no correct value — so [`FieldDeletion::action_targets_orphaned`]
    /// counts and does not repair. Same traversal, opposite conclusion, and
    /// the difference is whether pdfcer has to invent anything.
    ///
    /// # It counts NAME STRINGS, not buttons
    ///
    /// One button naming three fields, all renamed, is three. One field named
    /// by three buttons is also three. The number an operator wants is
    /// usually the second reading, and pdfcer does not distinguish them —
    /// stated here rather than left to be inferred from a plausible-looking
    /// count.
    ///
    /// # What is NOT repaired, and must not be implied to be
    ///
    /// **JavaScript.** Scripts name fields constantly, and `R55` requires
    /// every script carrier to round-trip byte-identical. A form whose logic
    /// lives in a script is not fixed by this.
    ///
    /// Descendants are included: renaming `Address` rewrites an action naming
    /// `Address.City` to `Location.City`, because §12.7.3.2 builds that name
    /// from the one that moved. That is the same subtree
    /// [`Self::descendants_renamed`] counts, reached through a different
    /// door.
    pub action_targets_retargeted: usize,
}
