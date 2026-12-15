//! What the form-field verbs report.

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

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

/// Why a field cannot be reset.
///
/// Each reason is its own variant rather than a boolean, because they mean
/// different things to an operator: a skipped signature is a *preserved*
/// signature, a skipped read-only field was never theirs to clear, and a
/// pushbutton never had a value at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetIneligible {
    /// A pushbutton. §12.7.5.3 says the action has no effect on one, and
    /// §12.7.4.2.2 forbids it a `/V` at all.
    PushButton,
    /// A signature field. Its `/V` IS the signature.
    Signature,
    /// A read-only field — not the operator's to clear.
    ReadOnly,
}

impl ResetIneligible {
    /// A stable token for CLI output.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::PushButton => "pushbutton",
            Self::Signature => "signature",
            Self::ReadOnly => "read_only",
        }
    }
}

/// What a reset would do to one field, before it does it.
#[derive(Debug, Clone, PartialEq)]
pub struct ResetPreviewRow {
    /// The field's fully-qualified name.
    pub field: String,
    /// The value it holds now, rendered for display.
    pub current: String,
    /// The value it would hold, rendered for display. Empty when the field
    /// would be emptied — see [`Self::would_remove`], which is the bit that
    /// distinguishes "emptied" from "set to an empty default".
    pub target: String,
    /// Whether `/V` would be REMOVED rather than set. Carried separately
    /// because an absent key and an empty string are different bytes, and a
    /// shell that showed both as `""` would be describing the wrong edit.
    pub would_remove: bool,
    /// Whether this is a real change. `false` for a field that already holds
    /// its reset value — reported rather than hidden, so a shell can say
    /// "already at its default" instead of listing a change that is not one.
    pub would_change: bool,
    /// Set when the field cannot be reset at all.
    pub ineligible: Option<ResetIneligible>,
}

/// What a `EditSession::reset_form` did, and what it deliberately left
/// alone.
///
/// Every "left alone" case is a separate counter rather than a single
/// skipped total. They have different reasons and different consequences —
/// a skipped signature is a preserved signature, a skipped read-only field
/// is a field the operator never controlled — and a shell that can only say
/// "3 skipped" cannot tell the operator which of those happened.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResetOutcome {
    /// Fields whose value changed: equals the count of
    /// [`ResetPreviewRow::would_change`] rows. A field already at its reset
    /// value still has its appearance regenerated, counted in `widgets_updated`.
    pub fields_reset: usize,
    /// Of those, how many took a `/DV` value.
    pub values_defaulted: usize,
    /// Of those, how many had `/V` REMOVED for want of a `/DV`.
    pub values_removed: usize,
    /// Widget appearances or `/AS` states updated.
    pub widgets_updated: usize,
    /// Pushbuttons skipped — §12.7.5.3 says the action has no effect on
    /// them, and §12.7.4.2.2 forbids them a `/V` at all.
    pub skipped_pushbuttons: usize,
    /// Signature fields skipped. Their `/V` IS the signature; removing it
    /// destroys it, which is not what "reset" means.
    pub skipped_signatures: usize,
    /// Read-only fields skipped — not the operator's to clear.
    pub skipped_read_only: usize,
    /// What the redrawn text and choice appearances decided (rule 4).
    pub layout: LayoutDisclosure,
}

/// What a text/choice form fill actually did (Pass 7).
///
/// The disclosures a fuzzy-never-sneaky fill owes the operator: how many
/// widgets it repainted, and the two variable-text caveats the §12.7.3.3
/// generator surfaces (an applied auto-size, and any characters it could not
/// encode in `WinAnsi`).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FillOutcome<S> {
    /// The primary field object that was filled.
    pub field_id: ObjId,
    /// How many widget appearances were regenerated (≥1 per filled field,
    /// more when the field is presented in several places).
    pub widgets_updated: usize,
    /// `Some(size)` when the field's `/DA` requested auto-size (`0 Tf`) and a
    /// size was chosen — surfaced for disclosure (VT1), never presented as
    /// spec-mandated.
    pub applied_autosize: Option<f64>,
    /// Which constraint decided [`Self::applied_autosize`] — see
    /// [`pdfcer_fonts::vartext::AutoFitBound`]. `None` for a multiline field, which
    /// still takes the older height-only route.
    pub applied_autosize_bound: Option<pdfcer_fonts::vartext::AutoFitBound>,
    /// The field's `/DA` named a colour space pdfcer does not model, so the
    /// appearance was generated in BLACK rather than the colour the file
    /// asked for. See
    /// [`pdfcer_fonts::vartext::VarTextAppearance::da_colour_unmodelled`].
    pub da_colour_unmodelled: bool,
    /// How many characters of the filled text had no `WinAnsi` code and were
    /// substituted with `?` (the named Base-14-Latin limit, disclosed).
    pub unencodable_chars: usize,
    /// The document carries an XFA packet and this fill did not write it,
    /// so an XFA-aware viewer may show a different value: `true` whenever an
    /// `/AcroForm /XFA` is present and [`Self::xfa`] is not
    /// `XfaSync::Written`.
    ///
    /// A hybrid form (§12.7.8) describes its fields twice. Filling is
    /// disclosed rather than refused: field *authoring* refuses on an XFA
    /// document (`EditError::FieldAuthoringRefusedXfa`, decision 020)
    /// because a one-sided add disagrees about which fields exist, while a
    /// fill only risks a value.
    pub xfa_may_disagree: bool,
    /// What the fill did to the XFA half. On a static-XFA hybrid the bound
    /// `datasets` value is written in the same undo step when the template
    /// has the field; otherwise this says why not.
    pub xfa: S,
    /// The `/TI` top index written on a scrollable list box so the selection
    /// is on screen (§12.7.4.4 Table 231), or `None` when the key was left
    /// absent — its default of 0, a combo box, or no matched selection.
    ///
    /// Reported because it is document state pdfcer derived and wrote without
    /// being asked to. It is not a guess — the derivation is stated in full
    /// at `EditSession::derive_top_index` — but rule 4's obligation is
    /// about the operator being able to SEE what pdfcer decided, and a scroll
    /// position that appears only inside a saved dictionary is invisible
    /// until a different program renders it.
    pub top_index: Option<i64>,
    /// The field is a `Password` field (§12.7.4.3 Table 228, bit 14) and its
    /// value was **not** written to `/V`; any `/V` it had was removed. The
    /// appearance shows one `*` per character, never the text. §12.7.4.3's
    /// NOTE: a reader "should never store the value of the text field in
    /// the PDF file if this flag is set". Callers that need the value stored
    /// use `EditSession::fill_text_field_storing_password`.
    pub password_value_withheld: bool,
    /// `Some(limit)` when the value is longer than the field's `/MaxLen`
    /// (§12.7.4.3 Table 229). The value is stored in full, not truncated; a
    /// comb field draws only its first `limit` characters, one per cell.
    pub exceeds_max_len: Option<i64>,
}

/// What a text or choice appearance redrawn as a SIDE EFFECT decided on the
/// operator's behalf (rule 4): the facts `RegenOutcome` reports, carried by
/// the verbs that redraw because another property changed —
/// `EditSession::edit_field`, `EditSession::edit_widget`,
/// `EditSession::rotate_widget` and `EditSession::reset_form`.
///
/// All default (`None`, `false`, `0`) when nothing was redrawn, or when the
/// redraw was a button's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct LayoutDisclosure {
    /// The font size an auto-sized field (`/DA` size 0) was drawn at. When
    /// several widgets were redrawn, the last one that auto-sized.
    pub applied_autosize: Option<f64>,
    /// Which constraint decided [`Self::applied_autosize`].
    pub applied_autosize_bound: Option<pdfcer_fonts::vartext::AutoFitBound>,
    /// A `/DA` colour pdfcer does not model was drawn in black instead.
    pub da_colour_unmodelled: bool,
    /// Characters drawn as `?` for want of a `WinAnsi` code, plus, for a comb
    /// field, characters past `/MaxLen`, which are not drawn. The stored
    /// value keeps them all.
    pub unencodable_chars: usize,
    /// Fields drawn formatted, left unformatted, and list-box indices
    /// ignored (§12.6.3, §12.7.4.4).
    pub display: crate::field_display::DisplayCounts,
}

/// What an `import_form_data`(EditSession::import_form_data) operation did
/// (Pass 7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportOutcome {
    /// How many fields the data file set on the document.
    pub applied: usize,
    /// How many named fields the document did not have (counted + skipped,
    /// never an error — a data file may name a superset).
    pub skipped: usize,
    /// How many of the applied fields were `Password` fields whose value was
    /// drawn masked and **not** stored in `/V`
    /// ([`FillOutcome::password_value_withheld`]).
    pub password_values_withheld: usize,
}

/// What `EditSession::set_button_state` did beyond the AcroForm state.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ButtonOutcome<S> {
    /// What happened to the XFA half of a static-XFA hybrid.
    pub xfa: S,
}

/// What a `move_widget` call moved, and what it
/// deliberately did not (`Pass 46.0`).
///
/// # Restored doc comment — this struct had none
///
/// Until this was noticed, an earlier edit had spliced two *other* structs'
/// doc comments onto this one: `FlattenOutcome`'s opening line and the
/// whole body of [`FieldDeletion`]'s. The result compiled and rendered
/// cleanly in `rustdoc`, described a "selection cleared" and "emptied
/// grouping nodes" this type has no fields for, and left both of the
/// robbed types partly or wholly undocumented. A doc comment is attached
/// to whatever declaration follows it, so a mis-placed one is invisible to
/// every gate this project owns — `cargo doc` is happy, clippy is happy,
/// and only reading the file finds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WidgetMove {
    /// The `/Rect` before the move, normalised (§7.9.5).
    pub from: Rect,
    /// The `/Rect` after it.
    pub to: Rect,
    /// **A disclosure, not a statistic.** How many other widgets this
    /// field still has, standing where they were.
    ///
    /// A field with widgets on pages 1, 2 and 3 looks like one thing to an
    /// operator who asked to move "the signature box". Moving one and
    /// silently leaving two behind is the kind of partial result that reads
    /// as a bug later, so the count is returned and the shell says it.
    /// Zero for the ordinary single-widget field, where there is nothing to
    /// disclose.
    pub siblings_left_behind: usize,
}

/// What `EditSession::rotate_widget` did (`Pass 177.0`).
///
/// Carries the three facts a shell cannot recompute and must not guess: what
/// the rotation WAS (the file may have been silent, which is different from
/// zero), whether pdfcer normalised the number the caller passed, and whether
/// the appearance was actually redrawn — because a rotation whose pixels did
/// not move is the case an operator will otherwise report as a defect.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct WidgetRotation {
    /// The fully-qualified field name.
    pub name: String,
    /// Which of the field's widgets was rotated.
    pub index: usize,
    /// `/MK /R` BEFORE the call, exactly as the file stated it.
    ///
    /// `None` means the file was **silent**, which is not the same fact as
    /// `Some(0)` — see [`crate::forms::Widget::rotation`]. A shell showing
    /// "was: 0" for a silent file and writing that back on the next press is
    /// the invention this distinction exists to prevent.
    pub was: Option<i64>,
    /// `/MK /R` AFTER the call — `None` when the widget was rotated back to
    /// upright, because `0` is the default and the key is removed rather than
    /// written.
    pub now: Option<i64>,
    /// Whether pdfcer reduced the caller's angle to store it.
    ///
    /// `true` for `-90` (stored `270`) or `450` (stored `90`). The standard
    /// permits both unreduced forms — its whole constraint is "a multiple of
    /// 90" — so this reports a **pdfcer product rule**, not a correction of the
    /// caller. A shell echoing the angle back should echo [`Self::now`].
    ///
    /// **[`Self::was`] and [`Self::now`] are `[0, 360)`; pdfcer's OTHER
    /// rotation reader is SIGNED.**
    /// `crate::annot::rotation_degrees` and
    /// `crate::annot::Annotation::appearance_rotation_degrees` return
    /// `(−180, 180]`, because they decompose a matrix through `atan2` rather
    /// than normalising a stored declaration. A consumer who learns this
    /// struct's convention and generalises it to those is **wrong about every
    /// clockwise angle** — `pdfcer-gui` made exactly that mistake within an
    /// hour of the annotation reader shipping (2026-09-07), and every turned
    /// markup reported itself upright. Cross-referenced from both sides
    /// because a convention difference is only a trap while it is undocumented
    /// in the place the reader is standing.
    pub normalised: bool,
    /// Whether the widget's appearance stream was **redrawn** in the rotated
    /// frame.
    ///
    /// `false` for a signature or any field whose appearance pdfcer did not
    /// author, and then [`Self::appearance_stale`] is `Some`. Also `false`,
    /// with `appearance_stale` `None`, when a button's redraw reproduced its
    /// artwork exactly (the angle did not change), so nothing was written.
    pub appearance_regenerated: bool,
    /// The disclosure owed when [`Self::appearance_regenerated`] is `false`:
    /// `/MK /R` was written and the pixels did not change.
    ///
    /// This matters more than it sounds. PDF Association erratum #56 (`ISO
    /// approved`) puts `MK` in §12.5.2's ignore-list, so a conforming PDF 2.0
    /// reader shows a widget with a baked `/AP` **unrotated** however `/R`
    /// reads. Without this sentence the operator sees a command succeed and a
    /// field that did not move, and has no way to tell that from a bug.
    pub appearance_stale: Option<String>,
    /// How many other widgets of the same field were left alone.
    ///
    /// Rotation is a **widget** property, not a field one: `/MK` lives on the
    /// annotation. A field with several widgets on several pages can have each
    /// rotated differently, and a shell that assumed otherwise would report a
    /// change it did not make.
    pub siblings_untouched: usize,
    /// What the redrawn appearance decided (rule 4).
    pub layout: LayoutDisclosure,
}

/// What a `flatten_fields` operation did (Pass 7.1, R48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlattenOutcome {
    /// How many fields were flattened (removed from the form).
    pub fields_flattened: usize,
    /// How many widget appearances were burned into page content.
    pub widgets_burned: usize,
    /// How many pages had content appended.
    pub pages_touched: usize,
}

impl FlattenOutcome {
    /// Built only by the flatten verb, since the struct is `#[non_exhaustive]`.
    pub(super) const fn new(
        fields_flattened: usize,
        widgets_burned: usize,
        pages_touched: usize,
    ) -> Self {
        Self {
            fields_flattened,
            widgets_burned,
            pages_touched,
        }
    }
}
