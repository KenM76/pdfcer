//! The driver's own configuration: reading it and the driver dialog.

use super::*;

/// Open a printer handle, run `f`, and close it on every path.
///
/// `DocumentProperties` needs a spooler handle, not a device context,
/// and a leaked printer handle holds a spooler object open. The closure
/// shape is the same one [`spool`] uses for its device context, and for
/// the same reason: Rust has no `finally`.
#[cfg(windows)]
pub(crate) fn with_printer_handle<T>(
    printer: &str,
    f: impl FnOnce(windows::Win32::Graphics::Printing::PRINTER_HANDLE) -> T,
) -> Result<T, PrintError> {
    use windows::Win32::Graphics::Printing::{ClosePrinter, OpenPrinterW, PRINTER_HANDLE};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = printer.encode_utf16().chain(std::iter::once(0)).collect();
    let mut handle = PRINTER_HANDLE::default();
    // SAFETY: `wide` is NUL-terminated and outlives the call; `handle`
    // is a live local the spooler writes into.
    unsafe { OpenPrinterW(PCWSTR(wide.as_ptr()), &raw mut handle, None) }
        .map_err(|_| PrintError::OpenDevice(printer.to_owned()))?;
    let out = f(handle);
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe {
        let _ = ClosePrinter(handle);
    }
    Ok(out)
}

/// Ask a driver for its current settings.
///
/// This is the base every job now starts from: `DocumentProperties` with
/// `DM_OUT_BUFFER` returns a FULLY-POPULATED `DEVMODE` — every field the
/// driver knows about, including the private tail Win32 has no names
/// for — where pdfcer previously synthesised one from zero. See the
/// `devmode` module's own docs for what that cost.
///
/// # Errors
///
/// [`PrintError::OpenDevice`] if the name does not resolve;
/// [`PrintError::DriverSettings`] if the spooler will not describe the
/// device, which a disconnected network printer does;
/// [`PrintError::Configuration`] if what the driver wrote is not a
/// `DEVMODE` pdfcer can amend — re-validated rather than trusted, because
/// a driver's output is untrusted input in exactly the way a file is.
#[cfg(windows)]
pub fn printer_configuration(printer: &str) -> Result<PrinterConfiguration, PrintError> {
    document_properties(printer, Prompt::No, None, None)?.ok_or_else(|| {
        PrintError::DriverSettings {
            printer: printer.to_owned(),
        }
    })
}

/// Let the operator edit a device's settings in the DRIVER's own dialog.
///
/// # Why a UI call lives in a crate with no UI dependency
///
/// It is arguable, so here is the reasoning rather than an assertion.
///
/// **Against:** `DocumentProperties` with `DM_IN_PROMPT` opens a modal
/// window, and windowing code in a non-windowing crate is the wrong
/// direction. This crate exists partly BECAUSE `pdfcer-core` and
/// `pdfcer-render` must stay platform-free.
///
/// **For, and it decides it:** the dialog's OUTPUT is a `DEVMODE`, and a
/// `DEVMODE` is meaningless to anything but [`spool_with_config`]. A
/// shell that opened this dialog itself and could not hand the result
/// anywhere would let an operator configure settings that are then
/// discarded — which is exactly the defect
/// [`DeviceSettings::pick_tray_by_page_size`] was, rebuilt deliberately.
/// And `pdfcer` prints too: a properties dialog living only in the
/// GUI would be a capability the CLI could not reach, which is the same
/// boundary error in the other direction.
///
/// No windowing dependency is added — `parent` is a raw window handle
/// the caller already owns, passed as an integer, and this crate never
/// creates a window.
///
/// # The handle argument
///
/// `parent` is an `HWND` as `isize`. `None` passes a null owner, which
/// Windows accepts: the dialog is then unowned and can fall behind the
/// application's window. A GUI should always pass its own handle; a CLI
/// has none to pass and `None` is correct there.
///
/// # Returns
///
/// `Ok(None)` when the operator pressed **Cancel**. That is not an
/// error and must not be reported as one — it is the operator declining,
/// and a shell that showed an error for it would be scolding them for
/// using the dialog correctly.
///
/// # Errors
///
/// The same three as [`printer_configuration`].
#[cfg(windows)]
pub fn edit_printer_configuration(
    printer: &str,
    parent: Option<isize>,
    start_from: Option<&PrinterConfiguration>,
) -> Result<Option<PrinterConfiguration>, PrintError> {
    document_properties(printer, Prompt::Yes, parent, start_from)
}

/// Whether [`document_properties`] shows the driver's dialog.
///
/// An enum rather than a `bool` because the two callers are the whole
/// difference between "read the device's settings" and "open a modal
/// window on the operator's screen", and a bare `true` at a call site
/// does not say which of those it is asking for.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prompt {
    /// Read the driver's settings; show nothing.
    No,
    /// Open the driver's own properties dialog.
    Yes,
}

/// The one `DocumentProperties` call site, in both its modes.
///
/// # The three-step protocol, and why each step is required
///
/// 1. `fMode = 0` returns the BYTE SIZE of this driver's `DEVMODE`,
///    which is `dmSize + dmDriverExtra` and is driver-specific. There is
///    no way to ask for it any other way, and a fixed-size buffer would
///    truncate the private tail of every vendor driver.
/// 2. A buffer of that size is allocated **aligned**, via
///    `PrinterConfiguration::to_aligned_words`: `DEVMODEW` contains
///    `u32` members and a `Vec<u8>` does not guarantee 4-byte alignment.
/// 3. The real call fills it. With `DM_IN_PROMPT` the return is a dialog
///    result (`IDOK` = 1, `IDCANCEL` = 2); without it, `IDOK` on success.
///    A negative return is failure.
///
/// # `DM_IN_PROMPT` and `DM_PAPERLENGTH` are the same number
///
/// Win32 has two unrelated families of `DM_*` constants — the `fMode`
/// flags for this function, and the `dmFields` flags inside the
/// structure — and the `windows` crate gives BOTH the type
/// `DEVMODE_FIELD_FLAGS`. `DM_IN_PROMPT` is 4 and so is
/// `DM_PAPERLENGTH`; `DM_OUT_BUFFER` is 2 and so is `DM_PAPERSIZE`.
/// Passing the wrong one compiles, type-checks, and silently means
/// something else. They are spelled out at this one call site for that
/// reason, and never mixed with the `devmode` module's `dmFields` bits.
#[cfg(windows)]
fn document_properties(
    printer: &str,
    prompt: Prompt,
    parent: Option<isize>,
    start_from: Option<&PrinterConfiguration>,
) -> Result<Option<PrinterConfiguration>, PrintError> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{DEVMODEW, DM_IN_BUFFER, DM_IN_PROMPT, DM_OUT_BUFFER};
    use windows::Win32::Graphics::Printing::DocumentPropertiesW;
    use windows::core::PCWSTR;

    /// `IDOK` — the dialog was accepted, or the buffer-only call
    /// succeeded.
    const IDOK: i32 = 1;

    if let Some(config) = start_from {
        config.ensure_device(printer)?;
    }
    let name: Vec<u16> = printer.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = parent.map(|h| HWND(h as *mut core::ffi::c_void));

    with_printer_handle(printer, |handle| {
        let needed = devmode_size(handle, &name, printer)?;

        // Step 2 — an ALIGNED buffer of exactly that size, never
        // smaller than the public structure this Windows defines so
        // that the pointer handed over is fully in bounds either way.
        let words = needed.max(devmode::DEVMODE_PUBLIC_BYTES).div_ceil(4);
        let mut out = vec![0u32; words];
        let input = start_from.map(PrinterConfiguration::to_aligned_words);

        // `DM_IN_BUFFER` means "start from the DEVMODE I am supplying";
        // `DM_IN_PROMPT` means "show the dialog". They compose, and the
        // combination is how a shell reopens the dialog on the settings
        // the operator chose last time rather than resetting them.
        let mut mode = DM_OUT_BUFFER.0;
        if start_from.is_some() {
            mode |= DM_IN_BUFFER.0;
        }
        if prompt == Prompt::Yes {
            mode |= DM_IN_PROMPT.0;
        }

        // SAFETY: `out` holds `needed` bytes as just requested; `input`
        // when present is a validated DEVMODE of its own declared
        // length; both outlive the call.
        let result = unsafe {
            DocumentPropertiesW(
                hwnd,
                handle,
                PCWSTR(name.as_ptr()),
                Some(out.as_mut_ptr().cast::<DEVMODEW>()),
                input.as_ref().map(|w| w.as_ptr().cast::<DEVMODEW>()),
                mode,
            )
        };
        if result < 0 {
            return Err(PrintError::DriverSettings {
                printer: printer.to_owned(),
            });
        }
        if result != IDOK {
            // `IDCANCEL`. The operator declined; not an error.
            return Ok(None);
        }
        PrinterConfiguration::from_aligned_words(&out, needed)
            .map(Some)
            .map_err(PrintError::Configuration)
    })?
}

/// Step 1 of `document_properties`: the byte size of `printer`'s `DEVMODE`.
#[cfg(windows)]
fn devmode_size(
    handle: windows::Win32::Graphics::Printing::PRINTER_HANDLE,
    name: &[u16],
    printer: &str,
) -> Result<usize, PrintError> {
    use windows::Win32::Graphics::Printing::DocumentPropertiesW;
    use windows::core::PCWSTR;

    // Step 1 — how big is this driver's DEVMODE?
    // SAFETY: `name` is NUL-terminated and outlives the call; null
    // buffers with `fMode = 0` are the documented size query.
    let needed = unsafe { DocumentPropertiesW(None, handle, PCWSTR(name.as_ptr()), None, None, 0) };
    let Ok(needed) = usize::try_from(needed) else {
        return Err(PrintError::DriverSettings {
            printer: printer.to_owned(),
        });
    };
    if needed == 0 {
        return Err(PrintError::DriverSettings {
            printer: printer.to_owned(),
        });
    }
    Ok(needed)
}

#[cfg(not(windows))]
/// Non-Windows stub. Printing is a Windows capability in this release.
///
/// # Errors
///
/// Always [`PrintError::Unsupported`].
pub fn printer_configuration(_printer: &str) -> Result<PrinterConfiguration, PrintError> {
    Err(PrintError::Unsupported)
}

#[cfg(not(windows))]
/// Non-Windows stub. Printing is a Windows capability in this release.
///
/// # Errors
///
/// Always [`PrintError::Unsupported`].
pub fn edit_printer_configuration(
    _printer: &str,
    _parent: Option<isize>,
    _start_from: Option<&PrinterConfiguration>,
) -> Result<Option<PrinterConfiguration>, PrintError> {
    Err(PrintError::Unsupported)
}
