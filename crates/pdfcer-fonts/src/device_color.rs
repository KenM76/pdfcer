//! The device colour value type as a variable-text colour.

use crate::vartext::TextColor;

impl From<pdfcer_model::device_color::Color> for TextColor {
    fn from(c: pdfcer_model::device_color::Color) -> Self {
        use pdfcer_model::device_color::Color;
        match c {
            Color::Gray(g) => Self::Gray(g),
            Color::Rgb(r, g, b) => Self::Rgb(r, g, b),
            Color::Cmyk(cy, m, y, k) => Self::Cmyk(cy, m, y, k),
        }
    }
}
