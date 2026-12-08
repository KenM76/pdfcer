//! The seam through which an optimize run cuts an embedded font program down
//! to the glyphs a document draws: the request a shell's cutter receives,
//! what it returns, and the cutter trait itself.
//!
//! Defined here rather than in `pdfcer-core` so a renderer can implement it
//! without core; core re-exports it under `optimize::resubset`.

use std::collections::BTreeSet;

use pdfcer_model::object::ObjId;
use pdfcer_model::view::DocumentView;

/// Cuts an embedded font program down on `pdfcer-core`'s behalf.
///
/// Implementations must be pure functions of the request, so a plan and its
/// apply agree.
pub trait FontResubsetter: Send + Sync + std::fmt::Debug {
    /// `request.program` keeping every glyph its users can draw with the
    /// codes they show, glyph 0, and every component of a kept composite
    /// glyph, with every other glyph record empty and every glyph ID kept.
    ///
    /// # Errors
    ///
    /// [`ResubsetRefusal`] naming why the program was left as it is.
    fn resubset(
        &self,
        request: &ResubsetRequest<'_, '_>,
    ) -> Result<ResubsetProgram, ResubsetRefusal>;

    /// One program holding every glyph record of `programs`, which are
    /// subsets of one face, with every glyph ID kept, so each subset's
    /// users draw what they drew before. The default refuses, so a cutter
    /// need not merge.
    ///
    /// # Errors
    ///
    /// [`ResubsetRefusal`] when the programs cannot be shown to be cut from
    /// one font, or a glyph differs between them.
    fn merge(&self, programs: &[&[u8]]) -> Result<ResubsetProgram, ResubsetRefusal> {
        let _ = programs;
        Err(ResubsetRefusal::new(
            "merge-unsupported",
            "the font cutter does not merge subsets",
        ))
    }

    /// The glyphs `program` holds by its structure, outlines not inspected
    /// (an emptied glyph is present): what a `/CIDSet` or `/CharSet` it is
    /// given must list. The default refuses, so a cutter need not read
    /// them, and a PDF/A-1 font owing a list is then left whole.
    ///
    /// # Errors
    ///
    /// [`ResubsetRefusal`] when the program cannot be read.
    fn present_glyphs(&self, program: &[u8]) -> Result<PresentGlyphs, ResubsetRefusal> {
        let _ = program;
        Err(ResubsetRefusal::new(
            "list-unsupported",
            "the font cutter does not read which glyphs a program holds",
        ))
    }
}

/// The glyphs a font program holds by its structure
/// ([`FontResubsetter::present_glyphs`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PresentGlyphs {
    /// A TrueType program: glyph IDs `0..n` (`maxp.numGlyphs`).
    Count(u32),
    /// A CID-keyed CFF program: CID 0 and every CID its charset maps to a
    /// glyph other than 0.
    Cids(BTreeSet<u32>),
    /// A name-keyed CFF program: every glyph name in its charset but
    /// `.notdef`.
    Names(BTreeSet<Vec<u8>>),
}

/// One program to cut, with every font that draws from it.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ResubsetRequest<'a, 'v> {
    /// The document, for reading each user's font dictionary.
    pub view: &'a DocumentView<'v>,
    /// The program, decoded.
    pub program: &'a [u8],
    /// The fonts drawing from it.
    pub users: &'a [FontUse<'a>],
}

impl<'a, 'v> ResubsetRequest<'a, 'v> {
    /// A request to cut `program` for `users`.
    #[must_use]
    pub fn new(view: &'a DocumentView<'v>, program: &'a [u8], users: &'a [FontUse<'a>]) -> Self {
        Self {
            view,
            program,
            users,
        }
    }
}

/// One font drawing from a program, and the codes the document shows with
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FontUse<'a> {
    /// The font dictionary a `Tf` selects: the simple font, or the Type 0
    /// font over the CIDFont holding the program.
    pub font: ObjId,
    /// Its shown codes: one byte each for a simple font, two for a Type 0
    /// font under `Identity-H` or `-V`.
    pub codes: &'a BTreeSet<u32>,
}

impl<'a> FontUse<'a> {
    /// `font`, showing `codes`.
    #[must_use]
    pub fn new(font: ObjId, codes: &'a BTreeSet<u32>) -> Self {
        Self { font, codes }
    }
}

/// A cut program.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResubsetProgram {
    /// The complete new program.
    pub program: Vec<u8>,
    /// Glyphs with an outline left.
    pub glyphs_kept: u32,
    /// Glyphs in the program (`maxp.numGlyphs`, unchanged).
    pub glyphs_total: u32,
}

impl ResubsetProgram {
    /// `program`, keeping `glyphs_kept` of `glyphs_total` outlines.
    #[must_use]
    pub fn new(program: Vec<u8>, glyphs_kept: u32, glyphs_total: u32) -> Self {
        Self {
            program,
            glyphs_kept,
            glyphs_total,
        }
    }
}

/// Why a program was left as it is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{reason}")]
#[non_exhaustive]
pub struct ResubsetRefusal {
    /// A stable kebab-case token for scripts, such as `fstype-restricted`.
    pub token: &'static str,
    /// A sentence for the disclosure.
    pub reason: String,
}

impl ResubsetRefusal {
    /// A refusal under `token`, explained by `reason`.
    #[must_use]
    pub fn new(token: &'static str, reason: impl Into<String>) -> Self {
        Self {
            token,
            reason: reason.into(),
        }
    }
}
