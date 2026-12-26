//! The `SessionHost` hooks and the other small host impls for `EditSession`.

use super::*;

impl EditSession {
    /// **In debug builds only**, re-walk the page tree after every committed
    /// command and panic if it no longer resolves (`Pass 111.0`).
    ///
    /// # Why a postcondition
    ///
    /// A verb that leaves the document in a state the crate's own reader
    /// rejects, and returns `Ok`, is invisible to every layer above it: the
    /// shell's trace and disclosures are correct and the file cannot be
    /// reopened. This turns "the reader and the writer disagree" into a
    /// failing test at the first test that exercises the verb.
    ///
    /// # Why `debug_assertions` only
    ///
    /// It re-walks the whole tree, `O(pages)` per command: worth it for a
    /// test suite or an interactive session, wasteful for a batch job
    /// committing thousands of edits. CI runs the tests in debug.
    ///
    /// # It asserts "this COMMAND broke it", not "this document is broken"
    ///
    /// A fixture whose page has no `/Resources` — a required attribute
    /// (§7.7.3.4, Table 30) — does not walk even before the edit, so a guard
    /// on the post-state alone would report the input rather than the verb.
    /// The base is therefore walked once, at [`Self::new`], and this asserts
    /// only when that succeeded ([`Self::base_page_tree_walked`]). A document
    /// that arrived broken stays the caller's problem; one this session broke
    /// is this session's.
    ///
    /// A page whose `/Contents` an older pdfcer build damaged is healed on
    /// read ([`page_tree::Page::contents_flattened`]), so it walks and is held
    /// to the guard like any other.
    ///
    /// # Scope
    ///
    /// A general postcondition over every structural edit (a lost
    /// `/Resources`, a broken `/Kids`, a `/MediaBox` destroyed by a dictionary
    /// rewrite). It does not guard the `/Contents` shape specifically, because
    /// the read-side healing keeps such a page readable; the byte-level
    /// assertions in `tests/contents_append_shapes.rs` hold that line.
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
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Some(EditError::DocumentEncrypted);
        }
        self.check_certification().err()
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
