//! A model's listed files, hashed through handles that stay open while the
//! engine loads them (requests X174, X175; decision 184).
//!
//! The check and the load must see the same bytes. [`OcrModel::hold_verified`]
//! hashes each listed file through a handle and keeps it open:
//!
//! - **Windows:** with `exclusive`, the handles share reading only, so the
//!   files cannot be written, renamed or deleted, and a later open by path
//!   reads the hashed bytes.
//! - **Unix:** nothing stops a write or a rename, so [`HeldFiles::recheck`],
//!   called after the load, refuses a path that no longer names the held
//!   file or a file whose change time moved.
//!
//! [`HeldFiles::read`] reads a file's bytes through its handle and hashes
//! them again, so bytes taken from it are the listed bytes on every platform.

use std::fs::{File, Metadata};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::PathBuf;

use crate::addons::{
    MAX_VERIFY_FILE_BYTES, OcrModel, VerifyError, check_digest, check_opened, open_seen,
};

/// One listed file and its open handle.
#[derive(Debug)]
struct Held {
    rel: String,
    path: PathBuf,
    file: File,
    seen: Metadata,
    sha256: [u8; 32],
}

/// The listed files of one model, hashed, with their handles open; see the
/// module docs. Dropping it closes the handles.
#[derive(Debug, Default)]
pub struct HeldFiles {
    files: Vec<Held>,
}

impl OcrModel {
    /// The files in `required` (manifest paths) the manifest does not list
    /// with a SHA-256; all of them when there is no manifest.
    #[must_use]
    pub fn unlisted<'a>(&self, required: &[&'a str]) -> Vec<&'a str> {
        let listed = self.manifest.as_ref().map_or(&[][..], |m| &m.files[..]);
        required
            .iter()
            .copied()
            .filter(|f| !listed.iter().any(|d| d.file == *f))
            .collect()
    }

    /// Hash every listed file as [`Self::verify_within`] does, keeping each
    /// handle open. With `exclusive`, others may only read the files while
    /// they are held (Windows).
    ///
    /// # Errors
    ///
    /// As [`Self::verify_within`].
    pub fn hold_verified(
        &self,
        budget: &mut u64,
        exclusive: bool,
    ) -> Result<HeldFiles, VerifyError> {
        let listed = self.manifest.as_ref().map_or(&[][..], |m| &m.files[..]);
        let mut files = Vec::with_capacity(listed.len());
        for digest in listed {
            let (path, seen) = self.plain_file(&digest.file)?;
            let len = seen.len();
            let limit = MAX_VERIFY_FILE_BYTES.min(*budget);
            if len > limit {
                return Err(VerifyError::TooLarge { path, len, limit });
            }
            *budget = budget.saturating_sub(len);
            let mut file = open_seen(&path, &seen, exclusive)?;
            check_opened(&path, &mut file, len, &digest.sha256)?;
            files.push(Held {
                rel: digest.file.clone(),
                path,
                file,
                seen,
                sha256: digest.sha256,
            });
        }
        Ok(HeldFiles { files })
    }
}

impl HeldFiles {
    /// How many files are held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether none are.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The bytes of the held file `rel` (a manifest path), read through its
    /// handle from the start and hashed again.
    ///
    /// # Errors
    ///
    /// [`VerifyError::NotAFile`] when `rel` is not held,
    /// [`VerifyError::Unreadable`] on a read error, [`VerifyError::Changed`]
    /// when the length differs from the one hashed, [`VerifyError::Mismatch`]
    /// when the bytes no longer match.
    pub fn read(&mut self, rel: &str) -> Result<Vec<u8>, VerifyError> {
        let Some(held) = self.files.iter_mut().find(|h| h.rel == rel) else {
            return Err(VerifyError::NotAFile { path: rel.into() });
        };
        let path = &held.path;
        let unreadable = |e: std::io::Error| VerifyError::Unreadable {
            path: path.clone(),
            reason: e.to_string(),
        };
        let len = held.seen.len();
        held.file.seek(SeekFrom::Start(0)).map_err(unreadable)?;
        let mut bytes = Vec::new();
        (&held.file)
            .take(len.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(unreadable)?;
        if u64::try_from(bytes.len()).ok() != Some(len) {
            return Err(VerifyError::Changed { path: path.clone() });
        }
        check_digest(path, &mut &bytes[..], &held.sha256)?;
        Ok(bytes)
    }

    /// Refuse when a held file's path no longer names the held, unchanged
    /// file: looked at again without following a link, it must be a plain
    /// file of the size hashed, and (Unix) the held file's device, inode and
    /// change time must be the ones seen before hashing.
    ///
    /// # Errors
    ///
    /// [`VerifyError::Changed`] naming the first file that moved.
    pub fn recheck(&self) -> Result<(), VerifyError> {
        for held in &self.files {
            let changed = || VerifyError::Changed {
                path: held.path.clone(),
            };
            let now = std::fs::symlink_metadata(&held.path).map_err(|_| changed())?;
            let opened = held.file.metadata().map_err(|_| changed())?;
            if !now.is_file()
                || now.len() != held.seen.len()
                || !unchanged(&held.seen, &now, &opened)
            {
                return Err(changed());
            }
        }
        Ok(())
    }

    /// The open handles, for a caller that only needs them held.
    #[must_use]
    pub fn into_files(self) -> Vec<File> {
        self.files.into_iter().map(|h| h.file).collect()
    }
}

/// Unix: the path `now` and the handle `opened` are still the file `seen`,
/// with its change time. Elsewhere the handle's sharing mode keeps it so.
fn unchanged(seen: &Metadata, now: &Metadata, opened: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let id = |m: &Metadata| (m.dev(), m.ino(), m.ctime(), m.ctime_nsec());
        id(seen) == id(now) && id(seen) == id(opened)
    }
    #[cfg(not(unix))]
    {
        let _ = (seen, now, opened);
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::addons::discover_ocr_models;

    /// SHA-256("abc").
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A one-model root whose manifest lists `f.bin` ("abc") and names
    /// `g.bin`, which it does not list.
    fn model(tag: &str) -> OcrModel {
        let r = std::env::temp_dir().join(format!("pdfcer-held-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let dir = r.join("m");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(crate::addons::MANIFEST_FILE),
            format!("name = m\nengine = ocrs\nsha256 = f.bin {ABC}\n"),
        )
        .unwrap();
        std::fs::write(dir.join("f.bin"), b"abc").unwrap();
        discover_ocr_models(&[r]).models.remove(0)
    }

    #[test]
    fn unlisted_names_what_the_manifest_has_no_digest_for() {
        let m = model("unlisted");
        assert_eq!(m.unlisted(&["f.bin", "g.bin"]), ["g.bin"]);
        let bare = OcrModel {
            manifest: None,
            ..m
        };
        assert_eq!(bare.unlisted(&["f.bin"]), ["f.bin"]);
    }

    // X175 (b): the bytes handed on are the hashed bytes.
    #[test]
    fn read_gives_the_hashed_bytes_and_refuses_changed_ones() {
        let m = model("read");
        let mut held = m.hold_verified(&mut { u64::MAX }, false).unwrap();
        assert_eq!(held.read("f.bin").unwrap(), b"abc");
        std::fs::write(m.folder.join("f.bin"), b"abd").unwrap();
        assert!(matches!(
            held.read("f.bin"),
            Err(VerifyError::Mismatch { .. })
        ));
    }

    // X175 (b): a file replaced after the hash is caught before use.
    #[test]
    fn a_file_replaced_while_held_is_refused_or_cannot_be_replaced() {
        let m = model("replace");
        let held = m.hold_verified(&mut { u64::MAX }, true).unwrap();
        held.recheck().unwrap();
        let file = m.folder.join("f.bin");
        let other = m.folder.join("other.bin");
        std::fs::write(&other, b"abd").unwrap();
        let renamed = std::fs::rename(&other, &file).is_ok();
        // Windows: the held handle shares no delete, so the rename fails.
        assert_eq!(renamed, !cfg!(windows));
        if renamed {
            assert!(matches!(held.recheck(), Err(VerifyError::Changed { .. })));
        }
    }
}
