//! Imposing pages into a PDF without printing: the sheet a job is composed
//! on, and which annotations reach it. `pdfcer impose` and the shells'
//! vector-sheet print route share these, so the file written and the sheets
//! printed are composed the same way.

use pdfcer_core::annot::{Annotation, page_annotations};
use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::page_tree::PageTreeError;

use super::{ComposeError, Composed, Paper, Request, Shape, compose};
use crate::{Orientation, ScaleMode};

/// US Letter, the sheet when there is no page to take one from.
const LETTER_PT: (f64, f64) = (612.0, 792.0);

/// A sheet size that could not be used. Each prints as a plain sentence.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum SheetError {
    /// Neither a known paper name nor `WIDTHxHEIGHT`. Holds the input.
    #[error("{0:?} is not a paper name or WIDTHxHEIGHT")]
    Unrecognised(String),
    /// `WIDTHxHEIGHT` with a side that is not a positive finite number.
    #[error("{0:?}: width and height must be positive numbers of points")]
    NotPositive(String),
    /// The margin is negative or leaves no printable area.
    #[error("a {margin_pt} pt margin leaves nothing of a {width_pt} x {height_pt} pt sheet")]
    MarginTooLarge {
        /// The margin asked for, in points.
        margin_pt: f64,
        /// The sheet's width, in points.
        width_pt: f64,
        /// The sheet's height, in points.
        height_pt: f64,
    },
}

/// A portrait sheet size in points from a paper name (`letter`, `legal`,
/// `tabloid`, `a3`, `a4`, `a5`, any case) or `WIDTHxHEIGHT` points.
///
/// # Errors
///
/// [`SheetError::Unrecognised`] or [`SheetError::NotPositive`].
///
/// # Examples
///
/// ```
/// use pdfcer_print::compose::parse_sheet_size;
///
/// assert_eq!(parse_sheet_size("A4")?, (595.28, 841.89));
/// assert_eq!(parse_sheet_size("300x400")?, (300.0, 400.0));
/// # Ok::<(), pdfcer_print::compose::SheetError>(())
/// ```
pub fn parse_sheet_size(s: &str) -> Result<(f64, f64), SheetError> {
    let named = match s.to_ascii_lowercase().as_str() {
        "letter" => Some(LETTER_PT),
        "legal" => Some((612.0, 1008.0)),
        "tabloid" => Some((792.0, 1224.0)),
        "a3" => Some((841.89, 1190.55)),
        "a4" => Some((595.28, 841.89)),
        "a5" => Some((419.53, 595.28)),
        _ => None,
    };
    if let Some(size) = named {
        return Ok(size);
    }
    let (w, h) = s
        .split_once(['x', 'X'])
        .ok_or_else(|| SheetError::Unrecognised(s.to_owned()))?;
    let num = |v: &str| {
        v.trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    match (num(w), num(h)) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err(SheetError::NotPositive(s.to_owned())),
    }
}

impl Paper {
    /// A `sheet` (width, height points) with `margin_pt` blank on every
    /// edge: the printable area is the sheet inset by the margin.
    ///
    /// # Errors
    ///
    /// [`SheetError::MarginTooLarge`] when the margin is negative or leaves
    /// no printable area.
    pub fn with_margin(sheet: (f64, f64), margin_pt: f64) -> Result<Self, SheetError> {
        let printable = (sheet.0 - 2.0 * margin_pt, sheet.1 - 2.0 * margin_pt);
        if !(margin_pt >= 0.0 && printable.0 > 0.0 && printable.1 > 0.0) {
            return Err(SheetError::MarginTooLarge {
                margin_pt,
                width_pt: sheet.0,
                height_pt: sheet.1,
            });
        }
        Ok(Self::portrait(sheet, printable, (margin_pt, margin_pt)))
    }
}

/// Delete from `session` every annotation `unprinted` selects, so composing
/// burns only the rest. Widgets and pop-ups are never offered: a widget is a
/// field and a pop-up goes with its parent. The session is never saved, so
/// the source file is untouched.
///
/// # Errors
///
/// The engine's, from reading the pages or deleting an annotation.
pub fn drop_annotations(
    session: &mut EditSession,
    mut unprinted: impl FnMut(&Annotation) -> bool,
) -> Result<(), EditError> {
    let pages = session.pages()?;
    let mut ids = Vec::new();
    for page in &pages {
        for a in page_annotations(&session.graph(), page.id) {
            if a.is_widget() || a.subtype == b"Popup" || !unprinted(&a) {
                continue;
            }
            ids.extend(a.id);
        }
    }
    for id in ids {
        session.annotations_mut().delete_annotation(id)?;
    }
    Ok(())
}

/// What [`impose`] composes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imposition<'a> {
    /// The sheet, portrait points; `None` takes the first imposed page's
    /// crop box (Letter when there is none).
    pub sheet: Option<(f64, f64)>,
    /// Blank margin on every edge, in points.
    pub margin_pt: f64,
    /// N-up, booklet or poster.
    pub shape: Shape,
    /// Sheet orientation.
    pub orientation: Orientation,
    /// The file name, for poster tile labels.
    pub label: &'a str,
}

/// Why [`impose`] failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ImposeError {
    /// The sheet and margin leave no printable area.
    #[error(transparent)]
    Sheet(#[from] SheetError),
    /// The document's pages could not be read.
    #[error(transparent)]
    Pages(#[from] PageTreeError),
    /// Composing the sheets was refused.
    #[error(transparent)]
    Compose(#[from] ComposeError),
}

/// Compose `order` (0-based pages) of `session` onto sheets, scaled to fit,
/// and return the PDF with the paper it was composed for.
///
/// # Errors
///
/// [`ImposeError`]: a sheet with no printable area, unreadable pages, or a
/// layout [`compose`] refuses.
pub fn impose(
    session: &mut EditSession,
    order: &[usize],
    imposition: &Imposition<'_>,
) -> Result<(Composed, Paper), ImposeError> {
    let sheet = match imposition.sheet {
        Some(s) => s,
        None => {
            let pages = session.pages()?;
            let first = order.first().and_then(|&i| pages.get(i));
            first.map_or(LETTER_PT, |p| (p.crop_box.width(), p.crop_box.height()))
        }
    };
    let paper = Paper::with_margin(sheet, imposition.margin_pt)?;
    let request = Request {
        paper,
        shape: imposition.shape,
        mode: ScaleMode::Fit,
        orientation: imposition.orientation,
        label: imposition.label,
    };
    Ok((compose(session, order, &request)?, paper))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn sheets_parse_by_name_and_by_size() {
        assert_eq!(parse_sheet_size("Letter"), Ok((612.0, 792.0)));
        assert_eq!(parse_sheet_size("300x400"), Ok((300.0, 400.0)));
        assert!(parse_sheet_size("0x400").is_err());
        assert!(parse_sheet_size("folio").is_err());
    }

    #[test]
    fn a_margin_insets_the_printable_area() {
        let p = Paper::with_margin((612.0, 792.0), 18.0).expect("fits");
        assert_eq!(p.printable_pt, (576.0, 756.0));
        assert_eq!(p.offset_pt, (18.0, 18.0));
        assert!(Paper::with_margin((100.0, 100.0), 50.0).is_err());
    }
}
