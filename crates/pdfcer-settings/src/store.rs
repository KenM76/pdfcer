//! Where the settings file lives: the portable folder, the platform directory, or a pinned directory.

use super::*;

/// Which of the two possible homes the settings file is actually using.
///
/// Surfaced rather than hidden because the operator's update procedure
/// differs between them — see the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoreKind {
    /// `<exe dir>/userdata/` — the intended, portable location. The
    /// operator keeps this folder across an update.
    Portable,
    /// The platform configuration directory, used because the portable
    /// location was not writable (a read-only share, `Program Files`
    /// without elevation). Survives a folder replace on its own, and is
    /// **not** portable — it does not travel with the program folder.
    PlatformFallback,
    /// The directory the host application supplied with
    /// [`set_store_dir`] (Android, where neither location below exists).
    HostSupplied,
    /// No writable location was found at all. Settings still load from
    /// defaults and the session works; saving will report why it cannot.
    None,
}

/// Where the settings file is, and how that was decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreLocation {
    /// The settings file's full path, absent only for [`StoreKind::None`].
    pub path: Option<PathBuf>,
    /// Which home this is.
    pub kind: StoreKind,
}

impl StoreLocation {
    /// The directory holding the settings file, if there is one.
    #[must_use]
    pub fn directory(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }
}

/// Decide where settings live, preferring the portable location.
///
/// Tries a directory supplied with [`set_store_dir`] first, then
/// `<exe dir>/userdata/`, and falls back to the platform
/// configuration directory only if that cannot be written. Returns
/// [`StoreKind::None`] when neither works, which is still a usable state:
/// defaults load, the session runs, and only [`Settings::save`] fails.
///
/// # Why writability is tested rather than assumed
///
/// `ARCHITECTURE.md` §6 requires pdfcer to run read-only-folder-clean, and
/// the failure this avoids is the one that only shows up in the field: a
/// program that assumes it can write beside itself works perfectly on the
/// developer's machine and fails the first time someone installs it under
/// `Program Files`. The probe is a create-and-remove of a temporary file,
/// which is the only test that answers the actual question — directory
/// permissions on Windows can permit `create_dir_all` and still refuse the
/// write.
#[must_use]
pub fn resolve_store() -> StoreLocation {
    // RESOLVED ONCE PER PROCESS, and that is a correctness property rather
    // than a performance one.
    //
    // The `pdfcer-gui` session's report (2026-08-13) found the write probe's
    // shared-filename race by way of its SHARPEST symptom: two callers in one
    // process DISAGREEING — the layout store resolving `Portable` while the
    // recent list resolved `PlatformFallback`, so two files meant to sit beside
    // each other did not.
    //
    // Fixing the probe makes that disagreement unlikely. Caching makes it
    // IMPOSSIBLE: every caller in a process now gets one answer by
    // construction, whatever the filesystem does underneath. That is the
    // difference between fixing an instance and closing the class, and it was
    // their suggestion — "a stronger property than making the probe reliable".
    //
    // It is also called at least three times per start-up (settings, layout,
    // recent list), each time doing filesystem work, so the saving is real; it
    // is simply not the reason.
    //
    // WHAT THIS DELIBERATELY GIVES UP: a directory that becomes writable
    // MID-RUN is not noticed. Accepted, because the inputs — `current_exe()`
    // and the platform env vars — do not meaningfully change within a process,
    // and because a store that moves under a running application is a worse
    // outcome than one that is stale. `store_in` remains the escape hatch for
    // an explicit directory (tests, and a future `--user-data-dir`), and it
    // does not consult this cache.
    host_dir::RESOLVED
        .get_or_init(resolve_store_uncached)
        .clone()
}

/// The uncached resolution [`resolve_store`] memoises. See its doc comment for
/// why the memoisation is a correctness property.
pub(super) fn resolve_store_uncached() -> StoreLocation {
    if let Some(dir) = host_dir::host_dir()
        && directory_is_writable(dir)
    {
        return StoreLocation {
            path: Some(dir.join(SETTINGS_FILE)),
            kind: StoreKind::HostSupplied,
        };
    }
    if let Some(dir) = portable_dir()
        && directory_is_writable(&dir)
    {
        return StoreLocation {
            path: Some(dir.join(SETTINGS_FILE)),
            kind: StoreKind::Portable,
        };
    }
    if let Some(dir) = platform_dir()
        && directory_is_writable(&dir)
    {
        return StoreLocation {
            path: Some(dir.join(SETTINGS_FILE)),
            kind: StoreKind::PlatformFallback,
        };
    }
    StoreLocation {
        path: None,
        kind: StoreKind::None,
    }
}

/// A store rooted at an explicit directory — for tests and for a future
/// `--user-data-dir` override.
#[must_use]
pub fn store_in(dir: &Path) -> StoreLocation {
    StoreLocation {
        path: Some(dir.join(SETTINGS_FILE)),
        kind: StoreKind::Portable,
    }
}

/// `<directory of the running executable>/userdata`.
pub(super) fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(USER_STATE_DIR))
}

/// The platform configuration directory, without a `dirs`-style
/// dependency.
///
/// Three environment variables cover the three supported platforms, and
/// each is the one the platform's own convention names. Doing this by hand
/// rather than adding a crate keeps a dependency out of `pdfcer-core` for
/// roughly fifteen lines of logic — and this path is the *fallback*, so it
/// is exercised rarely and must stay simple enough to reason about
/// without running it.
pub(super) fn platform_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }?;
    Some(base.join("pdfcer"))
}

/// Whether `dir` can actually be written to, creating it if necessary.
pub(super) fn directory_is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    // THE PROBE NAME MUST BE UNIQUE PER CALL.
    //
    // Until 2026-08-13 this was the fixed name `.pdfcer-write-probe`, shared by
    // every caller in every thread and every process. One caller's
    // `remove_file` races another's `write` on the same path, the `write`
    // fails, and this function answers `false` FOR A DIRECTORY THAT IS PLAINLY
    // WRITABLE.
    //
    // Measured by the `pdfcer-gui` session, which reported it: 8 threads x 2,000
    // iterations against one writable temp directory produced **1,223 false
    // negatives in 16,000 calls, ~7.6 %**. Not a rare interleaving.
    //
    // WHY A FALSE `false` IS WORSE THAN AN ERROR. `resolve_store` uses this to
    // choose between the PORTABLE directory beside the executable and the
    // PLATFORM FALLBACK. A spurious `false` does not surface as a failure — it
    // produces a different, valid-looking answer, silently relocating
    // settings, layout and the recent list to the platform config directory.
    // `package-portable.py`'s `BUILD-INFO.txt` tells the operator to "replace
    // the binaries but KEEP `userdata/`", which is only true if the portable
    // directory was the one chosen.
    //
    // The sharper failure, and how they found it: TWO CALLERS IN ONE PROCESS
    // DISAGREEING — the layout store resolving `Portable` while the recent list
    // resolves `PlatformFallback`, so two files meant to sit beside each other
    // do not.
    //
    // Process id AND a counter, because neither alone suffices: two processes
    // share a counter's starting value, and one process's threads share its
    // pid. Needs no dependency.
    //
    // A leftover probe from a killed process is now named distinctly and is
    // therefore harmless, where a stale `.pdfcer-write-probe` was a name the
    // next run would collide with.
    static PROBE_SEQ: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    let probe = dir.join(format!(
        ".pdfcer-write-probe.{}.{}",
        std::process::id(),
        PROBE_SEQ.fetch_add(1, core::sync::atomic::Ordering::Relaxed)
    ));
    if std::fs::write(&probe, b"").is_err() {
        return false;
    }
    // A failure to clean up does not make the directory unwritable — the
    // write already proved the point.
    let _ = std::fs::remove_file(&probe);
    true
}
