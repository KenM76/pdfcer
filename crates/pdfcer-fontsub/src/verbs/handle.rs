//! The font embed/unembed feature handles: `session.fonts()` queries and
//! `session.fonts_mut()` edits, generic over [`FontSubHost`].

use super::session::{self, FontSubHost};
use crate::font_embed_missing::{EmbedPlan, EmbedRequest};
use crate::font_unembed::{UnembedPlan, UnembedRequest};

/// Read-only font plan queries; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Fonts<'a, H> {
    host: &'a H,
}

impl<H> Clone for Fonts<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Fonts<'_, H> {}

impl<'a, H> Fonts<'a, H> {
    /// The font queries over `host`.
    pub const fn new(host: &'a H) -> Self {
        Self { host }
    }
}

/// Font embed/unembed edits over a mutable borrow of the host; each verb
/// commits one undo entry.
#[derive(Debug)]
pub struct FontsMut<'a, H> {
    host: &'a mut H,
}

impl<'a, H> FontsMut<'a, H> {
    /// The font edits over `host`.
    pub const fn new(host: &'a mut H) -> Self {
        Self { host }
    }
}

impl<H: FontSubHost> Fonts<'_, H> {
    /// What [`FontsMut::unembed_fonts`] would do, computed without changing
    /// anything.
    ///
    /// A **pure query** — it builds the font inventory, resolves object
    /// identities and reads the XMP packet, and mutates nothing, so a front
    /// end may call it to decide whether to *offer* a control (R83: ask
    /// before offering) and to render the pre-commit disclosure.
    ///
    /// The returned [`UnembedPlan`] is the same value
    /// [`FontsMut::unembed_fonts`] returns, produced by the same function, so a
    /// preview and a commit cannot disagree about what happened.
    ///
    /// ⚠️ Not free. The inventory sweep decodes every embedded font program
    /// (it must, to read the `OS/2` table), so this is a
    /// once-per-interaction call, never a per-frame one. The GUI caches the
    /// inventory on the open document for exactly this reason.
    #[must_use]
    pub fn unembed_preview(&self, request: &UnembedRequest) -> UnembedPlan {
        session::unembed_preview(self.host, request)
    }

    /// Why [`FontsMut::unembed_fonts`] would refuse this document outright, or
    /// `None`.
    ///
    /// Document-level refusals only — the per-font ones are data in the
    /// plan, not errors, because a document with one blocked font and nine
    /// removable ones is a document where the operation should still run.
    ///
    /// A **pure query**, safe to call every frame (R83).
    ///
    /// # PDF/A is deliberately NOT here
    ///
    /// A PDF/A-identified document is not refused by the core. Unembedding
    /// genuinely breaks that conformance — every part of ISO 19005 requires
    /// embedded fonts — but it is a consequence the operator may knowingly
    /// accept, not a structural impossibility. The core *reports* it
    /// ([`UnembedPlan::pdfa`]) and the shells gate on it; putting the gate
    /// here would make a library refuse an operation its caller had already
    /// disclosed and confirmed.
    #[must_use]
    pub fn unembed_refusal(&self) -> Option<H::Error> {
        self.host.font_rewrite_refusal()
    }

    /// What [`FontsMut::embed_fonts`] would do, computed without changing
    /// anything.
    ///
    /// A **pure query** — it builds the font inventory, resolves object
    /// identities, sniffs each donor's framing and reads its embedding
    /// permission, and mutates nothing. A front end may call it to decide
    /// whether to *offer* a control (R83) and to render the pre-commit
    /// disclosure.
    ///
    /// The returned [`EmbedPlan`] is the same value [`FontsMut::embed_fonts`]
    /// returns, produced by the same function, so a preview and a commit
    /// cannot disagree about what happened.
    ///
    /// ⚠️ Not free. The inventory sweep decodes every embedded font program,
    /// so this is a once-per-interaction call and never a per-frame one. A
    /// GUI should recompute it only when the document changes or the set of
    /// available faces does.
    #[must_use]
    pub fn embed_preview(&self, request: &EmbedRequest) -> EmbedPlan {
        session::embed_preview(self.host, request)
    }

    /// Why [`FontsMut::embed_fonts`] would refuse this document outright, or
    /// `None`.
    ///
    /// Document-level refusals only — the per-font ones are data in the
    /// plan, because a document with one refused font and nine embeddable
    /// ones is a document where the operation should still run.
    ///
    /// A **pure query**, safe to call every frame (R83).
    ///
    /// # PDF/A is deliberately NOT here, for the opposite reason
    ///
    /// [`Fonts::unembed_refusal`] leaves PDF/A out because unembedding breaks
    /// a conformance claim and that is the operator's to accept. Embedding
    /// leaves it out because it moves a file **toward** ISO 19005
    /// conformance — there is nothing to gate. [`EmbedPlan::pdfa`] reports
    /// the claim for context and pdfcer validates none of it.
    #[must_use]
    pub fn embed_refusal(&self) -> Option<H::Error> {
        self.host.font_rewrite_refusal()
    }
}

impl<H: FontSubHost> FontsMut<'_, H> {
    /// **Remove embedded font programs**, as ONE undoable command.
    ///
    /// The first destructive operation on a document's fonts. Everything it
    /// does is described in [`pdfcer_fontsub::font_unembed`]'s module docs; this is
    /// the committing half.
    ///
    /// # What one call writes
    ///
    /// Per target font: the `/FontDescriptor` loses its `/FontFile`,
    /// `/FontFile2` or `/FontFile3` entry (§9.9 Table 126), plus `/CIDSet`
    /// and `/CharSet` if present; the font dictionary's `/BaseFont` and the
    /// descriptor's `/FontName` lose their §9.6.4 subset tag together
    /// (Table 122 makes the two equal by `shall`); and the font-program
    /// object — and any `/CIDSet` stream — is freed.
    ///
    /// **No content stream is touched.** Not one text-showing operator
    /// changes, and `/Widths` is left exactly as it was, so every glyph
    /// keeps its advance. What changes is which face draws inside those
    /// advances.
    ///
    /// # ONE undo entry, however many fonts
    ///
    /// §11.3's rule: one operator gesture is one undo entry. "Unembed every
    /// removable font" is one gesture, and a partial undo of it — three
    /// fonts restored, four not — is a document state the operator never
    /// asked for and could not describe.
    ///
    /// # Bytes are reclaimed by a FULL REWRITE, not by this call
    ///
    /// [`UnembedPlan::bytes_reclaimable`] is what a full rewrite drops. An
    /// incremental save (the default) *appends* an update section, so the
    /// freed objects' bytes stay in the prior revision and the file gets
    /// **larger**. The operation is still correct — a conforming reader
    /// follows the newest cross-reference section and sees no font program —
    /// but an operator whose goal is a smaller file needs
    /// `to_full_bytes`. Every shell that reports the byte figure
    /// must report the mode that delivers it.
    ///
    /// # Errors
    ///
    /// - `EditError::DocumentEncrypted` — pdfcer does not yet write
    ///   encrypted files, so a mutation would corrupt the per-object
    ///   encryption. Checked **before any mutation**.
    /// - `EditError::CertificationForbidsChange` — §12.8.2.2 Table 254.
    ///   Unembedding is not annotation work, so the strict gate applies:
    ///   `P = 1` and `P = 2` both refuse.
    /// - `EditError::NoFontsToUnembed` — the plan selected nothing. Its
    ///   payload carries the plan, so a caller can still show *why* every
    ///   candidate refused rather than reporting a bare failure.
    pub fn unembed_fonts(&mut self, request: &UnembedRequest) -> Result<UnembedPlan, H::Error> {
        session::unembed_fonts(self.host, request)
    }

    /// **Add the font programs** a document references but does not carry,
    /// as ONE undoable command.
    ///
    /// The constructive mirror of [`FontsMut::unembed_fonts`]. Everything it
    /// does is described in [`pdfcer_fontsub::font_embed_missing`]'s module docs;
    /// this is the committing half.
    ///
    /// # What one call writes
    ///
    /// Per target font, at most four objects and never more:
    ///
    /// | Object | When |
    /// |---|---|
    /// | a new `/FontFile2` or `/FontFile3` stream, deflated | always |
    /// | the existing `/FontDescriptor`, gaining that one key | [`EmbedShape::Attach`](pdfcer_fontsub::font_embed_missing::EmbedShape::Attach) |
    /// | a new `/FontDescriptor` from pdfcer's compiled Core-14 data | [`EmbedShape::Synthesise`](pdfcer_fontsub::font_embed_missing::EmbedShape::Synthesise) |
    /// | the font dictionary — `/Widths`, `/FirstChar`, `/LastChar`, `/Encoding`, a dropped subset tag, or a `/Subtype` re-declaration | only when one of those applies |
    ///
    /// **No content stream is touched**, and no glyph moves: positions come
    /// from `/Widths`, which is either preserved untouched or written from
    /// the very Adobe Core-14 metrics a reader was already applying. What
    /// changes is which face draws inside those advances.
    ///
    /// # ONE undo entry, however many fonts
    ///
    /// §11.3's rule: one operator gesture is one undo entry. A partial undo
    /// — three fonts embedded, four reverted — is a state the operator never
    /// asked for and could not describe. A front end that needs finer
    /// control offers the per-font operation instead of splitting this one.
    ///
    /// # The file gets BIGGER, and that is the point
    ///
    /// The exact mirror of [`FontsMut::unembed_fonts`]'s counter-intuitive note.
    /// Embedding adds font programs; [`EmbedPlan::bytes_added_uncompressed`]
    /// is the ceiling before deflate. Unlike unembedding, **the save mode
    /// does not change the outcome** — an incremental update appends the new
    /// objects and a full rewrite writes them once, and either way the
    /// programs are in the file.
    ///
    /// # Errors
    ///
    /// - `EditError::DocumentEncrypted` — pdfcer does not yet write
    ///   encrypted files. Checked **before any mutation**.
    /// - `EditError::CertificationForbidsChange` — §12.8.2.2 Table 254.
    /// - `EditError::NoFontsToEmbed` — the plan selected nothing. The
    ///   per-font reasons are in the plan, which the caller still has.
    /// - `EditError::ObjectNumbersExhausted` — no free object numbers.
    pub fn embed_fonts(&mut self, request: &EmbedRequest) -> Result<EmbedPlan, H::Error> {
        session::embed_fonts(self.host, request)
    }
}
