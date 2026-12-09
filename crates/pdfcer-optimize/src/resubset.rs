//! Font re-subsetting in an optimize run: an embedded TrueType program
//! (`/FontFile2`) cut down to the glyphs the document draws.
//!
//! Core finds what each font shows ([`super::glyph_usage`]), decides which
//! programs are safe to cut and writes the result; the cutting itself is a
//! [`FontResubsetter`] a shell installs (`pdfcer-render`'s), so core holds no
//! font-program code. Every glyph ID is kept and unused glyph records are
//! emptied, so content streams, `/Widths`, `/W`, `/Encoding` and
//! `/CIDToGIDMap` stay as they are. The program gets a fresh subset tag
//! (ISO 32000-2 §9.6.4: different subsets in one file have different tags).
//!
//! Subsets of one face held as separate programs (a producer that writes a
//! face once as a simple font and once as a CIDFont) are merged into one
//! program when [`ResubsetFonts::merge`] is on and the cutter can prove they
//! were cut from the same font ([`FontResubsetter::merge`]).
//!
//! A descriptor's `/CIDSet` or `/CharSet` (ISO 32000-1 §9.8.3 Table 124,
//! §9.8.1 Table 122) is left as it is. A glyph is present in a program by its
//! structure (an ID below `numGlyphs`, a charset entry), not its outline, so
//! an emptied glyph is still present and the list stays true; dropping its
//! entries would make it under-claim, which PDF/A-2 and -3 forbid
//! (ISO 19005-2 §6.2.11.4.2). The one list written is the one a cut makes
//! owed: an untagged font in a PDF/A-1 document becomes a subset, so it
//! gains a list of every glyph its program holds
//! ([`FontResubsetter::present_glyphs`], [`ResubsetTarget::listed`]).

use pdfcer_model::object::ObjId;

pub use pdfcer_fonts::resubset::{
    FontResubsetter, FontUse, PresentGlyphs, ResubsetProgram, ResubsetRefusal, ResubsetRequest,
};

/// [`super::OptimizeSettings::resubset`]: re-subset every eligible font
/// with `source`.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ResubsetFonts {
    /// The cutter.
    pub source: &'static dyn FontResubsetter,
    /// Merge subsets of one face into one program. On by default.
    pub merge: bool,
}

impl ResubsetFonts {
    /// Re-subset with `source`, merging subsets of one face.
    #[must_use]
    pub fn new(source: &'static dyn FontResubsetter) -> Self {
        Self {
            source,
            merge: true,
        }
    }

    /// A request naming no cutter yet: what a saved profile's
    /// `resubset-fonts = true` reads as, since core holds no font-program
    /// code. Until a shell installs one ([`Self::with_source`],
    /// [`super::OptimizeSettings::install_resubsetter`]) every program is
    /// kept whole and refused with the token `no-cutter`.
    #[must_use]
    pub fn unbound() -> Self {
        Self::new(&NO_RESUBSETTER)
    }

    /// Whether a cutter is installed: false for [`Self::unbound`].
    #[must_use]
    pub fn is_bound(&self) -> bool {
        !std::ptr::addr_eq(self.source, &NO_RESUBSETTER)
    }

    /// These settings cut with `source`, keeping [`Self::merge`].
    #[must_use]
    pub fn with_source(self, source: &'static dyn FontResubsetter) -> Self {
        Self { source, ..self }
    }

    /// These settings with [`Self::merge`] off: each program is cut on its
    /// own.
    #[must_use]
    pub fn without_merge(self) -> Self {
        Self {
            merge: false,
            ..self
        }
    }
}

/// The cutter of [`ResubsetFonts::unbound`]: refuses every program.
pub static NO_RESUBSETTER: NoResubsetter = NoResubsetter;

/// A [`FontResubsetter`] that cuts nothing: every program is refused with
/// the token `no-cutter`, so a request no shell bound is disclosed, not
/// silently dropped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoResubsetter;

impl FontResubsetter for NoResubsetter {
    fn resubset(
        &self,
        _request: &ResubsetRequest<'_, '_>,
    ) -> Result<ResubsetProgram, ResubsetRefusal> {
        Err(ResubsetRefusal::new(
            "no-cutter",
            "no font cutter is installed, so the program is kept whole",
        ))
    }
}

/// Two settings are equal when they name the same cutter and agree on
/// merging.
impl PartialEq for ResubsetFonts {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self.source, other.source) && self.merge == other.merge
    }
}

/// What a re-subset run does: [`super::OptimizePlan::resubset`].
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct ResubsetPlan {
    /// The programs it cuts, in id order.
    pub targets: Vec<ResubsetTarget>,
    /// The fonts it leaves, each with why.
    pub refused: Vec<ResubsetRefused>,
    /// Subsets of one face it found but did not merge, each with why. Each
    /// program is still cut on its own.
    pub unmerged: Vec<ResubsetUnmerged>,
}

impl ResubsetPlan {
    /// Stored bytes the cut programs save.
    #[must_use]
    pub fn saving(&self) -> u64 {
        self.targets
            .iter()
            .map(|t| t.before_bytes.saturating_sub(t.after_bytes))
            .sum()
    }
}

/// One program the run cuts.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ResubsetTarget {
    /// The program stream.
    pub program: ObjId,
    /// The other programs of the same face this one replaces, deleted by
    /// the run: their fonts draw from [`Self::program`] after it. Empty
    /// unless subsets were merged.
    pub merged: Vec<ObjId>,
    /// The fonts drawing from it, in id order.
    pub fonts: Vec<ObjId>,
    /// The font name before and after re-tagging, such as `Arial` to
    /// `KQZBXA+Arial`.
    pub name_before: String,
    /// See [`Self::name_before`].
    pub name_after: String,
    /// Glyphs with an outline left.
    pub glyphs_kept: u32,
    /// Glyphs in the program.
    pub glyphs_total: u32,
    /// The stored size now of the program and of every program in
    /// [`Self::merged`].
    pub before_bytes: u64,
    /// Its stored size after the cut, Flate-compressed.
    pub after_bytes: u64,
    /// The new program, Flate-compressed.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub data: Vec<u8>,
    /// Its decoded length, for `/Length1`.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub length1: usize,
    /// The descriptors given the `/CIDSet` or `/CharSet` PDF/A-1 requires
    /// of a subset (ISO 19005-1 §6.3.5), which their fonts lacked and
    /// would owe once the cut tags them. Each lists every glyph the program
    /// holds, so it is also exact for PDF/A-2 and -3 (ISO 19005-2
    /// §6.2.11.4.2). Empty unless the document claims PDF/A-1.
    pub listed: Vec<ObjId>,
    /// The program, fonts, descendant CIDFonts and descriptors as planned:
    /// what the apply rewrites, and checks has not changed.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub before: Vec<(ObjId, pdfcer_model::object::Object)>,
    /// The list each of [`Self::listed`] gains.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub lists: Vec<super::resubset_list::OwedList>,
}

/// A font the run leaves as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResubsetRefused {
    /// The font dictionary, when it is an indirect object.
    pub font: Option<ObjId>,
    /// Its `/BaseFont`.
    pub name: String,
    /// The refusal.
    pub why: ResubsetRefusal,
}

impl ResubsetRefused {
    /// Workspace-internal constructor: pdfcer-core builds these; not public API.
    #[doc(hidden)] // workspace-internal: pdfcer-core builds these, not API
    #[must_use]
    pub const fn new(font: Option<ObjId>, name: String, why: ResubsetRefusal) -> Self {
        Self { font, name, why }
    }
}

/// Subsets of one face the run found and left as separate programs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResubsetUnmerged {
    /// The face name, without a subset tag, such as `Calibri`.
    pub face: String,
    /// The programs, in id order.
    pub programs: Vec<ObjId>,
    /// Why they were not merged.
    pub why: ResubsetRefusal,
}
