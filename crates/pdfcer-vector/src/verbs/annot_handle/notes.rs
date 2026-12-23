//! Notes, replies, review states and stamp labels on markup annotations.

use super::*;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
    /// Write a note (`/Contents`, and optionally `/T` and `/M`) onto an
    /// annotation that **already exists** (`Pass 154.0`).
    ///
    /// The counterpart of [`Self::set_markup_style`], which does this shape
    /// for `/C`, `/IC`, `/BS` and `/CA`.
    ///
    /// # Why this exists, and why it is not a convenience
    ///
    /// [`MarkupOptions`] is an **author-time** structure: it reaches
    /// [`Self::add_markup_with`] and [`Self::add_text_annotation_with`] and
    /// nothing else. So before this verb, a note could only be written at the
    /// moment the annotation was created — and **a geometric markup has no
    /// text-entry moment.**
    ///
    /// A cloud, a rectangle, a highlight and an arrow are authored on
    /// mouse-release, from geometry alone. There is no dialog in that gesture
    /// and there must not be one; interrupting every shape a reviewer draws
    /// with a text box is the interaction nobody ships. The model every
    /// reviewer UI converges on is:
    ///
    /// > draw the shape → **it is selected** → type the comment in the panel
    /// > beside the page.
    ///
    /// That second arrow needs a verb acting on an **existing** annotation.
    /// Without one a shell's options are all bad, and `pdfcer-gui` enumerated
    /// them: ask before drawing (nobody would find it), ask after drawing
    /// every time (a modal on every shape), or delete and re-author — which
    /// yields a new object id, a second undo entry, and breaks any reply
    /// threading pointing at the old one.
    ///
    /// What they actually shipped was the fourth option: **their Comments
    /// panel is read-only.** It lists comments and cannot write one, which is
    /// a reviewer's main surface reduced to a viewer. *"Draw a cloud round a
    /// mistake and say what is wrong with it"*, *"add a comment to a highlight
    /// you just swept"*, *"correct a typo in a comment you wrote a minute
    /// ago"* and *"answer a comment somebody else left"* were all absent — and
    /// those four are not edge cases, they are what a review IS.
    ///
    /// # What it writes, and what it leaves alone
    ///
    /// `/Contents` always. `/T` and `/M` **only if the note carries them** —
    /// a call that omits them leaves any existing author and date untouched
    /// rather than clearing them, so correcting a typo does not un-sign a
    /// comment. [`MarkupNoteChange::keys_written`] names what moved.
    ///
    /// `/M` is written **verbatim** from the caller. pdfcer does not read a
    /// clock; see [`MarkupNote`] for why that is a determinism decision
    /// rather than an omission, and note that the consuming shell has already
    /// implemented the caller side and asserts `MarkupNote::validate` accepts
    /// what it writes.
    ///
    /// # The disclosure this owes
    ///
    /// A note is content the operator **usually cannot recover from the
    /// canvas**. A restyled shape still shows its geometry; overwritten words
    /// leave no trace on the page. [`MarkupNoteChange::replaced`] carries the
    /// previous text — the text, not a count — so a shell can offer it back.
    ///
    /// **Except on a `/FreeText`**, whose `/Contents` is exactly what its
    /// appearance paints. There the words ARE on the canvas, this verb
    /// re-bakes the appearance so the page follows them, and
    /// [`MarkupNoteChange::appearance_rebaked`] reports whether it could
    /// (`Pass 258.1`).
    ///
    /// # Errors
    ///
    /// [`AnnotEditError::DocumentEncrypted`], the certification gate, a
    /// non-existent or non-annotation target, a ce dimension or widget
    /// (refused by name — both have verbs that own their text),
    /// [`EditError::AnnotationContentsLocked`] if the annotation carries
    /// Table 165 bit 10 (**not** bit 8 — `Locked` permits this edit and
    /// forbids the geometry ones), and [`EditError::MarkupDateMalformed`]
    /// if `/M` is not a §7.9.4 date.
    pub fn set_markup_note(
        &mut self,
        annot_id: ObjId,
        note: &MarkupNote,
    ) -> Result<MarkupNoteChange, H::Error> {
        note.validate()?;
        ma::write_markup_note(self.session, annot_id, Some(note)).map_err(H::Error::from)
    }

    /// Remove an annotation's note entirely — `/Contents`, `/T` and `/M`
    /// (`Pass 154.0`).
    ///
    /// A separate verb rather than `set_markup_note(id, &MarkupNote::new(""))`
    /// because those are different acts: an empty comment is a comment, and a
    /// reviewer deleting their remark is not the same as leaving a blank one.
    /// [`MarkupNoteChange::replaced`] carries what was removed, which matters
    /// more here than anywhere else.
    ///
    /// Deleting the note does **not** delete the annotation — the shape stays
    /// and undo restores the words. Use [`Self::delete_annotation`] for the
    /// other thing.
    ///
    /// # Errors
    ///
    /// The same set as [`Self::set_markup_note`], minus the date check.
    pub fn clear_markup_note(&mut self, annot_id: ObjId) -> Result<MarkupNoteChange, H::Error> {
        ma::write_markup_note(self.session, annot_id, None).map_err(H::Error::from)
    }

    /// Record a **review status** on an annotation — a `/Text` annotation
    /// carrying `/State`, `/StateModel`, `/T` and `/IRT` (§12.5.6.3).
    ///
    /// # The gap
    ///
    /// The operator, 2026-09-05: *"the review features should look and act
    /// the same as they do in Acrobat Reader."* `pdfcer-gui`: *"`/State` and
    /// `/StateModel`: Acrobat's whole review workflow is unreachable."*
    /// `StateModel` appeared nowhere in `pdfcer-core` — not read, not
    /// written, not modelled.
    ///
    /// # THE STATUS IS NOT WRITTEN ONTO THE ANNOTATION IT DESCRIBES
    ///
    /// §12.5.6.3 puts it on a **separate** `/Text` annotation that points at
    /// the reviewed one through `/IRT`, and says so with a `shall`. That is
    /// why this verb returns a new [`ObjId`] rather than mutating the
    /// target, and why nothing about the target changes.
    ///
    /// # AND A SECOND STATUS CHAINS ONTO THE FIRST, PER AUTHOR
    ///
    /// The clause's last sentence is also a `shall`: *"Additional state
    /// changes shall be made by adding text annotations **in reply to the
    /// previous reply** for a given user."* So this verb **walks the `/IRT`
    /// graph rooted at `target`**, keeps the annotations whose `/T` matches
    /// `author`, and attaches to the deepest one — building a per-author
    /// chain rather than a star.
    ///
    /// It is worth being blunt about why that is implemented rather than
    /// simplified away: **the wrong shape is invisible.** A star of state
    /// annotations all pointing at the target renders the same as a correct
    /// chain in every viewer, so nothing would ever report it, and the
    /// history a reviewer's chain encodes would simply not be there.
    /// [`ReviewStateAdded::attached_to`] and
    /// [`ReviewStateAdded::chain_depth`] expose what happened.
    ///
    /// # No resolver, and that is a decision rather than a scope cut
    ///
    /// Deciding which of several state annotations is *current* is left to
    /// the caller, as `pdfcer-gui` asked (*"Give us the annotations and the
    /// keys; we will pick"*) — and the standard supports that: it says
    /// **nothing whatever** about ordering or currency. Measured over both
    /// editions, no occurrence of `current state` or `most recent` concerns
    /// annotations. `/M` is not required and empirically ties, so a
    /// `/M`-sorted resolver would be guessing. Shipping none is
    /// spec-correct.
    ///
    /// # Constraints honoured
    ///
    /// * `/State` and `/StateModel` are **text strings**, not names.
    /// * `/StateModel` is derived from the state, so the one non-conforming
    ///   combination cannot be expressed — see [`ReviewState`].
    /// * `/IRT` requires **both annotations on the same page**, so the state
    ///   is placed on the target's page.
    /// * `/RT` is **omitted**: it defaults to `R`, and `/RT /Group` would be
    ///   actively wrong here because `/T` is a group attribute that *"shall
    ///   be ignored"* on subordinates — the status would survive while its
    ///   owner vanished.
    ///
    /// # Errors
    ///
    /// - [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`],
    ///   [`EditError::AnnotationIsCeDimension`] — as for [`Self::add_reply`].
    /// - [`AnnotEditError::DocumentEncrypted`], the certification gate and the
    ///   allocation guards, as for every authoring verb.
    pub fn add_review_state(
        &mut self,
        target_id: ObjId,
        state: ReviewState,
        author: &str,
        modified: Option<&str>,
    ) -> Result<ReviewStateAdded, H::Error> {
        // A state annotation IS a reply that carries two more keys, so it
        // goes through the reply verb's placement, guards and page
        // resolution rather than a second copy of them -- and through the
        // `extra` seam, so the two keys land in the SAME command and one
        // undo removes the whole status.
        let (attached_to, chain_depth) = self.session.deepest_state_for_author(target_id, author);

        let mut note = MarkupNote::new(String::new()).by(author.to_owned());
        if let Some(m) = modified {
            note = note.at(m.to_owned());
        }
        // `/Contents` is deliberately EMPTY. A status is not a comment, and
        // inventing "Accepted" as the body would put a sentence in the
        // operator's comment list that the operator never wrote.
        let added = ma::add_reply_with(
            self.session,
            attached_to,
            &note,
            &[
                (
                    Name::from(b"State"),
                    Object::String(encode_text_string(state.as_str())),
                ),
                (
                    Name::from(b"StateModel"),
                    Object::String(encode_text_string(state.model())),
                ),
            ],
        )?;

        Ok(ReviewStateAdded {
            state_id: added.reply_id,
            target_id,
            attached_to,
            chain_depth: chain_depth.saturating_add(1),
            state,
        })
    }

    /// Author a **reply** to an existing annotation — a `/Text` carrying
    /// `/IRT` and `/RT /R` (§12.5.6.2, Table 170).
    ///
    /// # The gap
    ///
    /// `pdfcer-gui`, 2026-09-05: *"we can read a comment thread and cannot
    /// add to it."* [`pdfcer_annot::annot::Annotation::in_reply_to`] and
    /// [`pdfcer_annot::annot::Annotation::reply_type`] have modelled the two keys
    /// since `Pass 38.5`, and nothing could write them — so a Comments panel
    /// could display a conversation and not continue one.
    ///
    /// # Scope, fixed by the requester and kept deliberately small
    ///
    /// They named three non-requirements so the verb would stay small, and
    /// all three are honoured:
    ///
    /// 1. **`/RT /R` only — no `/Group` authoring.** A group primary carries
    ///    §12.5.6.2's *"shall be ignored"* rule for its subordinates'
    ///    `/Contents`, `/M`, `/C`, `/T`, `/Popup`, `/CreationDate`, `/Subj`
    ///    and `/Open`, which is a different feature with different
    ///    semantics. Nobody has asked for it.
    /// 2. **No cycle checking beyond the obvious.** A `/IRT` cycle is legal
    ///    syntax and a reply-to-a-reply is wanted; the shell bounds its own
    ///    walk. Only a reply to ITSELF is refused, which is not a thread.
    /// 3. **No thread resolution.** `annot.rs`'s stated non-goal stands:
    ///    this returns an annotation, not a conversation.
    ///
    /// # Placement, and why it does not matter much
    ///
    /// At the parent's own `/Rect`. The requester was explicit that they did
    /// not care — *"a reader draws a reply inside its parent's window rather
    /// than at its own coordinates"* — and co-locating keeps a reply from
    /// appearing as a stray icon somewhere else on the sheet if a reader
    /// ignores the thread.
    ///
    /// The reply is placed on **the page the parent is on**, found by
    /// walking the page tree. A reply on a different page from its parent
    /// would be legal and useless.
    ///
    /// # `/M` is the caller's, as always
    ///
    /// pdfcer reads no clock. See [`MarkupNote`] for why that is a
    /// determinism decision rather than an omission.
    ///
    /// # Errors
    ///
    /// - [`EditError::AnnotationNotFound`] — no such parent on any page.
    /// - [`EditError::NotADictionary`] — the parent is not an annotation.
    /// - [`EditError::AnnotationIsCeDimension`] — a ce dimension is pdfcer's
    ///   own construct, not a comment, and a reply to one would be a comment
    ///   thread hung off a measurement.
    /// - [`AnnotEditError::DocumentEncrypted`], the certification gate,
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`] — as for every authoring verb.
    /// - [`EditError::MarkupDateMalformed`] — the note's own validation.
    pub fn add_reply(
        &mut self,
        parent_id: ObjId,
        note: &MarkupNote,
    ) -> Result<ReplyAdded, H::Error> {
        ma::add_reply_with(self.session, parent_id, note, &[]).map_err(H::Error::from)
    }

    /// Replace the words on a placed `/Stamp`'s face, keeping its colour,
    /// size, `/Contents` and object identity (pdfcer-gui request G151). One
    /// undo entry; the appearance is re-baked.
    ///
    /// Shorthand for [`Self::set_text_annot_style`] with only
    /// [`TextAnnotStyle::label`] set, and the same report: read
    /// [`TextAnnotStyleChange::stamp_label_fit`] for a longer label that
    /// widened the box (the default fit) and
    /// [`TextAnnotStyleChange::appearance_was_foreign`] for custom artwork
    /// that pdfcer's rendering replaced.
    ///
    /// # Errors
    ///
    /// [`EditError::StampLabelEmpty`] for a blank label;
    /// [`EditError::StylePropertyNotApplicable`] on any other subtype; and
    /// every error [`Self::set_text_annot_style`] returns.
    pub fn set_stamp_label(
        &mut self,
        annot_id: ObjId,
        label: &str,
    ) -> Result<TextAnnotStyleChange, H::Error> {
        self.set_text_annot_style(
            annot_id,
            &TextAnnotStyle {
                label: Some(StyleEdit::Set(label.to_owned())),
                ..Default::default()
            },
        )
    }
}
