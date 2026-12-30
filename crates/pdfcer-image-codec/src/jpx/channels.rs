//! Which decoded JPEG 2000 channels are colour, once the image dictionary
//! has had its say.

use hayro_jpeg2000::{ColorSpace, Image};
use pdfcer_model::object::Dict;
use pdfcer_model::view::DocumentView;

use super::{SMaskInData, dict_colorspace_components, interleave, smask_in_data};
use crate::{CodecNotes, ImageCodecError};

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

/// §7.4.9's opacity channel as 8-bit alpha, gated by Table 89's
/// `/SMaskInData`. `plane` is the decoded opacity component's samples and
/// bit depth, when the codestream has one.
pub(super) fn embedded_alpha(
    smask: SMaskInData,
    plane: Option<(&[f32], u8)>,
    pixel_count: usize,
    notes: &mut CodecNotes,
) -> Result<Option<Vec<u8>>, ImageCodecError> {
    Ok(match (smask, plane) {
        (SMaskInData::Opacity, Some((samples, depth))) => {
            let mut alpha = crate::zeroed(pixel_count)?;
            interleave(samples, depth, 0, 1, &mut alpha);
            Some(alpha)
        }
        // Value 2: recognized, counted, and not applied; the colour samples
        // are the preblended ones and are returned as such.
        (SMaskInData::Preblended, _) => {
            notes.jpx_smask_in_data_preblended = true;
            None
        }
        // A nonzero value with no opacity channel to point at is a
        // dictionary that disagrees with its own codestream.
        (SMaskInData::Opacity, None) => {
            notes.geometry_mismatch = true;
            None
        }
        (SMaskInData::Ignore, _) => None,
    })
}
