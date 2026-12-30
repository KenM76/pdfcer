//! Where this machine keeps its fonts: fixed, well-known folders from the
//! environment, never a directory walk.

use std::path::PathBuf;

/// The user's home folder from `HOME`, else `USERPROFILE`; `None` when
/// neither is set to a non-empty value.
///
/// ```
/// if let Some(home) = pdfcer_host::home_dir() {
///     assert!(!home.as_os_str().is_empty());
/// }
/// ```
#[must_use]
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The operating system's font folders, in search order: the machine's,
/// then the user's. Folders are named, not checked; one may not exist.
/// Empty on a target with no known folder.
///
/// ```
/// let folders = pdfcer_host::system_font_folders();
/// assert!(folders.iter().all(|f| f.ends_with("Fonts") || cfg!(not(windows))));
/// ```
#[must_use]
pub fn system_font_folders() -> Vec<PathBuf> {
    folders()
}

#[cfg(windows)]
fn folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(win) = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")) {
        out.push(PathBuf::from(win).join("Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
    }
    out
}

#[cfg(target_os = "macos")]
fn folders() -> Vec<PathBuf> {
    let mut out = vec![
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/Library/Fonts"),
    ];
    if let Some(home) = home_dir() {
        out.push(home.join("Library/Fonts"));
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn folders() -> Vec<PathBuf> {
    let mut out = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = home_dir() {
        out.push(home.join(".local/share/fonts"));
        out.push(home.join(".fonts"));
    }
    out
}

#[cfg(not(any(windows, unix)))]
fn folders() -> Vec<PathBuf> {
    Vec::new()
}
