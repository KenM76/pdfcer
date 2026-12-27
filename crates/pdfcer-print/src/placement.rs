//! Fitting a page onto a sheet's printable area.

/// How a page is sized onto the sheet.
///
/// The four modes Acrobat Reader offers, and they are genuinely four:
/// **Fit and ShrinkOversized are not the same operation**
/// (`Acrobat_Features/printing__scaling_modes.md`). Fit scales in both
/// directions — a small page is ENLARGED to fill the sheet.
/// ShrinkOversized only ever reduces. Treating them as one, which is the
/// natural simplification, silently blows a business card up to A4.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaleMode {
    /// Scale to fill the printable area, up or down, preserving aspect.
    /// Reader's default.
    Fit,
    /// 1 PDF point = 1/72 inch on paper, whatever that costs.
    ActualSize,
    /// Like [`Self::ActualSize`], except a page too large for the sheet
    /// is reduced to fit. Never enlarges.
    ShrinkOversized,
    /// An explicit multiplier, where `1.0` is actual size. Reader accepts
    /// a free-form 1–1000%, not a set of presets.
    Custom(f64),
}

/// Where and how big a page lands on the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Multiplier from PDF points to paper points.
    pub scale: f64,
    /// Offset within the printable area, in paper points, to centre the
    /// page.
    pub offset_x_pt: f64,
    /// Vertical offset, same units.
    pub offset_y_pt: f64,
    /// **The scaled page does not fit and will lose content off the
    /// edges.**
    ///
    /// Acrobat's documented behaviour here is to clip SILENTLY — a page
    /// wider than the paper simply loses its margins with no warning
    /// (`printing__scaling_modes.md`, recorded as a still-open Acrobat
    /// weakness). pdfcer reports it instead, which is the operator's
    /// standing ruling applied: parity is a floor, and losing content
    /// without saying so is not a behaviour worth matching.
    pub clipped: bool,
}

/// Compute where a page lands on a sheet.
///
/// All inputs and outputs are in **points** (1/72 inch), including the
/// paper measurements — the caller converts from device pixels using the
/// printer's own DPI, so this function never sees a device unit and
/// therefore cannot be wrong about one.
///
/// `printable` is the PRINTABLE area, not the physical sheet. Every
/// printer has an unprintable margin it cannot reach, and fitting to the
/// physical size instead produces a page whose edges are cropped by the
/// hardware — which looks exactly like a pdfcer bug and is not one.
#[must_use]
pub fn place_page(page: (f64, f64), printable: (f64, f64), mode: ScaleMode) -> Placement {
    let (pw, ph) = page;
    let (aw, ah) = printable;
    // A degenerate page or sheet has no meaningful placement. Returning
    // scale 1.0 rather than dividing by zero: the caller gets something
    // renderable, and `clipped` tells the truth about it.
    if pw <= 0.0 || ph <= 0.0 || aw <= 0.0 || ah <= 0.0 {
        return Placement {
            scale: 1.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
            clipped: true,
        };
    }

    let fit = (aw / pw).min(ah / ph);
    let scale = match mode {
        ScaleMode::Fit => fit,
        ScaleMode::ActualSize => 1.0,
        // `min(1.0)` is the whole difference from Fit, and the reason
        // both modes exist.
        ScaleMode::ShrinkOversized => fit.min(1.0),
        // A non-finite or non-positive multiplier is a caller error that
        // must not become a non-finite scale downstream; fall back to
        // actual size rather than propagate a NaN into device
        // coordinates, where it would silently produce nothing on paper.
        ScaleMode::Custom(m) if m.is_finite() && m > 0.0 => m,
        ScaleMode::Custom(_) => 1.0,
    };

    let w = pw * scale;
    let h = ph * scale;
    // A hair of tolerance: floating-point `fit` can land a whisker over
    // the boundary and report a clip nobody could see on paper.
    const EPS: f64 = 0.5;
    Placement {
        scale,
        // Centred. Clamped at zero so an oversized page starts at the
        // edge of the printable area rather than at a negative offset,
        // which would push MORE of it off the sheet than necessary.
        offset_x_pt: ((aw - w) / 2.0).max(0.0),
        offset_y_pt: ((ah - h) / 2.0).max(0.0),
        clipped: w > aw + EPS || h > ah + EPS,
    }
}
