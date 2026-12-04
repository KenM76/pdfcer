//! Opening an add-on file that was looked at without following a link, so
//! that the open cannot follow one either (request X174).
//!
//! A look ([`OcrModel::plain_file`](crate::addons::OcrModel::plain_file))
//! and an open are two calls; the path can be swapped for a link between
//! them. [`open_seen`] binds the open to the look:
//!
//! - **Unix:** the opened handle must be the device and inode the look saw.
//!   That also catches a folder on the way swapped for a link.
//! - **Windows:** the last name is opened with `FILE_FLAG_OPEN_REPARSE_POINT`,
//!   so a symbolic link or junction there is opened itself and refused. A
//!   cloud placeholder (OneDrive, Dropbox) is a reparse point but not a
//!   link, and is read: the name is pinned by that first handle (it does not
//!   share delete, so nothing can rename or replace the file) while a second,
//!   ordinary open lets the sync client supply the bytes.
//!
//! **Remaining Windows gap:** a folder on the way swapped for a junction
//! between the look and the open is still followed. std has no stable file
//! index to compare, and this crate uses no `unsafe`. The manifest's SHA-256
//! still decides whether a listed file's bytes are accepted.

use std::fs::{File, Metadata, OpenOptions};
use std::path::Path;

use crate::addons::VerifyError;

#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 0x1;
#[cfg(windows)]
const FILE_SHARE_WRITE: u32 = 0x2;

/// Open `path` for reading, which a look without following a link found to
/// be the plain file `seen`, and refuse it unless the handle is still that
/// file.
///
/// With `exclusive`, others may only read the file while the handle is open
/// (on Windows writes, renames and deletes fail); otherwise they may also
/// write it.
///
/// # Errors
///
/// [`VerifyError::Changed`] when the opened handle is a link, not a plain
/// file, or (Unix) not the file the look saw; [`VerifyError::Unreadable`]
/// when the path cannot be opened.
pub fn open_seen(path: &Path, seen: &Metadata, exclusive: bool) -> Result<File, VerifyError> {
    let unreadable = |e: std::io::Error| VerifyError::Unreadable {
        path: path.to_path_buf(),
        reason: e.to_string(),
    };
    let changed = || VerifyError::Changed {
        path: path.to_path_buf(),
    };
    let file = options(exclusive, true).open(path).map_err(unreadable)?;
    let opened = file.metadata().map_err(unreadable)?;
    if !same_plain_file(seen, &opened) {
        return Err(changed());
    }
    reopen_placeholder(path, file, &opened, exclusive).map_err(unreadable)
}

/// The read options: no delete sharing on Windows (so the name stays put),
/// write sharing unless `exclusive`, and the open-the-link flag when
/// `unfollowed`.
fn options(exclusive: bool, unfollowed: bool) -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let share = if exclusive {
            FILE_SHARE_READ
        } else {
            FILE_SHARE_READ | FILE_SHARE_WRITE
        };
        options.share_mode(share);
        if unfollowed {
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
    }
    #[cfg(not(windows))]
    let _ = (exclusive, unfollowed);
    options
}

/// Whether the handle's metadata `opened` is still the plain file `seen`
/// (from `symlink_metadata`) described. On Windows std reports a name
/// surrogate (symbolic link, junction, mount point) as a link, not a file;
/// a cloud placeholder stays a file.
fn same_plain_file(seen: &Metadata, opened: &Metadata) -> bool {
    if !opened.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        (seen.dev(), seen.ino()) == (opened.dev(), opened.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = seen;
        true
    }
}

/// On Windows, a plain file that is still a reparse point (a cloud
/// placeholder) is read through a second, ordinary open while `pin` keeps
/// its name in place; anything else is read through `pin`.
fn reopen_placeholder(
    path: &Path,
    pin: File,
    opened: &Metadata,
    exclusive: bool,
) -> std::io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        if opened.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            let file = options(exclusive, false).open(path)?;
            drop(pin);
            return Ok(file);
        }
    }
    let _ = (path, opened, exclusive);
    Ok(pin)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pdfcer-plain-open-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn link_file(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, link).is_ok();
        #[cfg(windows)]
        return std::os::windows::fs::symlink_file(target, link).is_ok();
        #[cfg(not(any(unix, windows)))]
        false
    }

    #[test]
    fn a_plain_file_opens_and_reads() {
        let dir = scratch("plain");
        let file = dir.join("f.bin");
        std::fs::write(&file, b"abc").unwrap();
        let seen = std::fs::symlink_metadata(&file).unwrap();
        let mut f = open_seen(&file, &seen, false).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut f, &mut s).unwrap();
        assert_eq!(s, "abc");
    }

    #[test]
    fn a_file_swapped_for_a_link_after_the_look_is_refused() {
        let dir = scratch("swap");
        let away = dir.join("away.bin");
        std::fs::write(&away, b"abc").unwrap();
        let file = dir.join("f.bin");
        std::fs::write(&file, b"abc").unwrap();
        let seen = std::fs::symlink_metadata(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        if !link_file(&away, &file) {
            return;
        }
        assert!(
            matches!(
                open_seen(&file, &seen, false),
                Err(VerifyError::Changed { .. })
            ),
            "a link to a same-size plain file was opened"
        );
    }
}
