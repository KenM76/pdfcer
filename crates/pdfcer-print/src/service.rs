//! The device for a PDF handed to an operating system's print service
//! (Android's today): the operator picks the printer, paper and copies in
//! the service's own dialog after the app hands it a PDF.
//!
//! Not platform-gated. Nothing here talks to the service; it states what a
//! job composed for it is planned against, so `compose::compose` and the
//! imposition planners work where the spooler functions return
//! [`crate::PrintError::Unsupported`].
//!
//! # The two choices, and the defaults
//!
//! - **Printable area: the whole sheet** (`margin_pt` 0). The service owns
//!   the printer and fits the PDF it is given to what that printer can
//!   mark, so a margin added here would be applied twice. A shell that
//!   wants a safety margin on every printer sets
//!   [`ServiceOptions::margin_pt`].
//! - **Raster dpi: 300** ([`DEFAULT_DPI`]). The resolution a sheet that
//!   must be rasterised (colour output, a proof) is drawn at; it is the
//!   common office-printer resolution and keeps a phone-sized job's memory
//!   bounded. [`ServiceOptions::dpi`] changes it.
//! - **The default sheet is Letter**, the same fallback
//!   `compose::parse_sheet_size`'s callers use; the service's own dialog
//!   lets the operator change paper. [`ServiceOptions::default_form`]
//!   changes it.
//!
//! # Example
//!
//! ```
//! use pdfcer_print::{PaperSelection, service};
//!
//! let a4 = service::forms().into_iter().find(|f| f.name == "A4").unwrap();
//! let caps = service::caps(PaperSelection::Form(a4.id))?;
//! assert_eq!(caps.physical_pt, (595.28, 841.89));
//! assert_eq!(caps.printable_pt, caps.physical_pt);
//! assert_eq!(caps.dpi_x, 300);
//! # Ok::<(), service::ServiceError>(())
//! ```

use crate::sheets::{self, STANDARD_SHEETS};
use crate::{PaperForm, PaperSelection, PrinterCaps};

/// The one device a print service offers, as a shell lists it.
pub const PRINTER_NAME: &str = "Print service";

/// The resolution a raster sheet is drawn at by default.
pub const DEFAULT_DPI: u32 = 300;

/// The form [`PaperSelection::DeviceDefault`] resolves to by default:
/// Letter.
pub const DEFAULT_FORM: u16 = 1;

/// Why a sheet could not be planned for the service. Each prints as a
/// plain sentence.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ServiceError {
    /// The form id is not one [`forms`] lists.
    #[error("paper form {0} is not one the print service offers")]
    UnknownForm(u16),
    /// A custom sheet with a zero side.
    #[error("a custom sheet needs a width and a height")]
    EmptySheet,
    /// The margin is negative, not finite, or leaves nothing of the sheet.
    #[error("a {margin_pt} pt margin leaves nothing of a {width_pt} x {height_pt} pt sheet")]
    MarginTooLarge {
        /// The margin asked for, in points.
        margin_pt: f64,
        /// The sheet's width, in points.
        width_pt: f64,
        /// The sheet's height, in points.
        height_pt: f64,
    },
    /// A raster resolution of zero.
    #[error("the raster resolution must be at least 1 dpi")]
    ZeroDpi,
}

/// The standard sheets the service is offered: Letter, Legal, Tabloid,
/// ANSI C–E, ISO A0–A6 and B0–B6, ARCH A–E1, portrait, in points.
///
/// A form's `id` is Windows' `DMPAPER_*` value where Windows defines that
/// exact sheet (Letter 1, A4 9, ...), so a preset saved on one platform
/// names the same sheet on the other; the rest are 0x8000 and up. Ids are
/// stable across releases.
#[must_use]
pub fn forms() -> Vec<PaperForm> {
    STANDARD_SHEETS
        .iter()
        .map(|s| PaperForm {
            id: s.id,
            name: s.name.to_owned(),
            size_pt: s.size_pt(),
        })
        .collect()
}

/// The service's capabilities for `paper`, with the default options: the
/// whole sheet printable, 300 dpi, Letter for
/// [`PaperSelection::DeviceDefault`]. See [`ServiceOptions::caps`].
///
/// # Errors
///
/// As [`ServiceOptions::caps`].
pub fn caps(paper: PaperSelection) -> Result<PrinterCaps, ServiceError> {
    ServiceOptions::default().caps(paper)
}

/// The choices the module docs describe, each with its default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServiceOptions {
    /// Blank margin on every edge, in points. Default 0: the service fits
    /// the sheet to its printer.
    pub margin_pt: f64,
    /// The raster resolution, both axes. Default [`DEFAULT_DPI`].
    pub dpi: u32,
    /// The form [`PaperSelection::DeviceDefault`] means. Default
    /// [`DEFAULT_FORM`].
    pub default_form: u16,
}

impl Default for ServiceOptions {
    fn default() -> Self {
        Self {
            margin_pt: 0.0,
            dpi: DEFAULT_DPI,
            default_form: DEFAULT_FORM,
        }
    }
}

impl ServiceOptions {
    /// The service's capabilities for `paper`: the sheet as chosen
    /// (portrait for a listed form, as given for a custom one), the
    /// printable area inset by [`Self::margin_pt`] and the raster dpi.
    /// Plan with [`crate::DeviceGeometry::from_caps`] or
    /// `compose::Paper::portrait`, exactly as for a spooler's printer.
    ///
    /// # Errors
    ///
    /// [`ServiceError::UnknownForm`] for an id [`forms`] does not list
    /// (including a bad [`Self::default_form`]), [`ServiceError::EmptySheet`]
    /// for a custom sheet with a zero side, [`ServiceError::MarginTooLarge`]
    /// and [`ServiceError::ZeroDpi`].
    pub fn caps(&self, paper: PaperSelection) -> Result<PrinterCaps, ServiceError> {
        let sheet = match paper {
            PaperSelection::DeviceDefault => form_size(self.default_form)?,
            PaperSelection::Form(id) => form_size(id)?,
            PaperSelection::Custom { .. } => paper
                .size_pt()
                .filter(|&(w, h)| w > 0.0 && h > 0.0)
                .ok_or(ServiceError::EmptySheet)?,
        };
        if self.dpi == 0 {
            return Err(ServiceError::ZeroDpi);
        }
        let m = self.margin_pt;
        let printable = (sheet.0 - 2.0 * m, sheet.1 - 2.0 * m);
        if !(m.is_finite() && m >= 0.0 && printable.0 > 0.0 && printable.1 > 0.0) {
            return Err(ServiceError::MarginTooLarge {
                margin_pt: m,
                width_pt: sheet.0,
                height_pt: sheet.1,
            });
        }
        Ok(PrinterCaps {
            dpi_x: self.dpi,
            dpi_y: self.dpi,
            physical_pt: sheet,
            printable_pt: printable,
            offset_pt: (m, m),
        })
    }
}

fn form_size(id: u16) -> Result<(f64, f64), ServiceError> {
    sheets::by_id(id)
        .map(sheets::StandardSheet::size_pt)
        .ok_or(ServiceError::UnknownForm(id))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    #[test]
    fn every_listed_form_plans_as_the_whole_sheet() {
        for form in forms() {
            let caps = caps(PaperSelection::Form(form.id)).unwrap();
            assert_eq!(caps.physical_pt, form.size_pt, "{}", form.name);
            assert_eq!(caps.printable_pt, form.size_pt);
            assert_eq!(caps.offset_pt, (0.0, 0.0));
            assert_eq!((caps.dpi_x, caps.dpi_y), (DEFAULT_DPI, DEFAULT_DPI));
        }
    }

    #[test]
    fn the_default_sheet_is_letter_unless_chosen() {
        let caps = caps(PaperSelection::DeviceDefault).unwrap();
        assert_eq!(caps.physical_pt, (612.0, 792.0));
        let a4 = ServiceOptions {
            default_form: 9,
            ..ServiceOptions::default()
        };
        let caps = a4.caps(PaperSelection::DeviceDefault).unwrap();
        assert_eq!(caps.physical_pt, (595.28, 841.89));
    }

    #[test]
    fn a_margin_and_dpi_are_options() {
        let opts = ServiceOptions {
            margin_pt: 18.0,
            dpi: 600,
            ..ServiceOptions::default()
        };
        let caps = opts.caps(PaperSelection::Form(1)).unwrap();
        assert_eq!(caps.printable_pt, (576.0, 756.0));
        assert_eq!(caps.offset_pt, (18.0, 18.0));
        assert_eq!(caps.dpi_x, 600);
    }

    #[test]
    fn a_custom_sheet_keeps_its_size_and_orientation() {
        let paper = PaperSelection::custom_from_points((1000.0, 500.0)).unwrap();
        let caps = caps(paper).unwrap();
        assert_eq!(Some(caps.physical_pt), paper.size_pt());
    }

    #[test]
    fn refusals_name_the_cause() {
        assert_eq!(
            caps(PaperSelection::Form(7)),
            Err(ServiceError::UnknownForm(7))
        );
        let empty = PaperSelection::Custom {
            width_tenths_mm: 0,
            height_tenths_mm: 100,
        };
        assert_eq!(caps(empty), Err(ServiceError::EmptySheet));
        let zero = ServiceOptions {
            dpi: 0,
            ..ServiceOptions::default()
        };
        assert_eq!(
            zero.caps(PaperSelection::Form(1)),
            Err(ServiceError::ZeroDpi)
        );
        for margin_pt in [-1.0, 306.0, f64::NAN] {
            let opts = ServiceOptions {
                margin_pt,
                ..ServiceOptions::default()
            };
            assert!(matches!(
                opts.caps(PaperSelection::Form(1)),
                Err(ServiceError::MarginTooLarge { .. })
            ));
        }
    }
}
