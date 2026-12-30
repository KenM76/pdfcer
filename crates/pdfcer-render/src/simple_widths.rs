//! Advance widths of a simple font (ISO 32000-1 §9.2.4, §9.6.2.2, Tables 111 and 122).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

use crate::font::FallbackKey;
use crate::font::coredata::{self, Std14};
use crate::font::program::FontProgram;

/// Which metrics table answers for codes `/Widths` does not cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Metrics {
    /// The standard-14 AFM table to read, if any.
    pub(crate) face: Option<Std14>,
    /// True when `face` is not the font the file names but the one pdfcer
    /// draws in its place, and the file gave no `/Widths` at all: every
    /// advance is then the substitute's, which the caller discloses.
    pub(crate) inferred: bool,
}

/// Choose the metrics table for a simple font.
///
/// §9.6.2.2 lets only the standard 14 omit `/Widths`, and Table 122 gives
/// `/MissingWidth` a default of 0, so a non-embedded font with any other
/// name and no `/Widths` would advance every glyph by nothing. Such a font
/// takes the AFM metrics of the face drawing it (`slot`), so shapes and
/// advances agree. An embedded program without `/Widths` is left to
/// `/MissingWidth`.
pub(crate) fn metrics_for(
    std14: Option<Std14>,
    embedded: bool,
    has_widths: bool,
    alias: Option<FallbackKey>,
    slot: impl FnOnce() -> FallbackKey,
) -> Metrics {
    if std14.is_some() || embedded {
        return Metrics {
            face: std14,
            inferred: false,
        };
    }
    let face = match alias {
        Some(key) => Some(std14_for_fallback(key)),
        None if has_widths => None,
        None => Some(std14_for_fallback(slot())),
    };
    Metrics {
        face,
        inferred: face.is_some() && !has_widths,
    }
}

/// True when the font dictionary carries a `/Widths` array.
pub(crate) fn has_widths(doc: &DocumentView<'_>, font_dict: &Dict) -> bool {
    doc.resolve(font_dict.get(b"Widths").unwrap_or(&Object::Null))
        .as_array()
        .is_some()
}

/// Build the code → width table (§9.2.4 / Table 111).
///
/// Ladder: `/Widths[code − /FirstChar]` → the AFM table `std14` (keyed by
/// glyph NAME, hence the encoding table and the program's built-in names)
/// → `/MissingWidth` (Table 122 default 0).
pub(crate) fn table(
    doc: &DocumentView<'_>,
    font_dict: &Dict,
    names: &[Option<String>],
    program: &FontProgram<'_>,
    std14: Option<Std14>,
    missing_width: f32,
) -> [f32; 256] {
    let first_char = doc
        .resolve(font_dict.get(b"FirstChar").unwrap_or(&Object::Null))
        .as_int()
        .unwrap_or(0);
    let widths = doc
        .resolve(font_dict.get(b"Widths").unwrap_or(&Object::Null))
        .as_array();

    let mut out = [missing_width; 256];
    for (code, slot) in out.iter_mut().enumerate() {
        if let Some(list) = widths {
            let idx = i64::try_from(code).unwrap_or(i64::MAX) - first_char;
            if let Ok(idx) = usize::try_from(idx)
                && let Some(w) = list
                    .get(idx)
                    .map(|o| doc.resolve(o))
                    .and_then(Object::as_number)
            {
                *slot = w as f32;
                continue;
            }
        }
        if let Some(f) = std14 {
            let code8 = u8::try_from(code).unwrap_or(0);
            let name = names
                .get(code)
                .and_then(Option::as_deref)
                .or_else(|| program.builtin_glyph_name(code8));
            if let Some(w) = name.and_then(|n| coredata::std14_width(f, n)) {
                *slot = f32::from(w);
            }
        }
    }
    out
}

/// The standard-14 face whose AFM metrics stand in for a substitute slot:
/// [`FallbackKey`] names the slot glyphs are drawn from, [`Std14`] the
/// table widths are read from.
const fn std14_for_fallback(key: FallbackKey) -> Std14 {
    match key {
        FallbackKey::Sans => Std14::Helvetica,
        FallbackKey::SansBold => Std14::HelveticaBold,
        FallbackKey::SansItalic => Std14::HelveticaOblique,
        FallbackKey::SansBoldItalic => Std14::HelveticaBoldOblique,
        FallbackKey::Serif => Std14::TimesRoman,
        FallbackKey::SerifBold => Std14::TimesBold,
        FallbackKey::SerifItalic => Std14::TimesItalic,
        FallbackKey::SerifBoldItalic => Std14::TimesBoldItalic,
        FallbackKey::Fixed => Std14::Courier,
        FallbackKey::FixedBold => Std14::CourierBold,
        FallbackKey::FixedItalic => Std14::CourierOblique,
        FallbackKey::FixedBoldItalic => Std14::CourierBoldOblique,
        FallbackKey::Symbol => Std14::Symbol,
        FallbackKey::Dingbats => Std14::ZapfDingbats,
    }
}
