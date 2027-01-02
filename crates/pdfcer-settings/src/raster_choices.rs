//! The raster-choice settings: one key per rendering policy of
//! `pdfcer_render::RenderOptions` that changes how a page looks.
//!
//! This crate does not depend on the renderer, so it carries the key names
//! and the value tokens; `pdfcer_render::RenderOptions::with_raster_choices`
//! turns them into the renderer's enums, for every shell. The renderer's
//! tests pin that every token here names one of its variants.

use super::SettingNote;
use std::fmt::Write as _;

/// The raster-choice keys, in file order. Each is also the name of the
/// `pdfcer_render::RenderOptions` field it sets and, with `_` spelled `-`,
/// a CLI flag (`sub_pixel_fill` is `--sub-pixel-fill`).
pub const RASTER_CHOICE_KEYS: [&str; 5] = [
    "image_edges",
    "text_stroke_width",
    "sub_pixel_fill",
    "glyph_raster",
    "unregistered_group",
];

/// The values each key accepts besides `default`, in [`RASTER_CHOICE_KEYS`]
/// order.
const VALUES: [&[&str]; 5] = [
    &["snapped", "antialiased"],
    &["true_width", "one_pixel_floor"],
    &["touched", "coverage"],
    &["fast", "area", "exact"],
    &["evaluate", "ignore"],
];

/// What each key chooses and what each value does, written into the
/// settings file.
const MEANINGS: [&str; 5] = [
    "# How the edges of an image that is not rotated or skewed are drawn.\n\
     #   snapped = each edge moves to the nearest pixel boundary\n\
     #   antialiased = each edge pixel is shaded by how much the image covers\n",
    "# How an outline drawn round text is shown when thinner than one pixel.\n\
     #   true_width = as thin as the file says\n\
     #   one_pixel_floor = at least one pixel wide\n",
    "# How a filled shape smaller than one pixel is drawn.\n\
     #   touched = every pixel it touches is painted fully\n\
     #   coverage = each pixel is shaded by how much the shape covers\n",
    "# How the shapes of characters are turned into pixels.\n\
     #   fast = each distinct character is drawn once, then stamped\n\
     #   area = stamped as under fast, drawn by the exact-area rasteriser\n\
     #   exact = every character is filled at its exact position\n",
    "# Whether content tagged with a layer the file does not list is on a layer.\n\
     #   evaluate = yes: it hides when that layer is off (PDF 1.7)\n\
     #   ignore = no: it always shows (PDF 2.0)\n",
];

/// The values `key` accepts besides `default`, or `None` when `key` is not
/// a raster choice.
///
/// ```
/// # use pdfcer_settings::raster_choice_values;
/// assert_eq!(raster_choice_values("sub_pixel_fill"), Some(&["touched", "coverage"][..]));
/// assert_eq!(raster_choice_values("theme"), None);
/// ```
#[must_use]
pub fn raster_choice_values(key: &str) -> Option<&'static [&'static str]> {
    entry(key).map(|(_, accepted)| accepted)
}

/// `key`'s own spelling and the values it accepts.
fn entry(key: &str) -> Option<(&'static str, &'static [&'static str])> {
    RASTER_CHOICE_KEYS
        .into_iter()
        .zip(VALUES)
        .find(|(k, _)| *k == key)
}

/// A raster choice pdfcer could not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RasterChoiceError {
    /// The key is not one of [`RASTER_CHOICE_KEYS`].
    #[error("{key:?} is not a raster choice; the choices are {}", RASTER_CHOICE_KEYS.join(", "))]
    UnknownKey {
        /// The key as given.
        key: String,
    },
    /// The key is a raster choice and the value is none it accepts.
    #[error("{key} does not take {value:?}: write default, {}", accepted.join(", "))]
    UnknownValue {
        /// The key.
        key: &'static str,
        /// The value as given, trimmed.
        value: String,
        /// The values the key accepts besides `default`.
        accepted: &'static [&'static str],
    },
}

/// Parse one raster choice for `key`: `Ok(None)` for `default` (the
/// renderer's own default, whatever it is), `Ok(Some(token))` for one of
/// [`raster_choice_values`]. Case is ignored and `-` reads as `_`, so a
/// shell's flag spelling (`one-pixel-floor`) is accepted too.
///
/// # Errors
///
/// [`RasterChoiceError::UnknownKey`] when `key` is not a raster choice,
/// [`RasterChoiceError::UnknownValue`] for any other value.
///
/// ```
/// # use pdfcer_settings::{RasterChoiceError, parse_raster_choice};
/// assert_eq!(parse_raster_choice("image_edges", "antialiased"), Ok(Some("antialiased")));
/// assert_eq!(parse_raster_choice("text_stroke_width", "One-Pixel-Floor"), Ok(Some("one_pixel_floor")));
/// assert_eq!(parse_raster_choice("glyph_raster", "default"), Ok(None));
/// let err = parse_raster_choice("sub_pixel_fill", "dither").unwrap_err();
/// assert_eq!(
///     err.to_string(),
///     "sub_pixel_fill does not take \"dither\": write default, touched, coverage"
/// );
/// assert!(matches!(
///     parse_raster_choice("edges", "snapped"),
///     Err(RasterChoiceError::UnknownKey { .. })
/// ));
/// ```
pub fn parse_raster_choice(
    key: &str,
    value: &str,
) -> Result<Option<&'static str>, RasterChoiceError> {
    let Some((key, accepted)) = entry(key) else {
        return Err(RasterChoiceError::UnknownKey {
            key: key.to_owned(),
        });
    };
    let wanted = value.trim().to_ascii_lowercase().replace('-', "_");
    if wanted == "default" {
        return Ok(None);
    }
    accepted
        .iter()
        .find(|token| **token == wanted)
        .map(|token| Some(*token))
        .ok_or_else(|| RasterChoiceError::UnknownValue {
            key,
            value: value.trim().to_owned(),
            accepted,
        })
}

/// The saved raster choices: one value per [`RASTER_CHOICE_KEYS`] entry.
/// The default is every choice left to the renderer, and a key absent from
/// the settings file is the same.
///
/// # Scope
///
/// These are renderer policy, not a screen preference: a shell applies them
/// to every raster it draws from a page — the canvas, a rendered or
/// exported image, and a rasterised print — so the same file gives the same
/// pixels in each. Vector exports (SVG, PDF, EMF) do not rasterise and are
/// not affected. A raster a shell makes only to measure a page (OCR input,
/// an ink probe) is not an output and may keep the renderer's defaults;
/// `docs/core-api/03-capabilities.md` lists what `pdfcer` does per command.
///
/// ```
/// # use pdfcer_settings::RasterChoiceSettings;
/// let mut saved = RasterChoiceSettings::default();
/// assert!(saved.is_default());
/// saved.set("image_edges", "antialiased").unwrap();
/// assert_eq!(saved.get("image_edges"), Some(Some("antialiased")));
/// assert_eq!(saved.get("glyph_raster"), Some(None));
/// assert!(saved.set("image_edges", "blurry").is_err());
/// saved.set("image_edges", "default").unwrap();
/// assert!(saved.is_default());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct RasterChoiceSettings {
    values: [Option<&'static str>; 5],
}

impl RasterChoiceSettings {
    /// The saved value for `key`: `Some(None)` when it is left to the
    /// renderer, `None` when `key` is not a raster choice.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Option<&'static str>> {
        self.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    /// Set `key` from `value`, as [`parse_raster_choice`] reads it.
    ///
    /// # Errors
    ///
    /// [`parse_raster_choice`]'s, and nothing is changed.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), RasterChoiceError> {
        let parsed = parse_raster_choice(key, value)?;
        for (k, slot) in RASTER_CHOICE_KEYS.iter().zip(self.values.iter_mut()) {
            if *k == key {
                *slot = parsed;
            }
        }
        Ok(())
    }

    /// Every key with its saved value, in [`RASTER_CHOICE_KEYS`] order;
    /// `None` is a choice left to the renderer.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, Option<&'static str>)> + '_ {
        RASTER_CHOICE_KEYS
            .iter()
            .copied()
            .zip(self.values.iter().copied())
    }

    /// Whether every choice is left to the renderer.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.values.iter().all(Option::is_none)
    }

    /// Whether `key` is one of [`RASTER_CHOICE_KEYS`].
    pub(crate) fn owns(key: &str) -> bool {
        RASTER_CHOICE_KEYS.contains(&key)
    }

    /// Apply one of this group's keys from the settings file.
    pub(crate) fn apply(&mut self, key: &str, value: &str, line: usize) -> Option<SettingNote> {
        self.set(key, value).err().map(|_| SettingNote::BadValue {
            key: key.to_owned(),
            value: value.to_owned(),
            line,
            using: "default".to_owned(),
        })
    }

    /// This group's block of the settings file.
    pub(crate) fn write(&self, out: &mut String) {
        out.push_str(
            "# Raster choices: how pdfcer turns a page into pixels, on screen, in\n\
             # rendered and exported images and in a rasterised print alike.\n\
             # Each: default (pdfcer's own choice), or one of the values listed.\n",
        );
        for ((key, value), meaning) in self.iter().zip(MEANINGS) {
            out.push_str(meaning);
            let _ = writeln!(out, "{key} = {}\n", value.unwrap_or("default"));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::Settings;

    fn every_value() -> impl Iterator<Item = (&'static str, &'static str)> {
        RASTER_CHOICE_KEYS
            .into_iter()
            .zip(VALUES)
            .flat_map(|(key, values)| values.iter().map(move |v| (key, *v)))
    }

    #[test]
    fn every_key_and_value_round_trips_through_the_settings_file() {
        for (key, value) in every_value() {
            let mut written = Settings::default();
            written.raster_choices.set(key, value).unwrap();
            let mut notes = Vec::new();
            let read = Settings::parse(&written.write_to_string(), &mut notes);
            assert!(notes.is_empty(), "{key} = {value}: {notes:?}");
            assert_eq!(read.raster_choices.get(key), Some(Some(value)));
            assert_eq!(read, written, "{key} = {value}");
        }
    }

    #[test]
    fn an_absent_key_and_a_written_default_are_both_the_renderer_default() {
        let mut notes = Vec::new();
        let absent = Settings::parse("theme = dark\n", &mut notes);
        assert!(absent.raster_choices.is_default());
        let text = Settings::default().write_to_string();
        for key in RASTER_CHOICE_KEYS {
            assert!(text.contains(&format!("\n{key} = default\n")), "{key}");
        }
        assert!(
            Settings::parse(&text, &mut notes)
                .raster_choices
                .is_default()
        );
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn an_unknown_value_is_noted_by_key_and_line_and_changes_nothing() {
        let mut notes = Vec::new();
        let read = Settings::parse(
            "image_edges = antialiased\nsub_pixel_fill = dither\n",
            &mut notes,
        );
        assert_eq!(
            notes,
            [SettingNote::BadValue {
                key: "sub_pixel_fill".to_owned(),
                value: "dither".to_owned(),
                line: 2,
                using: "default".to_owned(),
            }]
        );
        assert_eq!(read.raster_choices.get("sub_pixel_fill"), Some(None));
        assert_eq!(
            read.raster_choices.get("image_edges"),
            Some(Some("antialiased"))
        );
    }

    #[test]
    fn the_error_names_the_key_and_the_accepted_values() {
        for key in RASTER_CHOICE_KEYS {
            let err = parse_raster_choice(key, "nonsense").unwrap_err();
            let accepted = raster_choice_values(key).unwrap();
            assert_eq!(
                err,
                RasterChoiceError::UnknownValue {
                    key,
                    value: "nonsense".to_owned(),
                    accepted,
                }
            );
            let text = err.to_string();
            assert!(text.starts_with(key), "{text}");
            assert!(accepted.iter().all(|v| text.contains(v)), "{text}");
        }
        let mut saved = RasterChoiceSettings::default();
        assert!(matches!(
            saved.set("edges", "snapped"),
            Err(RasterChoiceError::UnknownKey { .. })
        ));
        assert!(saved.is_default());
    }
}
