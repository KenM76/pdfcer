//! What a printer can do: bins, forms and form-source support.

use super::*;

/// What the device says it can do, beyond geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceFeatures {
    /// The driver reports duplex support.
    ///
    /// A shell must check this before offering a duplex control: an
    /// affordance the hardware cannot honour is R83's failure, and a
    /// duplex checkbox that silently prints single-sided is worse than
    /// no checkbox, because the operator finds out from the paper.
    pub supports_duplex: bool,
    /// The number of copies the DRIVER can produce itself.
    ///
    /// Not the number pdfcer will offer. A device that can collate in
    /// hardware does it faster than pdfcer re-sending pages, but pdfcer
    /// sends its own sequence today, so this is reported rather than
    /// used — and reporting it is what lets a later decision be made on
    /// evidence instead of assumption.
    pub max_copies: u16,
    /// Whether the driver LISTS `DMBIN_FORMSOURCE` among its input bins.
    ///
    /// `DMBIN_FORMSOURCE` is the value that means "choose the tray from
    /// the sheet size", and it is what
    /// [`DeviceSettings::pick_tray_by_page_size`] sends. Read
    /// [`FormSourceSupport`] before using this to gate a control: unlike
    /// [`Self::supports_duplex`], "not listed" is **not** a refusal, and
    /// this was measured rather than assumed.
    pub form_source_bin: FormSourceSupport,
}

/// Whether a device offers `DMBIN_FORMSOURCE` — "choose the tray from
/// the sheet size".
///
/// # Three states, because two would encode a claim that is false
///
/// The natural design here is a `bool` mirroring
/// [`DeviceFeatures::supports_duplex`], and it was written that way
/// first. Then it was measured against the four drivers on the
/// developer's machine on 2026-08-18, and the `bool` turned out to state
/// something untrue:
///
/// | device | what `DC_BINS` said | its OWN default `dmDefaultSource` |
/// |---|---|---|
/// | Microsoft Print to PDF | **would not answer at all** | **15** — `DMBIN_FORMSOURCE` |
/// | Microsoft XPS Document Writer | listed 15 | 15 |
/// | EPSON ET-16600 (network) | answered, no 15 | 7 (`DMBIN_AUTO`) |
/// | EPSON SC-F100 (network) | answered, no 15 | 258 (vendor-defined) |
///
/// The first row is the one that decides the shape, and it decides it
/// twice over. "Microsoft Print to PDF" — the commonest printer on any
/// Windows machine — returns NO bin list, and its own default
/// configuration is already `DMBIN_FORMSOURCE`. A `bool` would have
/// collapsed "the driver said nothing" into "no" and reported "this
/// device cannot pick a tray by size" about a device that does exactly
/// that by default. Windows' Form-to-Tray Assignment is a spooler-level
/// feature and a driver is under no obligation to advertise it as a
/// selectable bin.
///
/// So the three-way distinction is real and an `Option`-shaped or
/// `bool`-shaped answer hides the disagreeing case inside the negative
/// one.
///
/// # What a shell should do with each
///
/// - [`Self::Listed`] — offer the control plainly.
/// - [`Self::NotListed`] — **still offer it**, and disclose that the
///   driver does not advertise it, so the request may be ignored. Hiding
///   it here would remove a working capability from the operator on the
///   commonest Windows printer there is.
/// - [`Self::Unknown`] — same as `NotListed`, with the honest reason:
///   nothing was learned either way.
///
/// The R83 rule this looks like — "never offer an affordance the
/// hardware cannot honour" — is not in play, because `DC_BINS` does not
/// establish that it cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormSourceSupport {
    /// `DC_BINS` includes `DMBIN_FORMSOURCE`. The driver advertises it.
    Listed,
    /// `DC_BINS` answered and did not include it. **Not a refusal** —
    /// see the type's own table.
    NotListed,
    /// `DC_BINS` did not answer. Nothing is known either way, which is
    /// a different fact from `NotListed` and is kept distinct for that
    /// reason.
    #[default]
    Unknown,
}

#[cfg(windows)]
/// Read the non-geometric capabilities of a device.
///
/// # Errors
///
/// [`PrintError::OpenDevice`] if the printer name does not resolve.
pub fn device_features(printer: &str) -> Result<DeviceFeatures, PrintError> {
    use windows::Win32::Storage::Xps::{DC_BINS, DC_COPIES, DC_DUPLEX, DeviceCapabilitiesW};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = printer.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives both calls. A
    // negative return is the documented failure and is treated as
    // "the driver will not say", never as a capability.
    let (duplex, copies) = unsafe {
        (
            DeviceCapabilitiesW(PCWSTR(wide.as_ptr()), PCWSTR::null(), DC_DUPLEX, None, None),
            DeviceCapabilitiesW(PCWSTR(wide.as_ptr()), PCWSTR::null(), DC_COPIES, None, None),
        )
    };
    if duplex < 0 && copies < 0 {
        return Err(PrintError::OpenDevice(printer.to_owned()));
    }
    // `DC_BINS` fills an array of WORDs with the `DMBIN_*` values this
    // device offers. The two-call pattern is the same as everywhere else
    // in this crate: the first asks how many, the second fills. A driver
    // that will not answer leaves the list empty, which reads as "does
    // not support it" — the safe direction, stated in the field's docs.
    let bins = device_capability_words(&wide, DC_BINS);
    Ok(DeviceFeatures {
        form_source_bin: if bins.is_empty() {
            FormSourceSupport::Unknown
        } else if bins.contains(&DMBIN_FORMSOURCE_VALUE) {
            FormSourceSupport::Listed
        } else {
            FormSourceSupport::NotListed
        },
        // `DC_DUPLEX` returns 1 when the device supports it. A driver
        // that will not answer is treated as NOT supporting it — the
        // safe direction, because the cost of being wrong the other way
        // is a job the operator believes is two-sided and is not.
        supports_duplex: duplex == 1,
        max_copies: u16::try_from(copies.max(1)).unwrap_or(1),
    })
}

/// `DMBIN_FORMSOURCE` as a bare `u16`, for comparing against the
/// `DC_BINS` array.
///
/// Duplicated from the `devmode` module's `i16` copy rather than shared,
/// because `DC_BINS` reports unsigned words and `dmDefaultSource` is a
/// signed member. The `devmode` module's `#[cfg(windows)]` ABI guard
/// asserts its copy against the real constant; this one is asserted in
/// `dmbin_formsource_agrees_across_its_two_representations`.
#[cfg(windows)]
pub(crate) const DMBIN_FORMSOURCE_VALUE: u16 = 15;

/// Run a `DeviceCapabilities` query that returns an array of WORDs.
///
/// # Why the two-call pattern is required rather than defensive
///
/// `DeviceCapabilitiesW` with a null output buffer returns the ENTRY
/// COUNT — not a byte count, which is the trap: `DC_PAPERSIZE` returns
/// the same count for entries that are eight bytes each. Guessing a
/// buffer size instead would either truncate a plotter's form list
/// silently or over-allocate on every call.
///
/// An empty `Vec` means "the driver would not say", which every caller
/// treats as an absent capability rather than an error, for the reason
/// [`DeviceFeatures::form_source_bin`] states.
#[cfg(windows)]
fn device_capability_words(
    printer_wide: &[u16],
    capability: windows::Win32::Storage::Xps::PRINTER_DEVICE_CAPABILITIES,
) -> Vec<u16> {
    use windows::Win32::Storage::Xps::DeviceCapabilitiesW;
    use windows::core::{PCWSTR, PWSTR};

    // SAFETY: `printer_wide` is NUL-terminated and outlives the call; a
    // null output buffer is the documented "how many?" form.
    let count = unsafe {
        DeviceCapabilitiesW(
            PCWSTR(printer_wide.as_ptr()),
            PCWSTR::null(),
            capability,
            None,
            None,
        )
    };
    let Ok(count) = usize::try_from(count) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let mut buffer = vec![0u16; count];
    // SAFETY: `buffer` holds exactly the `count` words the call above
    // asked for. The parameter is typed `PWSTR` by the `windows` crate
    // because the Win32 signature reuses one pointer for every
    // capability's payload; for `DC_BINS` and `DC_PAPERS` that payload
    // is an array of WORDs, not a string.
    let written = unsafe {
        DeviceCapabilitiesW(
            PCWSTR(printer_wide.as_ptr()),
            PCWSTR::null(),
            capability,
            Some(PWSTR(buffer.as_mut_ptr())),
            None,
        )
    };
    match usize::try_from(written) {
        Ok(n) => {
            buffer.truncate(n.min(count));
            buffer
        }
        // A driver that answered the count and then failed the fill is
        // reporting nothing, not reporting `count` zeroes.
        Err(_) => Vec::new(),
    }
}

/// The paper sizes a device offers.
///
/// # Three parallel arrays related only by index
///
/// Win32 answers this in three separate calls — `DC_PAPERS` for the
/// `dmPaperSize` ids, `DC_PAPERNAMES` for 64-character names, and
/// `DC_PAPERSIZE` for the dimensions — and nothing but the INDEX relates
/// them. A driver that returns different counts for the three (which
/// happens: a `DC_PAPERNAMES` implementation can be missing while
/// `DC_PAPERS` works) would, zipped naively, produce forms whose name
/// belongs to a different sheet. So this zips to the SHORTEST array and
/// fills what is missing rather than pairing across a gap:
///
/// - no id → the form is dropped entirely, because an id is what
///   [`PaperSelection::Form`] needs and a form that cannot be selected
///   is an affordance for something that cannot happen (R83);
/// - no name → the id is used as the name (`"form 9"`), which is ugly
///   and true;
/// - no size → `(0.0, 0.0)`, and a shell showing sizes must treat that
///   as "the driver would not say" rather than as a zero-area sheet.
///
/// # Errors
///
/// [`PrintError::OpenDevice`] when the printer name does not resolve —
/// i.e. when even `DC_PAPERS` refuses. An empty list from a device that
/// DID answer is not an error, for the same reason
/// [`list_printers`] treats an empty machine as normal.
///
/// # Example
///
/// ```no_run
/// # fn main() -> Result<(), pdfcer_print::PrintError> {
/// for form in pdfcer_print::printer_forms("Microsoft Print to PDF")? {
///     println!("{}: {} ({:.0}x{:.0} pt)", form.id, form.name, form.size_pt.0, form.size_pt.1);
/// }
/// # Ok(())
/// # }
/// ```
#[cfg(windows)]
pub fn printer_forms(printer: &str) -> Result<Vec<PaperForm>, PrintError> {
    use windows::Win32::Storage::Xps::{DC_PAPERNAMES, DC_PAPERS, DeviceCapabilitiesW};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = printer.encode_utf16().chain(std::iter::once(0)).collect();
    let ids = device_capability_words(&wide, DC_PAPERS);
    if ids.is_empty() {
        // Distinguish "no such printer" from "this printer offers no
        // forms": ask something every device answers.
        // SAFETY: `wide` is NUL-terminated and outlives the call.
        let probe = unsafe {
            DeviceCapabilitiesW(
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                DC_PAPERNAMES,
                None,
                None,
            )
        };
        if probe < 0 {
            return Err(PrintError::OpenDevice(printer.to_owned()));
        }
        return Ok(Vec::new());
    }

    let names = paper_names(&wide, ids.len());
    let sizes = paper_sizes(&wide, ids.len());

    Ok(ids
        .into_iter()
        .enumerate()
        .map(|(i, id)| PaperForm {
            id,
            name: names
                .get(i)
                .filter(|n| !n.is_empty())
                .cloned()
                .unwrap_or_else(|| format!("form {id}")),
            size_pt: sizes.get(i).copied().unwrap_or((0.0, 0.0)),
        })
        .collect())
}

/// The driver's form names for `count` forms (`DC_PAPERNAMES`).
#[cfg(windows)]
fn paper_names(wide: &[u16], count: usize) -> Vec<String> {
    use windows::Win32::Storage::Xps::{DC_PAPERNAMES, DeviceCapabilitiesW};
    use windows::core::{PCWSTR, PWSTR};

    // `DC_PAPERNAMES` writes fixed 64-WCHAR records, NUL-padded, NOT
    // NUL-terminated when the name fills the field — which is why the
    // decode below takes exactly 64 units per record rather than reading
    // to a terminator.
    const NAME_UNITS: usize = 64;
    let mut names: Vec<String> = Vec::new();
    let mut buffer = vec![0u16; count * NAME_UNITS];
    // SAFETY: `buffer` holds `count` records of `NAME_UNITS`
    // words, which is the layout `DC_PAPERNAMES` documents for a
    // list of that length.
    let written = unsafe {
        DeviceCapabilitiesW(
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            DC_PAPERNAMES,
            Some(PWSTR(buffer.as_mut_ptr())),
            None,
        )
    };
    if let Ok(n) = usize::try_from(written) {
        for record in buffer.as_chunks::<NAME_UNITS>().0.iter().take(n) {
            let end = record.iter().position(|&c| c == 0).unwrap_or(NAME_UNITS);
            names.push(String::from_utf16_lossy(
                record.get(..end).unwrap_or_default(),
            ));
        }
    }
    names
}

/// The driver's form sizes in points for `count` forms (`DC_PAPERSIZE`).
#[cfg(windows)]
fn paper_sizes(wide: &[u16], count: usize) -> Vec<(f64, f64)> {
    use windows::Win32::Storage::Xps::{DC_PAPERSIZE, DeviceCapabilitiesW};
    use windows::core::{PCWSTR, PWSTR};

    // `DC_PAPERSIZE` writes an array of `POINT` — two `i32` — in TENTHS
    // OF A MILLIMETRE. Not points, despite the name of the structure;
    // the collision between Win32's "POINT" and PDF's "point" is exactly
    // the kind of unit confusion this crate converts at the boundary so
    // nothing downstream has to know.
    let mut sizes: Vec<(f64, f64)> = Vec::new();
    let mut buffer = vec![0i32; count * 2];
    // SAFETY: `buffer` holds `count` POINT records. The `PWSTR`
    // parameter is Win32's one-pointer-for-every-payload convention,
    // as in `device_capability_words`.
    let written = unsafe {
        DeviceCapabilitiesW(
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            DC_PAPERSIZE,
            Some(PWSTR(buffer.as_mut_ptr().cast::<u16>())),
            None,
        )
    };
    if let Ok(n) = usize::try_from(written) {
        for point in buffer.as_chunks::<2>().0.iter().take(n) {
            let tenths_mm_to_pt = |v: i32| {
                if v > 0 {
                    f64::from(v) * 72.0 / 254.0
                } else {
                    0.0
                }
            };
            sizes.push((
                tenths_mm_to_pt(*point.first().unwrap_or(&0)),
                tenths_mm_to_pt(*point.get(1).unwrap_or(&0)),
            ));
        }
    }
    sizes
}

#[cfg(not(windows))]
/// Non-Windows stub. Printing is a Windows capability in this release.
///
/// # Errors
///
/// Always [`PrintError::Unsupported`].
pub fn device_features(_printer: &str) -> Result<DeviceFeatures, PrintError> {
    Err(PrintError::Unsupported)
}

#[cfg(not(windows))]
/// Non-Windows stub. Printing is a Windows capability in this release.
///
/// # Errors
///
/// Always [`PrintError::Unsupported`].
pub fn printer_forms(_printer: &str) -> Result<Vec<PaperForm>, PrintError> {
    Err(PrintError::Unsupported)
}
