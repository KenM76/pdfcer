//! Construction and the session-wide settings.

use super::*;

impl EditSession {
    /// Open an editing session over `doc`.
    ///
    /// Takes the document by value: the session **is** the open
    /// document from this point on, and a second handle to the same
    /// `Document` would be a second, stale view of it. Recover it with
    /// [`EditSession::into_document`].
    #[must_use]
    pub fn new(doc: Document) -> Self {
        // Walked ONCE, here, in debug builds only. See
        // `debug_assert_page_tree_still_walks` for why the postcondition needs
        // a before-state and cannot simply assert the after-state.
        #[cfg(debug_assertions)]
        let walkable = page_tree::pages(&doc).is_ok();
        Self {
            core: SessionCore::new(doc),
            structure_notes: Vec::new(),
            anchor_report: Vec::new(),
            undo_group: None,
            page_import: None,
            quad_point_order: QuadPointOrder::default(),
            redact_options: pdfcer_redact::RedactOptions::default(),
            widget_tab_tail: WidgetTabTail::default(),
            rich_style_precedence: RichStylePrecedence::default(),
            tab_row_tolerance: pdfcer_settings::DEFAULT_TAB_ROW_TOLERANCE,
            xmp_sync: XmpSyncOptions::default(),
            page_memo: pdfcer_vector::page_memo::PageMemo::default(),
            text_walk_cache: std::sync::Mutex::new(None),
            redacted: false,
            redaction_pending: false,
            #[cfg(debug_assertions)]
            base_page_tree_walked: walkable,
        }
    }
}
