//! Which decoded JPEG 2000 channels are colour, once the image dictionary
//! has had its say.

use hayro_jpeg2000::{ColorSpace, Image};
use pdfcer_model::object::Dict;
use pdfcer_model::view::DocumentView;

use super::{SMaskInData, dict_colorspace_components, smask_in_data};

/// The colour space, opacity flag and `/SMaskInData` to decode with.
///
/// A bare codestream has no colour box, so the decoder guesses: four
/// channels come back as RGB plus opacity. §7.4.9 makes a present
/// `/ColorSpace` authoritative, so when it names exactly as many
/// components as the decoder found in all, and `/SMaskInData` does not
/// claim an opacity channel, every channel is colour; otherwise a
/// DeviceCMYK image loses its black.
pub(super) fn dict_owned(
    image: &Image<'_>,
    doc: &DocumentView<'_>,
    dict: &Dict,
) -> (ColorSpace, bool, SMaskInData) {
    let smask = smask_in_data(doc, dict);
    let color = image.color_space().clone();
    let has_alpha = image.has_alpha();
    let all = color.num_channels() as usize + usize::from(has_alpha);
    match dict_colorspace_components(doc, dict) {
        Some(n) if has_alpha && n == all && !matches!(smask, SMaskInData::Opacity) => {
            let space = match n {
                1 => ColorSpace::Gray,
                3 => ColorSpace::RGB,
                4 => ColorSpace::CMYK,
                n => ColorSpace::Unknown {
                    num_channels: u8::try_from(n).unwrap_or(u8::MAX),
                },
            };
            (space, false, smask)
        }
        _ => (color, has_alpha, smask),
    }
}

/// The depth to scale a decoded plane from: its own, or 8 when the samples
/// are indices into a PDF `/Indexed` table.
///
/// An index is a table position, not an intensity, so it is delivered as
/// stored and clamped to a byte (ISO 32000-1 8.6.6.3: an index outside
/// `0..=hival` is adjusted to the nearest allowed value); scaling a 4-bit
/// index 15 to 255 reads past a 16-entry table.
pub(super) fn index_depth(depth: u8, indices: bool) -> u8 {
    if indices { 8 } else { depth }
}
