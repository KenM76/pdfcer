//! Read-only style, font and repertoire previews, and the edit preview.

use super::TextEdits;
use crate::verbs::host::TextHost;
use pdfcer_model::span::ByteSpan;

impl<H: TextHost> TextEdits<'_, H> {
    /// Ask what a synthetic bold/italic request **would** do to one run,
    /// without doing it.
    ///
    /// `&self`, and side-effect-free: it reads the session-current content
    /// for the page, locates the same anchor [`TextEditsMut::format_text`] would, and
    /// runs the R90 gate as a query. Nothing is planned, staged, committed or
    /// cached. Calling it a hundred times changes nothing.
    ///
    /// It answers about the page as the operator sees it — the session's
    /// staged content, via `current_page_content` — so the preview and the
    /// commit agree.
    ///
    /// # Errors
    ///
    /// [`FormatError::Encrypted`](crate::FormatError::Encrypted),
    /// a bad page index, a page with no `/Contents`, a content-parse failure,
    /// or the location failures the planner reports (no match, unsupported
    /// anchor, unresolvable font resource).
    /// [`RealFaceAvailable`](crate::FormatError::RealFaceAvailable)
    /// is never returned — it is the *answer*, delivered as
    /// [`StyleOutcome::RealFaceResolves`](crate::StyleOutcome::RealFaceResolves).
    pub fn preview_style_resolution(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
        want: crate::StyleSynthesis,
    ) -> Result<crate::StyleResolution, crate::FormatError> {
        crate::verbs::preview::style_resolution(
            self.session.core(),
            page_index,
            find,
            pinned_span,
            want,
        )
    }

    /// Ask which RUNG the automatic style ladder would take for one run, and
    /// which face it would bind — without doing it.
    ///
    /// `&self`, side-effect-free, and cheap enough to call from a hover: it
    /// walks this page's content once and runs the same planner
    /// [`TextEditsMut::format_text`] runs. Nothing is staged, committed or cached.
    ///
    /// Not [`Self::preview_style_resolution`]: that previews the R90 gate
    /// (*"no real face on this page claims that style"*), which cannot see
    /// rung 2 — the standard-14 sibling of the run's own family, bound with
    /// no font file. This answers *"what will pressing Bold do?"*.
    ///
    /// # `options` is not optional
    ///
    /// `StylePolicy::Refuse` changes the
    /// answer: under it, a ladder that reaches synthesis is a **refusal**, and
    /// this returns that refusal rather than predicting a synthesis that would
    /// never happen. Pass the same `FormatOptions` the commit will use.
    ///
    /// # Errors
    ///
    /// `FormatError::Encrypted`, `FormatError::PageIndex`, the anchor
    /// failures of [`Self::preview_style_resolution`], and
    /// `FormatError::SynthesisRefusedByPosture` — the honest preview of a
    /// commit that would refuse.
    pub fn preview_style_ladder(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
        want: impl Into<crate::StyleTarget>,
        options: &crate::FormatOptions,
    ) -> Result<crate::StyleLadder, crate::FormatError> {
        crate::verbs::preview::style_ladder(
            self.session.core(),
            page_index,
            find,
            pinned_span,
            want.into(),
            options,
            &[],
        )
    }

    /// [`Self::preview_style_ladder`], with the rung-3 candidates the commit
    /// will offer (`Pass 142.3`).
    ///
    /// Pass exactly the [`FormatRequest::style_donors`](crate::FormatRequest::style_donors)
    /// the following [`TextEditsMut::format_text`] will carry; a preview without them
    /// cannot see rung 3 and would predict a synthesis the commit does not do.
    ///
    /// # Errors
    ///
    /// As [`Self::preview_style_ladder`].
    pub fn preview_style_ladder_with_donors(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
        want: impl Into<crate::StyleTarget>,
        options: &crate::FormatOptions,
        donors: &[pdfcer_fonts::font_embed::FontEmbedPlan],
    ) -> Result<crate::StyleLadder, crate::FormatError> {
        crate::verbs::preview::style_ladder(
            self.session.core(),
            page_index,
            find,
            pinned_span,
            want.into(),
            options,
            donors,
        )
    }

    /// Ask which of the page's font resources `set_font` would **accept**
    /// for one run, without attempting anything (`Pass 142.1`).
    ///
    /// `&self`, and side-effect-free: it reads the session-current content
    /// for the page, locates the same anchor [`TextEditsMut::format_text`] would, and
    /// runs `set_font`'s own acceptance test once per page font resource.
    /// Nothing is planned, staged, committed or cached.
    ///
    /// # What a shell gets that it could not compute
    ///
    /// Three things, and the third is the one that decides a Bold button:
    ///
    /// 1. **The strings that will resolve**, not the dictionaries that exist.
    ///    A page routinely carries two `/Font` resources with the *same*
    ///    `/BaseFont` — two independent subsets of one face — and `set_font`'s
    ///    name match reaches only one of them. Each entry therefore carries a
    ///    [`selector`](crate::FontResourceEntry::selector) that is
    ///    guaranteed to reach *that* resource, plus a flag saying when the
    ///    `/BaseFont` was ambiguous.
    /// 2. **Whether the face can show THIS RUN.** Acceptance is per run, not
    ///    per page: a `/Differences` array that reassigns one code makes a
    ///    face unusable for text containing that character and perfectly
    ///    usable for text that does not.
    /// 3. **Whether a real Bold or Italic of the run's family would be
    ///    accepted** —
    ///    [`FontPreflight::real_bold`](crate::FontPreflight::real_bold)
    ///    and its italic twin. `Some` means route the button to `set_font`
    ///    with that selector; `None` means route it to `set_synthetic`. It
    ///    does **not** mean grey the button out — synthesis is a real route.
    ///
    /// # Why a session method and not a free function over `Document`
    ///
    /// Same reason as [`Self::preview_style_resolution`]: the answer must be
    /// about the page **as the operator is looking at it**, which after any
    /// accepted edit is the session's staged content, not the base document's.
    ///
    /// # Errors
    ///
    /// [`FormatError::Encrypted`](crate::FormatError::Encrypted),
    /// a bad page index, a page with no `/Contents`, a content-parse failure,
    /// or the location failures the planner reports (no match, unsupported
    /// anchor, unresolvable font resource). A font resource that would
    /// **refuse** is never an error here — that is the answer, carried as
    /// [`FontAcceptance::Refused`](crate::FontAcceptance::Refused).
    pub fn preview_font_resources(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
    ) -> Result<crate::FontPreflight, crate::FormatError> {
        crate::verbs::preview::font_resources(self.session.core(), page_index, find, pinned_span)
    }

    /// [`text().preview_font_resources`](crate::edit::EditSession::text) for the text the caller is
    /// ABOUT TO WRITE.
    ///
    /// `find`/`pinned_span` locate the run exactly as before; `candidate` is
    /// the replacement text whose characters every face is tested against —
    /// through the same gate `set_font` applies, embedded-subset floor
    /// included. So the operator's question *"if the character isn't
    /// available in a pdf are we able to change to a different font?"* gets
    /// an exact list: `FontPreflight::accepted()` are the page faces that can
    /// hold it, `FontPreflight::standard_14` says which of the fourteen can
    /// (and whether each is already on the page or would be authored), and a
    /// refusal names the first character the face cannot hold
    /// (`FontAcceptance::Refused { character }`).
    ///
    /// An empty `candidate` tests the located text, i.e. behaves exactly as
    /// [`text().preview_font_resources`](crate::edit::EditSession::text).
    ///
    /// # Errors
    ///
    /// As [`text().preview_font_resources`](crate::edit::EditSession::text).
    pub fn preview_font_resources_for(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
        candidate: &str,
    ) -> Result<crate::FontPreflight, crate::FormatError> {
        crate::verbs::preview::font_resources_for(
            self.session.core(),
            page_index,
            find,
            pinned_span,
            candidate,
        )
    }

    /// Which characters a located text run will accept — asked **before** the
    /// first keystroke rather than refused after the last. Ask once per run
    /// and keep the set; [`Self::preview_font_resources_for`] walks the whole
    /// page and is for *which face could hold this text*.
    ///
    /// # The guarantee
    ///
    /// **A character in `RunRepertoire::accepted` is one
    /// [`TextEditsMut::edit_text`] will not refuse for this run** — by construction,
    /// not by assertion: acceptance is decided by calling the accepting code
    /// (`encode_char` / `encode_str`) plus the same subset-floor test the edit
    /// path applies, in the same order, with the same `prefer` seed. A second
    /// description of those rules would drift (`R221`).
    ///
    /// It is **strict**: the repertoire comes from the run's own resource, so
    /// an embedded subset is narrowed to the codes this page already carries
    /// (`R-INV-1`), not widened to what the face could draw.
    ///
    /// # Errors
    ///
    /// [`crate::FormatError::Encrypted`],
    /// [`crate::FormatError::PageIndex`], a page with no
    /// `/Contents`, and the location failures — a `find` that matches nothing,
    /// an ambiguous match, an unresolvable font resource.
    ///
    /// A run whose font has **no usable encoding** is *not* an error: it
    /// returns an empty repertoire with `RunRepertoire::reason` set, so an
    /// editor can decline to open rather than open and refuse every key. The
    /// requesting shell asked for that distinction by name.
    pub fn run_repertoire(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
    ) -> Result<crate::RunRepertoire, crate::FormatError> {
        self.run_repertoire_with(
            page_index,
            find,
            pinned_span,
            &crate::EditOptions::default(),
        )
    }

    /// [`run_repertoire`](Self::run_repertoire), answered for an edit made
    /// with `opts`.
    ///
    /// Only [`EditOptions::embedded_glyphs`](crate::EditOptions::embedded_glyphs)
    /// changes the answer: with a reader, an embedded TrueType subset also
    /// accepts a character its program outlines but the page never shows,
    /// when [`edit_text`](TextEditsMut::edit_text) with the same `opts` would add it
    /// to the font dictionary (decision 172). Pass the options the edit will
    /// use, so the query and the edit agree.
    ///
    /// # Errors
    ///
    /// As [`run_repertoire`](Self::run_repertoire).
    pub fn run_repertoire_with(
        self,
        page_index: usize,
        find: &str,
        pinned_span: Option<ByteSpan>,
        opts: &crate::EditOptions,
    ) -> Result<crate::RunRepertoire, crate::FormatError> {
        crate::verbs::preview::repertoire(self.session.core(), page_index, find, pinned_span, opts)
    }
}

impl<H: TextHost> TextEdits<'_, H> {
    /// Lay out `req`'s replacement exactly as [`TextEditsMut::edit_text`] would
    /// commit it, writing nothing (`Pass 366.0`).
    ///
    /// For a shell drawing typed text in the run's own font while the
    /// operator types: the codes, positions, refusals and disclosures come
    /// from the same plan the commit runs, so what is drawn is what Enter
    /// produces. `pdfcer_render::edit_preview::preview_outlines` turns the
    /// result into page-space outlines through the renderer's own font
    /// loading.
    ///
    /// **Cost.** The first call on a page decodes its content and walks it
    /// (hundreds of milliseconds on a large CAD page); later calls reuse
    /// that and cost a few milliseconds, until an edit changes the page.
    /// A shell may call this once when its editor opens to pay the first
    /// cost up front. `&self`: a shell may call it while a render worker
    /// holds a shared handle to the session. The cache sits behind a lock
    /// inside the session, which stays `Send + Sync`.
    ///
    /// **Scope.** Page content only. Text inside a form XObject returns the
    /// page's own error (usually [`crate::EditError::NoMatch`])
    /// although [`TextEditsMut::edit_text`] with [`crate::EditTarget::Auto`]
    /// would go on to edit it; a [`crate::EditTarget::Form`]
    /// request is refused as unsupported.
    ///
    /// Nothing is staged, no command is recorded, and the undo stack does
    /// not change.
    ///
    /// # Errors
    ///
    /// The same [`crate::EditError`] [`TextEditsMut::edit_text`] returns
    /// for the page's content: a refused character, no match, an
    /// unsupported run, an encrypted document, a bad page index.
    pub fn edit_text_preview(
        self,
        req: &crate::EditRequest,
        opts: &crate::EditOptions,
    ) -> Result<crate::TextEditPreview, crate::EditError> {
        crate::verbs::replace::edit_text_preview(self.session, req, opts)
    }

    /// Whether the run whose show operator `span` names can be edited at all
    /// — asked at caret placement, before the operator types anything.
    ///
    /// Plans a deletion of the whole operator through the same path as
    /// [`Self::edit_text_preview`] and discards the plan, so every run-level
    /// refusal [`TextEditsMut::edit_text`] would give (vertical writing, an
    /// unreadable font map, a rotated run, an encrypted file, …) arrives here
    /// first, with the same value. Per-character refusals are not run-level
    /// and are answered by [`Self::run_repertoire`]. Page content only; a
    /// run inside a form XObject is asked with [`Self::edit_capability_for`].
    ///
    /// # Errors
    ///
    /// The [`crate::EditError`] an edit of this run would raise;
    /// [`crate::EditError::PinnedSpanNotFound`] when `span` names
    /// no show operator on the page.
    pub fn edit_capability(
        self,
        page_index: usize,
        span: ByteSpan,
    ) -> Result<(), crate::EditError> {
        let req = crate::EditRequest::whole_operator(page_index, span, "");
        self.edit_text_preview(&req, &crate::EditOptions::default())
            .map(|_| ())
    }
}
