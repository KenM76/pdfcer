//! The error type of every printing operation.

use super::*;

/// Why the print system could not be queried.
///
/// **Not `cfg(windows)`, and that is load-bearing rather than tidy.** Every
/// non-Windows stub in this file returns `Result<_, PrintError>` — that is
/// how they say "printing is a Windows capability in this release" in the
/// type system rather than by refusing to compile. Gating the enum meant
/// those stubs referenced a type that did not exist, so `pdfcer-print` did
/// not build for **any** non-Windows target, including the `wasm32` one the
/// future web shell depends on.
///
/// The variants carry only `u32` and `String`, never a Win32 handle, so
/// there is nothing platform-specific to gate in the first place. What is
/// Windows-only is the code that *constructs* them, and that is still gated
/// individually.
#[derive(Debug, Clone)]
pub enum PrintError {
    /// `EnumPrinters` failed. Carries the Win32 error code, because
    /// "could not list printers" without one is unactionable.
    Enumerate(u32),
    /// A printer name did not resolve to a device. Carries the name,
    /// because the overwhelmingly common cause is a typo and a generic
    /// failure leaves the operator nothing to compare against.
    OpenDevice(String),
    /// The driver reported a resolution of zero, which is malformed.
    /// Named rather than worked around: dividing by it would produce
    /// infinities that reach the placement math and emerge as a blank
    /// page with no explanation.
    NoResolution(String),
    /// `CreateDC` returned no device context for a printer that
    /// enumerated. Distinct from [`PrintError::OpenDevice`]: the name
    /// resolved and the DEVICE still refused, which usually means a
    /// driver problem rather than a typo, and sends the operator
    /// somewhere different.
    DeviceContext {
        /// The printer that refused.
        printer: String,
    },
    /// `StartDoc` failed. **No job exists**, so nothing is queued and
    /// nothing needs cancelling.
    JobStart {
        /// The printer that refused the job.
        printer: String,
    },
    /// `StartPage` failed part-way through a job. The job is aborted.
    PageStart,
    /// `ResetDC` failed part-way through a job — the driver refused a
    /// mid-job change of orientation or paper. The job is aborted.
    ///
    /// An error rather than a degradation, deliberately: continuing
    /// would print every remaining sheet in the previous setup, which is
    /// silently-wrong output, and silently-wrong output is the failure
    /// mode this crate's whole settings path was rebuilt to remove.
    SheetSetup,
    /// `EndPage` failed part-way through a job. The job is aborted.
    PageEnd,
    /// `EndDoc` failed. The job may or may not have reached the device —
    /// stated as the uncertainty it is, because claiming either would be
    /// a guess about a queue this process no longer controls.
    JobEnd,
    /// `StretchDIBits` drew nothing.
    Blit,
    /// GDI did not accept or did not play a page's metafile.
    Metafile,
    /// A page's pixel dimensions exceed what GDI accepts.
    PageTooLarge,
    /// `DocumentProperties` would not report a device's own settings.
    ///
    /// Distinct from [`PrintError::OpenDevice`]: the printer resolved
    /// and the SPOOLER declined to describe it, which is what a
    /// disconnected network printer does. A job can still be sent — see
    /// [`SettingsSource::Synthesised`] for what is lost when it is.
    DriverSettings {
        /// The printer whose settings could not be read.
        printer: String,
    },
    /// A [`PrinterConfiguration`] was not usable. Carries the specific
    /// reason rather than a generic parse failure, because the reasons
    /// send an operator somewhere different — see [`ConfigurationError`].
    Configuration(ConfigurationError),
    /// The driver does not offer requested finishing, or the platform's
    /// print settings cannot express it. One line per request, naming it.
    FinishingRefused {
        /// The printer asked.
        printer: String,
        /// What was refused, and why.
        refused: Vec<String>,
    },
    /// The driver's PrintTicket provider failed.
    PrintTicket {
        /// The printer whose provider failed.
        printer: String,
        /// The provider's own message.
        detail: String,
    },
    /// Printing is not available on this platform.
    Unsupported,
}

impl From<ConfigurationError> for PrintError {
    fn from(err: ConfigurationError) -> Self {
        Self::Configuration(err)
    }
}

/// Not derived, because [`PrintError`] predates it and hand-rolls
/// [`fmt::Display`]; and not omitted, because a public error type that
/// does not implement [`std::error::Error`] cannot be boxed, cannot be a
/// `source()`, and does not compose with `?` in a caller that uses
/// `Box<dyn Error>` — Rust API Guidelines `C-GOOD-ERR`. It was missing
/// from this crate's only error type until 2026-08-18; `ImpositionError`
/// in the sibling module has had it all along via `thiserror`, so the
/// two halves of one crate disagreed about whether their errors were
/// errors.
impl std::error::Error for PrintError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Configuration(err) => Some(err),
            _ => None,
        }
    }
}

// Un-gated for the same reason as the enum: a non-Windows caller that gets
// `PrintError::Unsupported` back must be able to PRINT it, and an error type
// whose Display exists on only one platform is not a usable error type.
impl fmt::Display for PrintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Enumerate(code) => write!(
                f,
                "the Windows print spooler could not be queried (error {code}) — \
                 the Print Spooler service may be stopped"
            ),
            Self::OpenDevice(name) => write!(
                f,
                "no printer named {name:?} — run `pdfcer list-printers` to see \
                 the names this machine knows"
            ),
            Self::DeviceContext { printer } => write!(
                f,
                "the printer {printer:?} was found but its driver would not open a device; this is usually a driver problem rather than a wrong name"
            ),
            Self::JobStart { printer } => write!(
                f,
                "{printer:?} refused the print job. Nothing was queued, so there is nothing to cancel"
            ),
            Self::PageStart => write!(f, "the printer refused a page; the job was cancelled"),
            Self::SheetSetup => write!(
                f,
                "the printer refused to change orientation or paper part-way through the job; \
                 the job was cancelled rather than printing the rest the wrong way up"
            ),
            Self::PageEnd => write!(f, "a page failed to finish; the job was cancelled"),
            Self::JobEnd => write!(
                f,
                "the job did not close cleanly. Some pages may already have reached the printer — check the queue rather than reprinting blind"
            ),
            Self::Blit => write!(f, "the page image could not be drawn to the printer"),
            Self::Metafile => write!(
                f,
                "the page could not be drawn to the printer as vector graphics; try --print-as-image"
            ),
            Self::Unsupported => write!(
                f,
                "printing is not available on this platform in this release"
            ),
            Self::PageTooLarge => write!(
                f,
                "the page is too large in pixels for the print system; try a lower resolution"
            ),
            Self::NoResolution(name) => write!(
                f,
                "the driver for {name:?} reports a resolution of zero dots per inch, \
                 which pdfcer cannot lay a page out against"
            ),
            Self::DriverSettings { printer } => write!(
                f,
                "the spooler would not report {printer:?}'s own settings, so pdfcer cannot \
                 start from them — a disconnected network printer does this. The job can \
                 still be sent, but only the settings pdfcer sets itself will apply"
            ),
            Self::Configuration(err) => write!(f, "{err}"),
            Self::FinishingRefused { printer, refused } => {
                write!(f, "{printer:?} does not offer: {}", refused.join("; "))
            }
            Self::PrintTicket { printer, detail } => {
                write!(
                    f,
                    "{printer:?}'s driver refused a print-settings request: {detail}"
                )
            }
        }
    }
}
