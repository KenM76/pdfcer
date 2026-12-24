//! The `SessionHost` hooks and the other small host impls for `EditSession`.

use super::*;

impl EditSession {
    /// **In debug builds only**, re-walk the page tree after every committed
    /// command and panic if it no longer resolves (`Pass 111.0`).
    ///
    /// # The defect this exists for, and why a return value was not enough
    ///
    /// `add_image` on a page whose `/Contents` was an indirect reference to an
    /// array produced a page dictionary that [`page_tree::pages`] rejects —
    /// and returned `Ok`, and saved `Ok`, and wrote a file pdfcer could not
    /// reopen. **Every layer above trusted the `Ok`**, which is what let it
    /// ship: the shell's trace said `add-image page=0 n=1`, the disclosures
    /// were correct, and the only visible symptom was that the page looked
    /// unchanged.
    ///
    /// The reporting shell asked for exactly this, in these words: *"a verb
    /// that leaves the document in a state the crate's own reader rejects, and
    /// returns `Ok`, is the specific shape that let this ship."* A postcondition
    /// is the mechanical answer to that shape — it converts "the reader and the
    /// writer disagree" from a silent condition into a failing test, at the
    /// first test that exercises the verb, without anybody having to think of
    /// asserting it.
    ///
    /// # Why `debug_assertions` and not always
    ///
    /// It re-walks the whole tree, which is `O(pages)` per command — fine for
    /// a test suite and for an interactive session, wasteful for a batch job
    /// that commits thousands of edits. The value is entirely in catching a
    /// developer's mistake at the moment it is made, and a release build's
    /// operator gains nothing from paying for it. CI runs the test suite in
    /// debug, so the guard is live where it earns its cost.
    ///
    /// # It asserts "this COMMAND broke it", not "this document is broken"
    ///
    /// The first draft asserted only the post-state, and it fired immediately
    /// on three existing tests whose fixtures have a page with **no
    /// `/Resources`** — a required attribute (§7.7.3.4, Table 30). Those page
    /// trees did not walk *before* the edit either, so the guard was reporting
    /// the fixture rather than the verb. **A postcondition that fails on input
    /// it was handed is one nobody can leave switched on**, and a guard that
    /// gets switched off is worth less than no guard, because its silence then
    /// reads as a pass.
    ///
    /// So the base is walked ONCE, at [`Self::new`], and this asserts only
    /// when that succeeded ([`Self::base_page_tree_walked`]). A document that
    /// arrived broken stays the caller's problem; a document this session
    /// broke is this session's.
    ///
    /// That is also the honest scope. The claim being defended is *no verb
    /// turns a readable document into an unreadable one* — exactly the claim
    /// `add_image` violated. It says nothing about documents that were never
    /// readable, and it should not.
    ///
    /// A page damaged by an older pdfcer build is healed on read
    /// ([`page_tree::Page::contents_flattened`]), so those walk and are held
    /// to the guard like anything else.
    ///
    /// # What it would and would NOT have caught, stated honestly
    ///
    /// **Before the read-side healing existed, this guard would have caught
    /// the `/Contents` corruption at the first test that placed an image.**
    /// After it, the same defect leaves a page that still *reads* — because
    /// the reader now repairs it — so this guard alone would go green on it.
    /// The byte-level assertions in `tests/contents_append_shapes.rs` are the
    /// ones that hold that specific line, and they were checked against
    /// exactly this: with the writer reverted and the healing left on, they
    /// fail and this guard does not.
    ///
    /// That is not a reason to drop either. They cover different halves —
    /// this one is a **general** postcondition over every structural edit
    /// (a lost `/Resources`, a broken `/Kids`, a `/MediaBox` destroyed by a
    /// dictionary rewrite), and it needs no test author to have thought of
    /// asserting it. Claiming it as the guard for the `/Contents` class
    /// specifically would be the overclaim, so it is not claimed.
    #[inline]
    fn debug_assert_page_tree_still_walks(&self) {
        #[cfg(debug_assertions)]
        {
            if !self.base_page_tree_walked {
                return;
            }
            // `debug_assert!`, not `panic!`, and that is a deliberate choice
            // rather than a lint dodge. This crate DENIES `clippy::panic`
            // crate-wide and has never once carried an `#[allow]` for it
            // (`lib.rs`: "a panic reachable from library code is a
            // denial-of-service bug, not a style issue"). Introducing the
            // first exemption for a debug-only guard would spend that
            // policy's whole value -- the next reader would find a precedent
            // rather than a rule. `debug_assert!` is the construct that means
            // exactly this and costs nothing in a release build.
            let walked = page_tree::pages_in(&self.graph());
            debug_assert!(
                walked.is_ok(),
                "POSTCONDITION VIOLATED: the command just committed left a page tree this crate's own reader rejects ({:?}), and it walked before the edit. A verb that returns Ok and produces a document pdfcer cannot reopen is the shape that shipped the 2026-08-20 /Contents corruption.",
                walked.err()
            );
        }
    }
}

impl pdfcer_pageops::verbs::PageImportHost for EditSession {
    fn page_import(&self) -> &Option<pdfcer_pageops::verbs::PageImportGuard> {
        &self.page_import
    }
    fn page_import_mut(&mut self) -> &mut Option<pdfcer_pageops::verbs::PageImportGuard> {
        &mut self.page_import
    }
}

/// The session crate's apply loop calls back into the editor's features here.
impl pdfcer_fontsub::verbs::session::FontSubHost for EditSession {
    type Error = EditError;

    fn font_rewrite_refusal(&self) -> Option<EditError> {
        self.unembed_refusal()
    }

    fn font_verb_error(error: pdfcer_fontsub::verbs::session::FontVerbError) -> EditError {
        use pdfcer_fontsub::verbs::session::FontVerbError as V;
        match error {
            V::NothingToUnembed { blocked } => EditError::NoFontsToUnembed { blocked },
            V::NothingToEmbed { blocked } => EditError::NoFontsToEmbed { blocked },
            V::NumbersExhausted => EditError::ObjectNumbersExhausted,
        }
    }
}

impl SessionHost for EditSession {
    fn core(&self) -> &SessionCore {
        &self.core
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.core
    }
    fn before_apply(&mut self) {
        self.anchor_report.clear();
    }
    fn on_write(&mut self, id: ObjId) {
        self.page_memo.note_write(id);
    }
    fn on_structure_change(&mut self) {
        self.page_memo.forget_resume();
    }
    fn after_writes(&mut self, command: &mut Command) {
        self.refresh_decorations(command);
    }
    fn after_push(&mut self) {
        self.fold_into_group();
    }
    fn in_undo_group(&self) -> bool {
        self.in_undo_group()
    }
    fn postcondition(&self) {
        self.debug_assert_page_tree_still_walks();
    }
}
