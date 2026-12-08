//! A text edit's typing preview: the glyphs, colours and fallback face an
//! edit would commit, with nothing written.
//!
//! Produced by `pdfcer-core`'s `EditSession::edit_text_preview` and drawn
//! by `pdfcer-render`'s `edit_preview`. Defined here rather than in core so
//! a renderer can draw one without core; core re-exports it under
//! `text_edit`.

use pdfcer_model::object::Dict;

/// A replacement laid out exactly as `pdfcer_core::EditSession::edit_text` would
/// commit it, with nothing written (`Pass 366.0`).
///
/// Returned by `pdfcer_core::EditSession::edit_text_preview`. The glyph codes,
/// positions and refusals come from the same plan the commit runs, so a
/// shell drawing these glyphs while the operator types shows what Enter
/// will produce. `pdfcer_render::edit_preview` turns it into outlines.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextEditPreview {
    /// The page the run is on.
    pub page_index: usize,
    /// The font resource name (the `Tf` operand) the replacement is set in:
    /// the run's own, or a same-face sibling under
    /// `pdfcer_core::text_edit::EditOptions::sibling_fonts`.
    pub font_resource: Vec<u8>,
    /// That font's dictionary, as the session sees it.
    pub font: Dict,
    /// `/BaseFont`, verbatim.
    pub base_font: String,
    /// One entry per code of the replacement, in order.
    pub glyphs: Vec<PreviewGlyph>,
    /// The replacement's advance box `[x0, y0, x1, y1]` in page user space
    /// (points, y up): the width the commit will occupy, and the font's
    /// ascent to descent (§9.8 Table 122).
    pub bbox: [f64; 4],
    /// The run's non-stroking colour.
    pub fill: PreviewColour,
    /// The run's stroking colour (text render modes 1, 2, 5, 6).
    pub stroke: PreviewColour,
    /// The run's text rendering mode `Tr` (§9.3.6 Table 106).
    pub render_mode: i64,
    /// What the commit's `pdfcer_core::text_edit::EditReport::disclosures` would say.
    pub disclosures: Vec<String>,
    /// The part of the request laid out, when the edit was narrowed to it:
    /// the byte range of the request's `find` that is replaced and the
    /// replacement text for it. `glyphs` and `bbox` cover that text only.
    /// `None` when the whole `replace` was laid out.
    ///
    /// A match spanning several show operators is trimmed to what differs:
    /// the common prefix and suffix of `find` and `replace` are left as the
    /// producer placed them, keeping at least one `find` character (the
    /// `span:` disclosure). Appending `_` to `"ab "` gives `Some((2..3, " _"))`.
    pub rewritten: Option<(std::ops::Range<usize>, String)>,
    /// The decoded font program the commit would embed in place of the
    /// document's, when the edit augments a subset from an installed face
    /// (decision 173, `pdfcer_core::text_edit::EditOptions::with_subset_augment`). `font`'s
    /// `/FontDescriptor` is then the new descriptor, inline, whose
    /// `/FontFile2` does not resolve until the commit; draw from these bytes.
    /// `None` when the document's own program is used.
    pub font_program: Option<Vec<u8>>,
    /// The decoded `/CIDToGIDMap` the commit would write in place of the
    /// document's (ISO 32000-2 §9.7.4.2, Table 117), when the edit augments
    /// a composite font whose map is a stream: `font`'s descendant then
    /// refers to a stream that does not resolve until the commit; map CIDs
    /// to glyphs through these bytes. `None` when the document's own map, or
    /// `/Identity`, applies.
    pub cid_to_gid: Option<Vec<u8>>,
    /// The face the characters the run's font cannot take are set in, under
    /// `pdfcer_core::text_edit::EditOptions::fallback`; the glyphs with
    /// [`PreviewGlyph::fallback`] set are drawn from it. `None` otherwise.
    pub fallback: Option<PreviewFallback>,
}

/// One glyph of a [`TextEditPreview`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PreviewGlyph {
    /// The character typed, when the code maps back to one.
    pub ch: Option<char>,
    /// The character code the commit will write (§9.4.3).
    pub code: u32,
    /// Glyph space in text-space units (one unit = one em at size 1) to page
    /// user space: `[Tfs×Th 0 0 Tfs x Trise] × Tm × CTM` (§9.4.4). A font
    /// program's outline, scaled by `1/unitsPerEm`, lands on the page
    /// through this matrix.
    pub matrix: [f64; 6],
    /// Whether the glyph is set in [`TextEditPreview::fallback`]'s face
    /// rather than the run's font; `code` is then that face's code.
    pub fallback: bool,
}

/// A run's colour as its operators set it (§8.6.4).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PreviewColour {
    /// DeviceGray, one component in `0..=1`. Also the initial colour.
    Gray(f64),
    /// DeviceRGB.
    Rgb([f64; 3]),
    /// DeviceCMYK.
    Cmyk([f64; 4]),
    /// Any other space (ICC-based, Separation, a pattern…); the operator
    /// bytes that set it.
    Other(Vec<u8>),
}

/// The fallback face a [`TextEditPreview`]
/// draws its fallback glyphs from.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PreviewFallback {
    /// The `/Font` resource key the commit names it by.
    pub font_resource: Vec<u8>,
    /// Its font dictionary. For an added embedded subset the descendant and
    /// descriptor are inline and the program does not resolve until the
    /// commit; draw from [`Self::font_program`].
    pub font: Dict,
    /// `/BaseFont`, verbatim.
    pub base_font: String,
    /// The decoded program of an added embedded subset; `None` otherwise.
    pub font_program: Option<Vec<u8>>,
}

impl TextEditPreview {
    /// A preview of no glyphs in `font`, on page `page_index`: an empty
    /// advance box, black fill and stroke, render mode 0, nothing disclosed.
    /// The producer fills the remaining fields.
    #[must_use]
    pub fn new(page_index: usize, font_resource: Vec<u8>, font: Dict, base_font: String) -> Self {
        Self {
            page_index,
            font_resource,
            font,
            base_font,
            glyphs: Vec::new(),
            bbox: [0.0; 4],
            fill: PreviewColour::Gray(0.0),
            stroke: PreviewColour::Gray(0.0),
            render_mode: 0,
            disclosures: Vec::new(),
            rewritten: None,
            font_program: None,
            cid_to_gid: None,
            fallback: None,
        }
    }
}

impl PreviewGlyph {
    /// Code `code` for `ch`, placed by `matrix`, set in the run's own font.
    #[must_use]
    pub const fn new(ch: Option<char>, code: u32, matrix: [f64; 6]) -> Self {
        Self {
            ch,
            code,
            matrix,
            fallback: false,
        }
    }

    /// This glyph, set in the fallback face when `fallback` is true.
    #[must_use]
    pub const fn with_fallback(mut self, fallback: bool) -> Self {
        self.fallback = fallback;
        self
    }
}

impl PreviewFallback {
    /// The fallback face `font`, named `font_resource`, with no added
    /// program.
    #[must_use]
    pub fn new(font_resource: Vec<u8>, font: Dict, base_font: String) -> Self {
        Self {
            font_resource,
            font,
            base_font,
            font_program: None,
        }
    }
}
