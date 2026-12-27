//! Spooling rendered sheets to a printer.

use super::*;

mod types;
pub use types::*;

/// Send pages to a printer — **the only function in pdfcer that starts a
/// print job**.
///
/// # Errors
///
/// [`PrintError`] if the printer cannot be resolved, the device context
/// cannot be created, or the spooler rejects the job. A job that fails
/// part-way is ABORTED rather than left open (see the guard below), so a
/// half-finished document does not sit in the queue holding a device.
///
/// # Safety of the irreversible step
///
/// `StartDoc` is reached on exactly one code path, guarded by
/// [`DryRun::No`], and this function is called from exactly one place in
/// each shell — a control the operator clicked. Nothing here runs as a
/// side effect of rendering, previewing, saving or opening.
#[cfg(windows)]
pub fn spool(
    printer: &str,
    pages: &[PageBitmap],
    dry_run: DryRun,
    output: Option<&std::path::Path>,
    settings: DeviceSettings,
    first_page_pt: (f64, f64),
) -> Result<SpoolReport, PrintError> {
    spool_with_config(
        printer,
        pages,
        dry_run,
        output,
        settings,
        first_page_pt,
        None,
    )
}

/// [`spool`], starting from a `DEVMODE` the caller supplies.
///
/// # Why this is a second function rather than a seventh parameter
///
/// [`spool`] is called from both shells and its signature is the one
/// they compile against. A configuration is an addition that most
/// callers never need — a caller that has not opened the driver's
/// properties dialog has nothing to pass — so the common call keeps its
/// shape and the capability gets its own name. The two share one
/// implementation below; there is no second copy of the job loop.
///
/// `config` is amended, not replaced: the [`DeviceSettings`] still win
/// for the members they name, exactly as they do over a driver-supplied
/// base. Everything else in the operator's configuration survives, which
/// is the entire point of carrying it.
///
/// # Errors
///
/// The same as [`spool`], plus [`PrintError::Configuration`] when
/// `config` belongs to a different device — a `DEVMODE`'s private tail
/// is one driver's private format, so handing it to another is not a
/// degraded result but an undefined one.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn spool_with_config(
    printer: &str,
    pages: &[PageBitmap],
    dry_run: DryRun,
    output: Option<&std::path::Path>,
    settings: DeviceSettings,
    first_page_pt: (f64, f64),
    config: Option<&PrinterConfiguration>,
) -> Result<SpoolReport, PrintError> {
    // ONE setup for the whole job, resolved from the one page the caller
    // nominated — which is exactly what a single `DEVMODE` has always
    // meant here, and is what [`spool`]'s callers still get.
    let setup = SheetSetup {
        orientation: resolve_orientation(settings.orientation, first_page_pt),
        paper: settings.paper,
    };
    let sheets: Vec<Sheet<'_>> = pages
        .iter()
        .map(|bitmap| Sheet {
            bitmap,
            setup,
            metafile: None,
        })
        .collect();
    spool_sheets(printer, &sheets, dry_run, output, settings, config)
}

/// Send sheets that do not all print the same way up, or on the same
/// paper.
///
/// # What this exists to fix: `Auto` was documented per-page and was
/// # per-job
///
/// [`Orientation`]'s own documentation said, under a heading that made
/// the claim the point:
///
/// > *"Acrobat's default computes orientation **for each page** within
/// > one job — a document mixing portrait text with a landscape drawing
/// > gets both, from one command."*
///
/// It did not. [`resolve_orientation`] was called twice, both times for
/// the whole job, because a `DEVMODE` is handed to `CreateDC` once and
/// applies until something changes it. A document mixing an A4 portrait
/// title sheet with A3 landscape drawings — which is what a CAD export
/// IS — printed every sheet in whichever orientation page 1 resolved to.
///
/// The doc comment was the defect, not merely a description of one: it
/// is a claim that reads as true, and this project's costliest failures
/// are all that shape.
///
/// # The Win32 mechanism, and the trap the old comment already named
///
/// `ResetDC` is the documented way to change a device's `DEVMODE`
/// mid-job, and it must be called BETWEEN pages — after `EndPage` and
/// before the next `StartPage`. That is what the loop below does.
///
/// The trap the previous implementation's comment named is real: a reset
/// changes the printable area, and everything pdfcer computed about where
/// a page lands was computed against the area read BEFORE. So this
/// function does not attempt to re-place anything. The caller places
/// each sheet against ITS OWN geometry — [`DeviceGeometry::from_caps`]
/// turned for that sheet — and hands the result over already placed, in
/// [`Sheet::bitmap`]. Placement stays in one place, this function stays
/// responsible only for telling the driver, and the two cannot come to
/// disagree because neither does the other's job.
///
/// # What does NOT vary per sheet, and why
///
/// Duplex and tray. Both are properties of how the job is FED rather
/// than of a sheet's shape, changing them mid-job is not something any
/// caller has asked for, and a `DMDUP_SIMPLEX` asserted mid-job would
/// silently cancel a driver's own duplex default — the defect recorded
/// in the notes on `devmode`'s `apply`. They come from `settings` and apply
/// to the whole job.
///
/// # Cost
///
/// One `ResetDC` per CHANGE, not per page: identical consecutive setups
/// share one, and a job whose sheets all agree issues none at all and is
/// byte-for-byte the same sequence of Win32 calls as before this
/// function existed. The driver's `DEVMODE` is fetched ONCE and amended
/// per distinct setup, so a hundred alternating pages cost two
/// structures, not a hundred.
///
/// # Errors
///
/// The same as [`spool`], plus [`PrintError::SheetSetup`] when the
/// driver refuses a mid-job change. That is an error rather than a
/// degradation: continuing would print the remaining sheets the wrong
/// way up, which is the silent-wrong-output case this whole change set
/// exists to remove.
#[cfg(windows)]
pub fn spool_sheets(
    printer: &str,
    sheets: &[Sheet<'_>],
    dry_run: DryRun,
    output: Option<&std::path::Path>,
    settings: DeviceSettings,
    config: Option<&PrinterConfiguration>,
) -> Result<SpoolReport, PrintError> {
    use windows::Win32::Storage::Xps::EndDoc;

    let caps = printer_caps(printer)?;

    let (resolved, distinct, settings_source) =
        plan_setups(printer, sheets, settings, config, &caps)?;
    // The buffer handed to `CreateDC` must outlive the call; a pointer
    // into a dropped temporary is a dangling one and nothing in the type
    // system catches it here.
    let first_words = resolved
        .first()
        .and_then(|setup| distinct.iter().find(|(known, _)| known == setup))
        .map(|(_, words)| words);

    let hdc = open_dc(printer, first_words)?;

    // Every early return past this point must delete the DC, and a job
    // opened must be ended. Rust has no `finally`, so the work happens in
    // a closure whose result is inspected AFTER the cleanup — which is
    // the shape that makes "the error path leaked a device context" and
    // "the error path left a job in the queue" both unrepresentable
    // rather than merely avoided.
    let mut report = SpoolReport {
        pages: 0,
        printed: false,
        dpi: (caps.dpi_x as i32, caps.dpi_y as i32),
        clipped_pages: sheets.iter().filter(|s| s.bitmap.placement.clipped).count(),
        job_id: None,
        settings_source,
        sheet_setups: distinct.len().max(1),
    };

    let outcome: Result<(), PrintError> = (|| {
        if dry_run == DryRun::Yes {
            // The dry run stops HERE, after the device has been opened
            // and interrogated for real. Everything above this line is
            // the part that fails in practice.
            report.pages = sheets.len();
            return Ok(());
        }

        let job = start_doc(hdc, output, printer)?;
        report.printed = true;
        report.job_id = u32::try_from(job).ok();

        play_sheets(hdc, sheets, &resolved, &distinct, &caps, &mut report)?;

        // SAFETY: valid DC with a job open.
        if unsafe { EndDoc(hdc) } <= 0 {
            return Err(PrintError::JobEnd);
        }
        Ok(())
    })();

    release_dc(hdc, outcome.is_err() && report.printed);
    outcome.map(|()| report)
}

/// Abort the open job when `abort`, then delete `hdc`.
#[cfg(windows)]
fn release_dc(hdc: windows::Win32::Graphics::Gdi::HDC, abort: bool) {
    use windows::Win32::Graphics::Gdi::DeleteDC;
    use windows::Win32::Storage::Xps::AbortDoc;

    // A job that errored part-way is ABORTED, not left open. Windows
    // holds the device for an unfinished job, so a leaked one blocks
    // every other user of a shared printer until it times out — the
    // failure mode most likely to affect somebody who is not the
    // operator.
    if abort {
        // SAFETY: valid DC with a job open. `AbortDoc` is the
        // documented cancel, and its result is deliberately ignored —
        // the error already being returned is the one that matters, and
        // a failure to abort cleanly changes nothing the caller can act
        // on.
        unsafe {
            let _ = AbortDoc(hdc);
        }
    }
    // SAFETY: valid DC, deleted exactly once on every path.
    unsafe {
        let _ = DeleteDC(hdc);
    }
}

/// Each sheet's resolved setup, the configuration words of each distinct
/// one, and where the settings came from.
#[cfg(windows)]
#[allow(clippy::type_complexity)] // one-caller tuple; a named type would only be unpacked
fn plan_setups(
    printer: &str,
    sheets: &[Sheet<'_>],
    settings: DeviceSettings,
    config: Option<&PrinterConfiguration>,
    caps: &PrinterCaps,
) -> Result<(Vec<SheetSetup>, Vec<(SheetSetup, Vec<u32>)>, SettingsSource), PrintError> {
    // `caps` is the UN-TURNED geometry, and that is exactly what is
    // wanted here. The decision below needs to know which orientation
    // the device is in BY DEFAULT so it can tell whether a sheet needs
    // it turned; an already-rotated view would make every sheet look
    // like it needed no turn. The rotated view is the CALLER's concern —
    // it is what the pages were planned against, and it reaches this
    // function baked into `PageBitmap::placement`.
    let device_default = sheet_orientation(caps.physical_pt);

    let resolved = resolve_sheet_setups(sheets);

    // The cheap path survives: if no sheet needs anything said to the
    // driver, none is fetched, none is built, and no reset is issued.
    let needs_devmode = config.is_some()
        || resolved
            .iter()
            .any(|setup| setup_needs_devmode(settings, *setup, device_default));
    let (base, settings_source) = if needs_devmode {
        let (base, source) = job_base(printer, config)?;
        (Some(base), source)
    } else {
        (None, SettingsSource::DeviceDefault)
    };

    // One structure per DISTINCT setup. A mixed CAD set has two.
    let distinct = distinct_setups(base.as_ref(), &resolved, settings);
    Ok((resolved, distinct, settings_source))
}

/// Open the device context the job prints on, in the first sheet's setup.
#[cfg(windows)]
fn open_dc(
    printer: &str,
    first_words: Option<&Vec<u32>>,
) -> Result<windows::Win32::Graphics::Gdi::HDC, PrintError> {
    use windows::Win32::Graphics::Gdi::{CreateDCW, DEVMODEW};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = printer.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call, and
    // `first_words` (when present) is an ALIGNED buffer holding a
    // validated DEVMODE owned by `distinct`, which outlives it too. A
    // null DC is the documented failure and is checked rather than
    // assumed.
    let hdc = unsafe {
        CreateDCW(
            PCWSTR::null(),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            first_words.map(|w| w.as_ptr().cast::<DEVMODEW>()),
        )
    };
    if hdc.is_invalid() {
        return Err(PrintError::DeviceContext {
            printer: printer.to_owned(),
        });
    }
    Ok(hdc)
}

/// The configuration words for each DISTINCT setup in `resolved`, derived
/// from `base`; empty when there is no base.
#[cfg(windows)]
fn distinct_setups(
    base: Option<&PrinterConfiguration>,
    resolved: &[SheetSetup],
    settings: DeviceSettings,
) -> Vec<(SheetSetup, Vec<u32>)> {
    let mut distinct: Vec<(SheetSetup, Vec<u32>)> = Vec::new();
    if let Some(base) = base {
        for setup in resolved {
            if distinct.iter().any(|(known, _)| known == setup) {
                continue;
            }
            let mut config = base.clone();
            config.apply(
                setup.orientation,
                setup.paper,
                settings.pick_tray_by_page_size,
                setup_is_explicit(settings, *setup).then_some(settings.duplex),
            );
            distinct.push((*setup, config.to_aligned_words()));
        }
    }
    distinct
}

/// Open the print job on `hdc`, redirected to `output` when given; returns
/// the job id `StartDoc` reported.
#[cfg(windows)]
fn start_doc(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    output: Option<&std::path::Path>,
    printer: &str,
) -> Result<i32, PrintError> {
    use windows::Win32::Storage::Xps::{DOCINFOW, StartDocW};
    use windows::core::PCWSTR;

    let doc_name: Vec<u16> = "pdfcer document\0".encode_utf16().collect();
    // `lpszOutput` redirects the job to a FILE instead of the port.
    //
    // This is what makes a `PORTPROMPT:` driver — "Microsoft Print to
    // PDF" and most PDF writers — usable without a Save dialog
    // appearing. It is both a real capability ("print to file") and
    // the only way this code path can be verified by anything other
    // than a person watching a printer.
    //
    // The buffer is bound rather than built inline because the
    // `PCWSTR` must outlive the `DOCINFOW`: a pointer into a dropped
    // temporary is a dangling one, and nothing in the type system
    // catches it here.
    let out_wide: Option<Vec<u16>> = output.map(|p| {
        p.as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    });
    let info = DOCINFOW {
        cbSize: i32::try_from(std::mem::size_of::<DOCINFOW>()).unwrap_or(0),
        lpszDocName: PCWSTR(doc_name.as_ptr()),
        lpszOutput: out_wide
            .as_ref()
            .map_or_else(PCWSTR::null, |w| PCWSTR(w.as_ptr())),
        ..Default::default()
    };
    // SAFETY: `hdc` is valid (checked above) and `info` outlives the
    // call. A non-positive return is the documented failure.
    let job = unsafe { StartDocW(hdc, &info) };
    if job <= 0 {
        return Err(PrintError::JobStart {
            printer: printer.to_owned(),
        });
    }
    Ok(job)
}

/// Play every sheet into the open job on `hdc`, switching the device's
/// setup between pages where `resolved` changes.
#[cfg(windows)]
fn play_sheets(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    sheets: &[Sheet<'_>],
    resolved: &[SheetSetup],
    distinct: &[(SheetSetup, Vec<u32>)],
    caps: &PrinterCaps,
    report: &mut SpoolReport,
) -> Result<(), PrintError> {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ResetDCW};
    use windows::Win32::Storage::Xps::{EndPage, StartPage};

    // The setup the device is currently in. The first sheet's is
    // already in force: `CreateDC` above was given its `DEVMODE`.
    let mut current = resolved.first().copied();
    for (sheet, setup) in sheets.iter().zip(resolved.iter()) {
        if current != Some(*setup) {
            // BETWEEN pages, never inside one. `ResetDC` is the
            // documented mechanism for changing a device's settings
            // mid-job, and the previous page's `EndPage` has already
            // run, so no page is open here.
            let words = distinct
                .iter()
                .find(|(known, _)| known == setup)
                .map(|(_, words)| words);
            if let Some(words) = words {
                // SAFETY: `hdc` is valid with a job open and no page
                // open; `words` is an ALIGNED, validated DEVMODE
                // owned by `distinct`, which outlives this call.
                //
                // The return is documented to be a handle to the
                // ORIGINAL device context, so `hdc` stays the handle
                // this function owns and deletes; a null return is
                // the documented failure.
                let reset = unsafe { ResetDCW(hdc, words.as_ptr().cast::<DEVMODEW>()) };
                if reset.is_invalid() {
                    return Err(PrintError::SheetSetup);
                }
            }
            current = Some(*setup);
        }
        // SAFETY: valid DC, and the page loop always pairs
        // StartPage with EndPage — see the abort path below for the
        // case where it cannot.
        if unsafe { StartPage(hdc) } <= 0 {
            return Err(PrintError::PageStart);
        }
        let dpi = (caps.dpi_x as i32, caps.dpi_y as i32);
        match sheet.metafile {
            Some(emf) => metafile::play_page(hdc, emf, sheet.bitmap, dpi)?,
            None => blit_page(hdc, sheet.bitmap, dpi)?,
        }
        if unsafe { EndPage(hdc) } <= 0 {
            return Err(PrintError::PageEnd);
        }
        report.pages += 1;
    }
    Ok(())
}

/// Resolve every sheet's setup, deciding [`Orientation::Auto`] against
/// that sheet's own page size.
///
/// # Why this is a separate function from the job loop
///
/// It is the whole of the per-page-orientation decision, it is pure, and
/// it is the property the `pdfcer-gui` shell reported as missing — so it
/// is tested directly rather than only through a spooler that needs
/// hardware to run. The substitution is stated rather than implied: a
/// test on this function proves that a mixed document produces two
/// different setups in the right order; that the DRIVER then honours the
/// `ResetDC` is verified end-to-end against a real device instead,
/// because no unit test can establish it.
///
/// A caller that imposed several source pages onto one sheet must
/// resolve `Auto` itself before calling: `page_pt` is then the printable
/// area rather than a source page, and this function would resolve from
/// the wrong input. [`spool_with_config`] does exactly that, which is
/// why the imposition paths keep one orientation for the whole job.
#[cfg(windows)]
pub(crate) fn resolve_sheet_setups(sheets: &[Sheet<'_>]) -> Vec<SheetSetup> {
    sheets
        .iter()
        .map(|sheet| SheetSetup {
            orientation: resolve_orientation(sheet.setup.orientation, sheet.bitmap.page_pt),
            paper: sheet.setup.paper,
        })
        .collect()
}

/// Does this sheet need anything said to the driver at all?
///
/// # Why the test is not "did the operator change something"
///
/// It used to be, and that had a consequence nobody had traced.
/// [`Orientation::Auto`] is the DEFAULT, so at default settings a
/// landscape page never turned the sheet at all — pdfcer's headline
/// auto-orientation behaviour did nothing unless the operator happened
/// to also change the duplex or tray control, at which point it switched
/// on as a side effect of an unrelated setting. Written up as
/// `D:/dev/rag/rust/a_disturb_nothing_by_default_guard_can_silently_disable_the_default_behaviour_it_is_guarding.md`.
///
/// So the test is "will the device be in the state this sheet needs":
/// `device_default` is what [`sheet_orientation`] read off the un-turned
/// [`printer_caps`], and a `DEVMODE` is built whenever the resolved
/// orientation differs from it — or whenever any setting differs from
/// its default.
#[cfg(windows)]
pub(crate) fn setup_needs_devmode(
    settings: DeviceSettings,
    setup: SheetSetup,
    device_default: Orientation,
) -> bool {
    setup_is_explicit(settings, setup) || setup.orientation != device_default
}

/// Did the caller ask for anything beyond the defaults?
///
/// Gates `DM_DUPLEX` and nothing else, deliberately. A `DEVMODE` naming
/// `DMDUP_SIMPLEX` OVERRIDES a driver whose own default is duplex, so an
/// orientation-only turn — which `Auto` performs at otherwise-default
/// settings — must not quietly cancel a duplex default the operator
/// never asked pdfcer to touch.
///
/// The per-sheet paper is folded in rather than read off `settings`,
/// because [`spool_sheets`] lets a sheet carry its own and a job whose
/// only non-default request is that sheet's paper is still explicit.
#[cfg(windows)]
pub(crate) fn setup_is_explicit(settings: DeviceSettings, setup: SheetSetup) -> bool {
    DeviceSettings {
        paper: setup.paper,
        ..settings
    } != DeviceSettings::default()
}

/// Fetch the `DEVMODE` a job's sheets will be amended from, once.
///
/// # It starts from the DRIVER's own configuration — and until
/// # 2026-08-18 the doc comment here said so while the code did not
///
/// The function this replaced carried the heading *"Why it starts from
/// the driver's own default rather than zeroed"* and the sentence *"the
/// driver's current default is fetched first and only the requested
/// fields are overwritten"*. Nothing was fetched. It built a
/// `DEVMODEW::default()` — a zeroed structure — set `dmOrientation` and
/// `dmDuplex`, and handed that to `CreateDC`. The parameter that would
/// have been needed to fetch anything was present and unused, named
/// `_printer_wide`.
///
/// A doc comment describing behaviour the code does not have is worse
/// than an undocumented function: it is a claim that reads as true, and
/// it survived review because reviewing the claim meant reading past it
/// to the eight lines underneath. It is recorded here rather than
/// quietly corrected, because the shape is the point.
///
/// What the synthesised structure cost is set out in the `devmode`
/// module's own docs; the short version is that a `DEVMODE` carries a
/// driver-private tail of `dmDriverExtra` bytes holding everything Win32
/// has no field for — 5208 bytes on Microsoft Print to PDF, 7972 on the
/// EPSON drivers, measured — a synthesised one has none of it, and there
/// was nowhere to put a paper size, a tray, or a configuration returned
/// by the driver's properties dialog.
///
/// # Errors
///
/// [`PrintError::Configuration`] when a caller-supplied configuration
/// belongs to a different device. A driver that will NOT report its own
/// settings is NOT an error here: the job falls back to a synthesised
/// base and says so through [`SettingsSource::Synthesised`], because
/// refusing to print at all would be a regression against the behaviour
/// that shipped for months.
#[cfg(windows)]
pub(crate) fn job_base(
    printer: &str,
    supplied: Option<&PrinterConfiguration>,
) -> Result<(PrinterConfiguration, SettingsSource), PrintError> {
    match supplied {
        Some(config) => {
            config.ensure_device(printer)?;
            Ok((config.clone(), SettingsSource::CallerSupplied))
        }
        None => match printer_configuration(printer) {
            Ok(config) => Ok((config, SettingsSource::DriverSupplied)),
            // A driver that will not describe itself — a disconnected
            // network printer is the usual cause — degrades to exactly
            // what this code did before it learned to ask: a structure
            // carrying only what pdfcer sets. The job still prints; the
            // caller is told, and tells the operator.
            Err(_) => Ok((
                PrinterConfiguration::blank(printer),
                SettingsSource::Synthesised,
            )),
        },
    }
}

/// Blit one page's pixels onto the current page of `hdc`.
///
/// # The two conversions that are easy to get wrong
///
/// **Orientation.** A `BITMAPINFOHEADER` with a POSITIVE height is
/// bottom-up: Windows reads the first row in memory as the BOTTOM of the
/// image. The caller's buffer is top-down (that is what `tiny_skia`
/// produces), so the height is negated. Get this wrong and every page
/// prints upside down — which is obvious on paper and invisible in every
/// test that does not print.
///
/// **Channel order.** `BI_RGB` at 32bpp is B, G, R, X in memory, and the
/// caller's buffer is R, G, B, A. The swap happens here rather than
/// being asked of the caller, because the caller's layout is the
/// renderer's and this crate is the one that knows what GDI wants.
///
/// Alpha is DISCARDED, not composited: a printed page has no
/// transparency, and the renderer has already composited onto white.
#[cfg(windows)]
fn blit_page(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    page: &PageBitmap,
    dpi: (i32, i32),
) -> Result<(), PrintError> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY, StretchDIBits,
    };

    let w = i32::try_from(page.width).map_err(|_| PrintError::PageTooLarge)?;
    let h = i32::try_from(page.height).map_err(|_| PrintError::PageTooLarge)?;

    // RGBA (caller) -> BGRX (GDI).
    let mut bgra = Vec::with_capacity(page.rgba.len());
    for &[r, g, b, _] in page.rgba.as_chunks::<4>().0 {
        bgra.extend_from_slice(&[b, g, r, 0]);
    }

    let header = BITMAPINFOHEADER {
        biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
        biWidth: w,
        // NEGATIVE: top-down. See the fn docs.
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO {
        bmiHeader: header,
        ..Default::default()
    };

    let (dest_x, dest_y, dest_w, dest_h) = metafile::dest_rect(page, dpi);

    // SAFETY: `hdc` is valid with a page open; `info` and `bgra` outlive
    // the call; the dimensions are derived from the buffer itself.
    let sent = unsafe {
        StretchDIBits(
            hdc,
            dest_x,
            dest_y,
            dest_w,
            dest_h,
            0,
            0,
            w,
            h,
            Some(bgra.as_ptr().cast()),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    if sent == 0 {
        return Err(PrintError::Blit);
    }
    Ok(())
}

/// A stub so callers compile on non-Windows without `cfg` at every call
/// site. Printing is a Windows capability in this release.
#[cfg(not(windows))]
pub fn spool(
    _printer: &str,
    _pages: &[PageBitmap],
    _dry_run: DryRun,
    _output: Option<&std::path::Path>,
    _settings: DeviceSettings,
    _first_page_pt: (f64, f64),
) -> Result<SpoolReport, PrintError> {
    Err(PrintError::Unsupported)
}

/// Non-Windows twin of [`spool_with_config`].
///
/// # Why this exists, and why its absence was a real defect rather than a
/// tidiness complaint
///
/// **Reported by the `pdfcer-gui` session, 2026-08-18**, as a heads-up rather
/// than a blocker — and it was right that it is not a blocker and right that
/// it mattered. Every *query* added by the 2026-08-18 print filing shipped
/// with a `cfg(not(windows))` twin (`printer_forms`, `printer_configuration`,
/// `edit_printer_configuration`, `printer_caps_for`), and [`spool`] has had
/// one since it was written. **The two new spool entry points did not**, so
/// the property held everywhere except the two functions a shell actually
/// calls to print.
///
/// The consequence is specific: `pdfcer-gui` deliberately moved its single
/// spool call from [`spool`] to [`spool_with_config`] — one call site rather
/// than two branches, because *"a shell that chose between two spool
/// functions would have two paths to the one irreversible operation in the
/// application and the rarer one would be the one nobody drove."* That is a
/// good reason, and it silently made their only print path Windows-only.
///
/// This is the same shape as commit `ea5159e` earlier the same day, where
/// `cmd_print` called four `#[cfg(windows)]` callees while itself ungated:
/// **Windows stayed green while the platform CI actually builds stopped
/// compiling.** A stub is how this crate has always prevented that.
#[cfg(not(windows))]
pub fn spool_with_config(
    _printer: &str,
    _pages: &[PageBitmap],
    _dry_run: DryRun,
    _output: Option<&std::path::Path>,
    _settings: DeviceSettings,
    _first_page_pt: (f64, f64),
    _config: Option<&PrinterConfiguration>,
) -> Result<SpoolReport, PrintError> {
    Err(PrintError::Unsupported)
}

/// Non-Windows twin of [`spool_sheets`].
///
/// Same rationale as [`spool_with_config`] above — see that doc comment for
/// why the gap mattered. This is the per-sheet entry point, so a shell that
/// prints a mixed-size job reaches it rather than [`spool_with_config`], and
/// it needs the twin for the same reason.
#[cfg(not(windows))]
pub fn spool_sheets(
    _printer: &str,
    _sheets: &[Sheet<'_>],
    _dry_run: DryRun,
    _output: Option<&std::path::Path>,
    _settings: DeviceSettings,
    _config: Option<&PrinterConfiguration>,
) -> Result<SpoolReport, PrintError> {
    Err(PrintError::Unsupported)
}
