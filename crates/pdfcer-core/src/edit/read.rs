//! Read access: the document, values, views and the `ObjectGraph` impls.

use super::*;

impl EditSession {
    /// The base document — the parse result, and the writer's source of
    /// verbatim bytes.
    ///
    /// **This is the base revision, not the edited state.** Reading
    /// `session.document().get(id)` gives the value as loaded, not as
    /// edited; use [`EditSession::value`] for the current one. The
    /// accessor exists because everything that reads *unedited* structure
    /// — the renderer, the page-tree walk, the writer's span lookups —
    /// wants exactly this.
    #[must_use]
    pub fn document(&self) -> &Document {
        &self.core.base
    }

    /// Give the base document back, discarding any unsaved edits.
    #[must_use]
    pub fn into_document(self) -> Document {
        std::sync::Arc::try_unwrap(self.core.base).unwrap_or_else(|shared| (*shared).clone())
    }

    /// The current value of `id`: the session's overlay if an edit
    /// touched it, otherwise the base document's.
    /// A deleted object reads as absent, exactly as a freed
    /// cross-reference entry does after the save (§7.5.4, §7.3.10) — so
    /// the in-memory view and the saved file agree about what exists.
    #[must_use]
    pub fn value(&self, id: ObjId) -> Option<&Object> {
        self.core.value(id)
    }

    /// A read view of the document **as the operator currently has it**,
    /// for every consumer that also needs stream BYTES — the rasterizer,
    /// the vector object model, `pageops`' cross-document copier.
    ///
    /// This is the fix for the defect recorded in
    /// `docs/decisions/018-edited-state-is-what-the-canvas-renders.md`:
    /// from Pass 3.1 to Pass 16.2 the GUI rasterized
    /// [`EditSession::document`] — the BASE revision — so every edit the
    /// operator made was authored correctly and displayed not at all.
    /// Passing `&session.view()` where `&session.document()` used to go is
    /// the whole of the read-path half of that fix.
    ///
    /// Two halves, matching [`crate::view`]'s two:
    ///
    /// - **Graph:** `self`, via this type's [`ObjectGraph`] impl — the base
    ///   with the overlay applied and deletions honoured, identical to
    ///   [`EditSession::graph`].
    /// - **Bytes:** a `StreamSource::Split` over the base file and the
    ///   R45 `staging` buffer. NOT
    ///   [`EditSession::authored_source`], which would memcpy the entire
    ///   file on every call (see that method's own warning) — the split
    ///   form resolves a staged span with one integer comparison and no
    ///   allocation, which is what makes this callable once per rendered
    ///   frame.
    ///
    /// The version is the base document's, raised by a catalog `/Version`
    /// the session wrote (an optimize plan that writes JBIG2 into an older
    /// document does).
    ///
    /// # ⚠️ Read-only
    ///
    /// The returned view must never reach the writer — see
    /// [`DocumentView`]'s own doc comment and decision 018 §10 hazard 1.
    /// Saving goes through [`EditSession::dirty_set`], which hands the
    /// writer the staging buffer under its own contract.
    #[must_use]
    pub fn view(&self) -> DocumentView<'_> {
        self.core.view()
    }

    /// The buffer this session's stream spans index into (R45): the base
    /// file alone when nothing has been authored, or `base ++ staging`
    /// when the session carries authored appearance streams.
    ///
    /// This is what a [`DocumentView`] built
    /// over an editing session must use as its `bytes`, so that
    /// extract/merge/split reading an authored appearance's `data_span`
    /// (which points past the base) resolves it — the X5 hazard the
    /// `DocumentView` assertion was written to catch. Returns a borrowed
    /// slice (zero-copy) in the common no-authoring case.
    ///
    /// # ⚠️ NOT for per-frame use
    ///
    /// Once anything has been authored this returns `Cow::Owned` — a full
    /// `base ++ staging` memcpy, which on decision 018's benchmark document
    /// is ~14 MB **per call**. That is fine for its intended
    /// once-per-operation `pageops` callers (extract/merge/split, which
    /// then serialize a whole new file anyway) and completely unacceptable
    /// on a render loop.
    ///
    /// Anything that reads stream bytes repeatedly — the rasterizer, the
    /// vector decomposer, the GUI hit-test provider — must use
    /// [`EditSession::view`] instead, whose
    /// `StreamSource::Split` resolves the same spans against the same two
    /// buffers with one comparison and no allocation. Decision 018 §4
    /// records this rejection explicitly so the cheap-looking call does not
    /// get reintroduced on the hot path later.
    #[must_use]
    pub fn authored_source(&self) -> std::borrow::Cow<'_, [u8]> {
        if self.core.staging.is_empty() {
            std::borrow::Cow::Borrowed(self.core.base.bytes())
        } else {
            let base = self.core.base.bytes();
            let mut combined = Vec::with_capacity(base.len() + self.core.staging.len());
            combined.extend_from_slice(base);
            combined.extend_from_slice(&self.core.staging);
            std::borrow::Cow::Owned(combined)
        }
    }

    // -- edits ---------------------------------------------------------

    /// The current raw bytes of a document-information field, or `None`
    /// if it is absent. Reflects unsaved edits.
    #[must_use]
    pub fn info_bytes(&self, field: InfoField) -> Option<Vec<u8>> {
        let id = self.info_id()?;
        let Some(Object::Dict(dict)) = self.value(id) else {
            return None;
        };
        match dict.get(field.key()) {
            Some(Object::String(bytes)) => Some(bytes.clone()),
            _ => None,
        }
    }

    /// The current value of a document-information field as displayable
    /// text, or `None` if it is absent. Reflects unsaved edits.
    ///
    /// Check [`InfoText::exact`] before writing the text back: a
    /// non-exact decode means re-encoding would change the bytes, so a
    /// front end must only save the field if the operator actually edited
    /// it. See [`decode_text_string`].
    #[must_use]
    pub fn info_text(&self, field: InfoField) -> Option<InfoText> {
        self.info_bytes(field).as_deref().map(decode_text_string)
    }

    /// The document's pages in document order, **as the operator
    /// currently has them** — every unsaved structural and rotation edit
    /// applied.
    ///
    /// Pass 3.1 produced this by walking the *base* page tree and
    /// patching each leaf's rotation, and recorded the expiry date on
    /// that shortcut in its own doc comment: *"Pass 3.2 must replace this
    /// with an overlay-aware walk. The moment an edit can add or remove a
    /// `Kids` entry, patching a base-derived list is not an
    /// approximation — it is wrong."* It now walks
    /// [`EditSession::graph`], which is the overlay, through the same
    /// [`page_tree::pages_in`] every other consumer uses. There is one
    /// page-tree walk in pdfcer, and this is a caller of it.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] — structural damage or a guard violation in the
    /// page tree as currently edited.
    pub fn pages(&self) -> Result<Vec<Page>, PageTreeError> {
        page_tree::pages_in(&self.graph())
    }

    /// The document's pages as **structural slots** — parent node, index
    /// within it, ancestor chain, inherited raw attributes.
    ///
    /// What every structural operation actually needs, and deliberately
    /// separate from [`EditSession::pages`]: resolving a page's
    /// appearance can fail on a damaged file
    /// ([`PageTreeError::MissingRequired`]), and a page with no
    /// `MediaBox` anywhere is still a page that can be deleted.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] — structural damage or a guard violation.
    pub fn page_slots(&self) -> Result<Vec<page_tree::PageSlot>, PageTreeError> {
        page_tree::page_slots(&self.graph())
    }
}

/// The session itself, as a graph.
///
/// [`SessionGraph`] already expressed exactly this, and for the page-tree
/// walk it remains the ergonomic handle (`Copy`, no lifetime juggling).
/// This impl exists because [`DocumentView`] holds a `&'a dyn ObjectGraph`,
/// and a `SessionGraph` constructed inside [`EditSession::view`] would be a
/// **temporary** — it could not outlive the call that built it, so the
/// borrow would not compile. `&self` can, and does.
///
/// Behaviour is identical to [`SessionGraph`]'s by construction:
/// `SessionGraph` now delegates here rather than reimplementing, so the two
/// views of a session can never drift apart the way two hand-written copies
/// of a walk would (the reason [`crate::graph`] is a trait in the first
/// place).
impl ObjectGraph for EditSession {
    fn value(&self, id: ObjId) -> Option<&Object> {
        // Disambiguated: the inherent `EditSession::value` is the real
        // implementation (overlay, then deletions, then base) and this
        // trait method is its projection, not the other way round.
        Self::value(self, id)
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        // The WORKING trailer, not the base's: `/Info` created this
        // session must be visible.
        ObjectGraph::trailer_entry(&self.core, key)
    }

    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        ObjectGraph::stream_raw(&self.core, stream)
    }
}

impl ObjectGraph for SessionGraph<'_> {
    fn value(&self, id: ObjId) -> Option<&Object> {
        self.session.value(id)
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        // Delegates to `<EditSession as ObjectGraph>` so there is exactly
        // one definition of "the session's trailer" (see that impl).
        ObjectGraph::trailer_entry(self.session, key)
    }

    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        ObjectGraph::stream_raw(self.session, stream)
    }
}
