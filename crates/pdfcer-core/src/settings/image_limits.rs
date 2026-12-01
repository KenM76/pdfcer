//! Spellings for the two image-decode limit settings (decision 227):
//! [`super::Settings::max_image_memory`] and
//! [`super::Settings::max_image_pixels`].

use super::{ByteSizeError, parse_byte_size};

/// Parse an image memory budget: `auto` (or `default`) is `None`, meaning
/// half the machine's physical memory; anything else is a byte size in the
/// spellings [`parse_byte_size`] accepts (`8gib`, `512mb`, `1073741824`).
///
/// Public so a shell's `--max-image-memory` flag accepts exactly the
/// spellings the settings file does.
///
/// # Errors
///
/// [`ByteSizeError`] for anything [`parse_byte_size`] rejects.
///
/// ```
/// # use pdfcer_core::settings::parse_image_memory;
/// assert_eq!(parse_image_memory("auto"), Ok(None));
/// assert_eq!(parse_image_memory("2gib"), Ok(Some(2 << 30)));
/// assert!(parse_image_memory("lots").is_err());
/// ```
pub fn parse_image_memory(value: &str) -> Result<Option<u64>, ByteSizeError> {
    if value.trim().eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    Ok(parse_byte_size(value)?.map(|b| u64::try_from(b).unwrap_or(u64::MAX)))
}

/// [`parse_image_memory`]'s inverse: `auto` for `None`, otherwise the
/// friendliest exact byte size.
#[must_use]
pub fn format_image_memory(bytes: Option<u64>) -> String {
    match bytes {
        None => "auto".to_owned(),
        Some(b) => super::format_byte_size(usize::try_from(b).ok()),
    }
}

/// A pixel cap pdfcer could not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{value:?} is not a pixel count: write a whole number such as `100000000`, or `off`")]
#[non_exhaustive]
pub struct PixelCapError {
    /// The text as the operator wrote it, trimmed.
    pub value: String,
}

/// Parse an operator pixel cap: `off` (or `default`) is `None`, no cap;
/// anything else is a whole number of pixels, with optional `_` or `,`
/// digit separators.
///
/// # Errors
///
/// [`PixelCapError`] for anything else.
///
/// ```
/// # use pdfcer_core::settings::parse_pixel_cap;
/// assert_eq!(parse_pixel_cap("off"), Ok(None));
/// assert_eq!(parse_pixel_cap("100_000_000"), Ok(Some(100_000_000)));
/// assert!(parse_pixel_cap("-5").is_err());
/// ```
pub fn parse_pixel_cap(value: &str) -> Result<Option<u64>, PixelCapError> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("default") {
        return Ok(None);
    }
    let digits: String = v.chars().filter(|c| !matches!(c, '_' | ',')).collect();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(PixelCapError {
            value: v.to_owned(),
        });
    }
    digits.parse().map(Some).map_err(|_| PixelCapError {
        value: v.to_owned(),
    })
}

/// [`parse_pixel_cap`]'s inverse.
#[must_use]
pub fn format_pixel_cap(pixels: Option<u64>) -> String {
    pixels.map_or_else(|| "off".to_owned(), |p| p.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn image_memory_spellings_round_trip() {
        for value in [
            None,
            Some(0),
            Some(1 << 30),
            Some(3 * (1 << 20)),
            Some(12_345),
        ] {
            let text = format_image_memory(value);
            assert_eq!(parse_image_memory(&text), Ok(value), "{text}");
        }
        assert_eq!(parse_image_memory("default"), Ok(None));
    }

    #[test]
    fn pixel_cap_spellings_round_trip_and_reject_junk() {
        for value in [None, Some(0), Some(1), Some(250_000_000)] {
            let text = format_pixel_cap(value);
            assert_eq!(parse_pixel_cap(&text), Ok(value), "{text}");
        }
        assert_eq!(parse_pixel_cap("1,000"), Ok(Some(1000)));
        for junk in ["", "-1", "1.5", "lots", "99999999999999999999999"] {
            assert!(parse_pixel_cap(junk).is_err(), "{junk:?}");
        }
    }
}
