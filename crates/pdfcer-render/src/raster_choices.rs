//! The saved raster choices (`pdfcer_settings::RasterChoiceSettings`) as
//! [`RenderOptions`] fields.

use crate::{
    GlyphRaster, ImageEdges, RenderOptions, SubPixelFill, TextStrokeWidth, UnregisteredGroup,
};
use pdfcer_settings::RasterChoiceSettings;

impl RenderOptions {
    /// Sets [`Self::image_edges`], [`Self::text_stroke_width`],
    /// [`Self::sub_pixel_fill`], [`Self::glyph_raster`] and
    /// [`Self::unregistered_group`] from the saved settings. A choice saved as `default`, or absent from the settings
    /// file, leaves its field as it is, so on `RenderOptions::default()`
    /// the result is the built-in default.
    ///
    /// Every shell calls this on the options of every raster it draws from
    /// a page (screen, rendered and exported images, rasterised print), and
    /// applies its own per-run overrides after it. Vector exports do not
    /// read these fields.
    ///
    /// # Example
    ///
    /// ```
    /// use pdfcer_render::{ImageEdges, RenderOptions, SubPixelFill};
    /// use pdfcer_settings::RasterChoiceSettings;
    ///
    /// let mut saved = RasterChoiceSettings::default();
    /// let unchanged = RenderOptions::default().with_raster_choices(&saved);
    /// assert_eq!(unchanged.sub_pixel_fill, SubPixelFill::default());
    /// saved.set("sub_pixel_fill", "coverage").unwrap();
    /// let options = RenderOptions::default().with_raster_choices(&saved);
    /// assert_eq!(options.sub_pixel_fill, SubPixelFill::Coverage);
    /// assert_eq!(options.image_edges, ImageEdges::default());
    /// ```
    #[must_use]
    pub fn with_raster_choices(mut self, saved: &RasterChoiceSettings) -> Self {
        for (key, value) in saved.iter() {
            if let Some(token) = value {
                self.set_raster_choice(key, token);
            }
        }
        self
    }

    /// Sets the field `key` names to the variant `token` names; `false`
    /// when the pair names none.
    fn set_raster_choice(&mut self, key: &str, token: &str) -> bool {
        match (key, token) {
            ("image_edges", "snapped") => self.image_edges = ImageEdges::Snapped,
            ("image_edges", "antialiased") => self.image_edges = ImageEdges::Antialiased,
            ("text_stroke_width", "true_width") => {
                self.text_stroke_width = TextStrokeWidth::TrueWidth;
            }
            ("text_stroke_width", "one_pixel_floor") => {
                self.text_stroke_width = TextStrokeWidth::OnePixelFloor;
            }
            ("sub_pixel_fill", "touched") => self.sub_pixel_fill = SubPixelFill::Touched,
            ("sub_pixel_fill", "coverage") => self.sub_pixel_fill = SubPixelFill::Coverage,
            ("glyph_raster", "fast") => self.glyph_raster = GlyphRaster::Fast,
            ("glyph_raster", "area") => self.glyph_raster = GlyphRaster::Area,
            ("glyph_raster", "exact") => self.glyph_raster = GlyphRaster::Exact,
            ("unregistered_group", "evaluate") => {
                self.unregistered_group = UnregisteredGroup::Evaluate;
            }
            ("unregistered_group", "ignore") => self.unregistered_group = UnregisteredGroup::Ignore,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use pdfcer_settings::{RASTER_CHOICE_KEYS, raster_choice_values};

    /// The field `key` names, as its variant's name in the settings
    /// spelling (`OnePixelFloor` is `one_pixel_floor`).
    fn field_token(options: &RenderOptions, key: &str) -> String {
        let name = match key {
            "image_edges" => format!("{:?}", options.image_edges),
            "text_stroke_width" => format!("{:?}", options.text_stroke_width),
            "sub_pixel_fill" => format!("{:?}", options.sub_pixel_fill),
            "glyph_raster" => format!("{:?}", options.glyph_raster),
            "unregistered_group" => format!("{:?}", options.unregistered_group),
            other => panic!("{other} is not a raster choice"),
        };
        let mut token = String::new();
        for c in name.chars() {
            if c.is_ascii_uppercase() && !token.is_empty() {
                token.push('_');
            }
            token.push(c.to_ascii_lowercase());
        }
        token
    }

    #[test]
    fn every_saved_token_sets_the_variant_of_the_same_name() {
        for key in RASTER_CHOICE_KEYS {
            for token in raster_choice_values(key).unwrap() {
                let mut saved = RasterChoiceSettings::default();
                saved.set(key, token).unwrap();
                let options = RenderOptions::default().with_raster_choices(&saved);
                assert_eq!(field_token(&options, key), *token, "{key}");
            }
        }
    }

    #[test]
    fn every_default_variant_has_a_token() {
        let defaults = RenderOptions::default();
        for key in RASTER_CHOICE_KEYS {
            let token = field_token(&defaults, key);
            assert!(
                raster_choice_values(key).unwrap().contains(&token.as_str()),
                "{key}: {token}"
            );
        }
    }

    #[test]
    fn a_saved_default_keeps_what_the_options_already_hold() {
        let saved = RasterChoiceSettings::default();
        let unchanged = RenderOptions::default().with_raster_choices(&saved);
        for key in RASTER_CHOICE_KEYS {
            assert_eq!(
                field_token(&unchanged, key),
                field_token(&RenderOptions::default(), key)
            );
        }
        let exact = RenderOptions::default().with_glyph_raster(GlyphRaster::Exact);
        assert_eq!(
            exact.clone().with_raster_choices(&saved).glyph_raster,
            GlyphRaster::Exact
        );
    }
}
