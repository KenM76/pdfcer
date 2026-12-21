//! Total area coverage read from a per-pixel plane ([`TacPlane`]) and
//! reported against a preflight request ([`measure_regions`]).
//!
//! Each pixel carries its summed coverage in tenths of a percent
//! ([`pdfcer_ink::coverage::total_tenths`], ISO 32000-2 §10.8.3, §11.7.4);
//! the plane is produced by compositing a page in ink, which is the
//! renderer's part.

mod regions;

use pdfcer_model::page_tree::Page;
use pdfcer_preflight::{TacFailure, TacMeasurement, TacRequest};

use crate::{SeparationsError, check_plane};

/// A page's coverage, one tenths-of-a-percent value per pixel (4000 is four
/// solid plates), row by row from the top.
#[derive(Debug, Clone, Copy)]
pub struct TacPlane<'a> {
    width: u32,
    height: u32,
    tenths: &'a [u16],
}

impl<'a> TacPlane<'a> {
    /// A plane over `tenths`.
    ///
    /// # Errors
    ///
    /// [`SeparationsError::PlaneSize`] when `tenths` is not exactly
    /// `width * height` long (a truncated plane, or dimensions too large for
    /// the data).
    pub fn new(width: u32, height: u32, tenths: &'a [u16]) -> Result<Self, SeparationsError> {
        check_plane(width, height, 1, tenths.len())?;
        Ok(Self {
            width,
            height,
            tenths,
        })
    }

    /// Pixels across.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Pixels down.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// The highest coverage on the plane, in tenths of a percent.
    #[must_use]
    pub fn max_tenths(&self) -> u16 {
        self.tenths.iter().copied().max().unwrap_or(0)
    }
}

/// `plane` measured against `request`, its over-limit pixels grouped into
/// regions in `page` space. `scale` is the render's scale (device pixels per
/// default user-space unit before `UserUnit`); the report's
/// [`TacMeasurement::ppi`] is the request's.
#[must_use]
pub fn measure_regions(
    plane: &TacPlane<'_>,
    page: &Page,
    scale: f32,
    request: &TacRequest,
) -> TacMeasurement {
    let mut m = regions::measure(plane, page, f64::from(scale) * page.user_unit, request);
    m.ppi = request.ppi;
    m
}

/// The render scale for `request`: its resolution over 72.
///
/// # Errors
///
/// A [`TacFailure`] when the resolution is outside
/// [`TacRequest::MIN_PPI`]..=[`TacRequest::MAX_PPI`] (or not a number).
pub fn request_scale(request: &TacRequest) -> Result<f32, TacFailure> {
    if !(TacRequest::MIN_PPI..=TacRequest::MAX_PPI).contains(&request.ppi) {
        return Err(TacFailure::new(format!(
            "{} ppi is outside {}-{}",
            request.ppi,
            TacRequest::MIN_PPI,
            TacRequest::MAX_PPI
        )));
    }
    #[allow(clippy::cast_possible_truncation)] // ppi is at most 600
    Ok((request.ppi / 72.0) as f32)
}

/// A pixel's coverage as the two bytes a readout raster carries it in: high
/// byte first, saturating at `u16::MAX`.
#[must_use]
pub fn readout_bytes(total_tenths: u32) -> [u8; 2] {
    let [_, _, hi, lo] = total_tenths.min(u32::from(u16::MAX)).to_be_bytes();
    [hi, lo]
}

/// The coverage a readout raster pixel carries in its red (high) and green
/// (low) bytes: the inverse of [`readout_bytes`].
#[must_use]
pub fn readout_tenths(red: u8, green: u8) -> u16 {
    u16::from_be_bytes([red, green])
}

/// What the render approximated or could not draw, as counts. Fill the
/// fields from the render's diagnostics and pass to [`disclose`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderApproximations {
    /// Pixels that reached ink through the sRGB bridge, not an ICC
    /// conversion.
    pub bridged_pixels: u64,
    /// Knockout or non-isolated groups composited approximately.
    pub groups_approximated: u64,
    /// Spot inks folded into process ink past the plane limit.
    pub spots_flattened: u64,
    /// Images the render could not draw.
    pub images_unsupported: usize,
    /// Fonts the render could not draw.
    pub fonts_unsupported: usize,
    /// Content streams that did not resolve.
    pub contents_streams_unresolved: usize,
    /// Operators the render did not know.
    pub unknown_ops: usize,
}

/// The render's approximations as caveats on `m`, and what it could not draw
/// as not measured.
pub fn disclose(d: &RenderApproximations, m: &mut TacMeasurement) {
    if d.bridged_pixels > 0 {
        m.caveats.push(format!(
            "{} pixels (images and other content decoded to sRGB) reached ink through the \
             renderer's sRGB bridge, not an ICC conversion",
            d.bridged_pixels
        ));
    }
    if d.groups_approximated > 0 {
        m.caveats.push(format!(
            "{} knockout or non-isolated transparency groups were composited approximately",
            d.groups_approximated
        ));
    }
    if d.spots_flattened > 0 {
        m.not_measured.push(format!(
            "{} spot inks past the renderer's {}-plane limit were folded into process ink, so \
             their own coverage was not counted",
            d.spots_flattened,
            pdfcer_ink::MAX_SPOTS
        ));
    }
    let undrawn = [
        (d.images_unsupported, "images"),
        (d.fonts_unsupported, "fonts"),
        (d.contents_streams_unresolved, "content streams"),
        (d.unknown_ops, "unknown operators"),
    ];
    let undrawn: Vec<String> = undrawn
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    if !undrawn.is_empty() {
        m.not_measured.push(format!(
            "content the renderer could not draw ({}) painted no ink and was not counted",
            undrawn.join(", ")
        ));
    }
}
