//! Printer capabilities: printable area, resolution and margins.

use super::*;

/// Decode a NUL-terminated wide string the spooler owns.
///
/// # Safety
///
/// `p` must be either null or a pointer to a NUL-terminated UTF-16 string
/// that remains valid for the duration of the call.
#[cfg(windows)]
pub(crate) unsafe fn pwstr_to_string(p: windows::core::PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: the caller guarantees NUL-termination and validity.
    unsafe { p.to_string() }.unwrap_or_default()
}

/// Decode a UTF-16 buffer that may carry a trailing NUL.
#[cfg(windows)]
pub(crate) fn utf16_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(buf.get(..end).unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Printer capabilities — Windows, read-only, starts no job
// ---------------------------------------------------------------------------

/// What a printer can physically do with a sheet.
///
/// Every measurement is in **points** (1/72 inch), converted from the
/// device's own pixels here so nothing downstream has to know the DPI.
/// That conversion is the one place a printing bug hides most easily:
/// mixing device pixels and points silently produces output that is right
/// on one printer and wrong on the next.
/// Not `cfg(windows)`, for the same reason as [`Printer`]: it is `u32` and
/// `f64` pairs, and `DeviceGeometry::from_caps` — which is pure geometry and
/// deliberately un-gated so it tests on every platform — takes one by
/// reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrinterCaps {
    /// Horizontal resolution in dots per inch.
    pub dpi_x: u32,
    /// Vertical resolution.
    pub dpi_y: u32,
    /// The full sheet, in points.
    pub physical_pt: (f64, f64),
    /// The area the hardware can actually mark, in points.
    ///
    /// Never larger than [`Self::physical_pt`]; equal only for a device
    /// that fits the sheet itself ([`crate::service`]). Fitting a page to the
    /// PHYSICAL size instead of this one produces a page whose edges the
    /// hardware crops — which looks exactly like a pdfcer bug and is not
    /// one.
    pub printable_pt: (f64, f64),
    /// Where the printable area begins relative to the sheet corner, in
    /// points. Needed because GDI's drawing origin is the printable
    /// corner, not the paper corner.
    pub offset_pt: (f64, f64),
}

/// Query a printer's capabilities.
///
/// Opens an information device context, reads it, and closes it. **It
/// starts no print job** — `CreateDC` on a printer is a read of the
/// driver's configuration, not a spool operation, so this is safe to run
/// on a machine somebody is using.
///
/// # Errors
///
/// [`PrintError::OpenDevice`] when the printer name does not resolve.
/// The most common cause is a typo, so the error names the string that
/// failed rather than reporting a generic failure.
#[cfg(windows)]
pub fn printer_caps(name: &str) -> Result<PrinterCaps, PrintError> {
    printer_caps_for(name, None, PaperSelection::DeviceDefault)
}

/// A printer's capabilities **for the sheet a specific job will use**.
///
/// # Why selecting paper without this would be a new instance of an
/// # old bug
///
/// [`printer_caps`] opens an information device context with the
/// device's DEFAULT `DEVMODE` and reports the geometry of whatever sheet
/// that names. Every placement pdfcer computes — [`place_page`],
/// [`plan_job`], every `imposition` layout, the GUI preview — is
/// computed against that geometry.
///
/// So a job that asks for A3 while the device's default is Letter would,
/// without this function, be PLANNED for Letter and PRINTED on A3: the
/// two halves describing different sheets, with no clip reported and
/// nothing to explain it. That is exactly the defect
/// [`DeviceGeometry::for_orientation`] exists to make unrepresentable,
/// in a new dimension — it is written out in full there, and the same
/// reasoning applies here without restating it.
///
/// A caller that changes the sheet must therefore read its geometry
/// through this function and plan against THAT. `config` covers the same
/// hazard for a configuration an operator edited in the driver's own
/// dialog, where the sheet may have been changed by hand.
///
/// # What is deliberately NOT applied
///
/// Orientation. This reports the sheet as the driver holds it, un-turned,
/// because [`DeviceGeometry::from_caps`] is the one place rotation is
/// written and a second rotation here would eventually disagree with it.
///
/// # Errors
///
/// The same as [`printer_caps`], plus [`PrintError::Configuration`] when
/// `config` belongs to a different device.
#[cfg(windows)]
pub fn printer_caps_for(
    name: &str,
    config: Option<&PrinterConfiguration>,
    paper: PaperSelection,
) -> Result<PrinterCaps, PrintError> {
    use windows::Win32::Graphics::Gdi::{
        CreateDCW, DEVMODEW, DeleteDC, GetDeviceCaps, HORZRES, LOGPIXELSX, LOGPIXELSY,
        PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, VERTRES,
    };
    use windows::core::HSTRING;

    let configured = configured_for(name, config, paper)?;
    // The buffer must outlive `CreateDC`; a pointer into a dropped
    // temporary is a dangling one.
    let words = configured
        .as_ref()
        .map(PrinterConfiguration::to_aligned_words);

    let wide = HSTRING::from(name);
    // SAFETY: `wide` outlives the call, as does `words` when present. A
    // null return is the documented failure signal, checked immediately
    // below.
    let hdc = unsafe {
        CreateDCW(
            None,
            &wide,
            None,
            words.as_ref().map(|w| w.as_ptr().cast::<DEVMODEW>()),
        )
    };
    if hdc.is_invalid() {
        return Err(PrintError::OpenDevice(name.to_owned()));
    }

    // SAFETY: `hdc` is a valid DC until `DeleteDC` below.
    let caps = unsafe {
        let dpi_x = GetDeviceCaps(Some(hdc), LOGPIXELSX);
        let dpi_y = GetDeviceCaps(Some(hdc), LOGPIXELSY);
        // Guard the divisors before any conversion. A driver reporting
        // zero DPI is malformed, and dividing by it would produce
        // infinities that reach the placement math and turn into a blank
        // page nobody can explain.
        if dpi_x <= 0 || dpi_y <= 0 {
            let _ = DeleteDC(hdc);
            return Err(PrintError::NoResolution(name.to_owned()));
        }
        let px_to_pt_x = |px: i32| f64::from(px) * 72.0 / f64::from(dpi_x);
        let px_to_pt_y = |px: i32| f64::from(px) * 72.0 / f64::from(dpi_y);
        let c = PrinterCaps {
            dpi_x: dpi_x.unsigned_abs(),
            dpi_y: dpi_y.unsigned_abs(),
            physical_pt: (
                px_to_pt_x(GetDeviceCaps(Some(hdc), PHYSICALWIDTH)),
                px_to_pt_y(GetDeviceCaps(Some(hdc), PHYSICALHEIGHT)),
            ),
            printable_pt: (
                px_to_pt_x(GetDeviceCaps(Some(hdc), HORZRES)),
                px_to_pt_y(GetDeviceCaps(Some(hdc), VERTRES)),
            ),
            offset_pt: (
                px_to_pt_x(GetDeviceCaps(Some(hdc), PHYSICALOFFSETX)),
                px_to_pt_y(GetDeviceCaps(Some(hdc), PHYSICALOFFSETY)),
            ),
        };
        let _ = DeleteDC(hdc);
        c
    };
    Ok(caps)
}

/// The configuration `printer_caps_for` opens the device with: `None` when
/// nothing changes the sheet.
#[cfg(windows)]
fn configured_for(
    name: &str,
    config: Option<&PrinterConfiguration>,
    paper: PaperSelection,
) -> Result<Option<PrinterConfiguration>, PrintError> {
    // Nothing changes the sheet, so nothing needs a `DEVMODE` — the
    // cheap path, and the one every existing caller takes.
    Ok(
        if config.is_none() && paper == PaperSelection::DeviceDefault {
            None
        } else {
            let mut base = match config {
                Some(config) => {
                    config.ensure_device(name)?;
                    config.clone()
                }
                None => printer_configuration(name)?,
            };
            base.apply_paper(paper);
            Some(base)
        },
    )
}

// ---------------------------------------------------------------------------
// Page placement — pure geometry, no platform dependency
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
/// Non-Windows stub. Printing is a Windows capability in this release.
///
/// # Errors
///
/// Always [`PrintError::Unsupported`].
pub fn printer_caps(_name: &str) -> Result<PrinterCaps, PrintError> {
    Err(PrintError::Unsupported)
}

#[cfg(not(windows))]
/// Non-Windows stub. Printing is a Windows capability in this release.
///
/// # Errors
///
/// Always [`PrintError::Unsupported`].
pub fn printer_caps_for(
    _name: &str,
    _config: Option<&PrinterConfiguration>,
    _paper: PaperSelection,
) -> Result<PrinterCaps, PrintError> {
    Err(PrintError::Unsupported)
}

// ---------------------------------------------------------------------------
// Spooling (§ the irreversible half)
// ---------------------------------------------------------------------------
