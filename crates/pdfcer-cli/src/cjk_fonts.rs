//! The face for text in a non-embedded Chinese, Japanese or Korean font
//! (decision 240). The engine never looks for fonts; [`attach`] hands it
//! `pdfcer-host`'s search (`pdfcer_host::cjk_fonts`): the `fonts/cjk/`
//! folder beside the executable, then a known font of the operating
//! system's font folders. The face used is named in the render notes as
//! `<font> -> <label>`; nothing found leaves the engine's Latin floor, also
//! disclosed.

use std::sync::OnceLock;

use pdfcer_host::cjk_fonts::{CjkFaces, CjkSearch};
use pdfcer_render::FontEnvironment;

/// Install the lazy CJK face loader on `env`. One cache serves the process,
/// so a face file is read at most once however many environments are built.
pub(crate) fn attach(env: &mut FontEnvironment) {
    static FACES: OnceLock<CjkFaces> = OnceLock::new();
    FACES
        .get_or_init(|| CjkFaces::new(CjkSearch::for_this_machine()))
        .attach(env);
}

/// The note for characters a substitute face (a CJK face or a bundled one)
/// had no glyph for; the face itself is named in the faces notes.
pub(crate) fn report_missing(d: &pdfcer_render::Diagnostics) {
    if d.glyphs_missing_from_substitute > 0 {
        eprintln!(
            "pdfcer: note: {} character(s) had no glyph in the substitute face drawing their font \
and were drawn as .notdef or omitted",
            d.glyphs_missing_from_substitute
        );
    }
}
