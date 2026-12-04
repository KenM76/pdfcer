//! OCR model add-ons: discovery and verification (decision 182).
//!
//! An add-on is a folder holding one engine's data files, or an engine
//! program (decision 184), plus a [`MANIFEST_FILE`]. Installing is dropping the folder under a search root;
//! uninstalling is deleting it. There is no registry and no other state.
//!
//! The caller supplies the search roots in priority order; this module never
//! reads a settings file and never touches the network. It reads directory
//! listings and manifests; model bytes are read only by
//! [`OcrModel::verify`].
//!
//! Add-on folders are untrusted. Below a root, a symbolic link or junction
//! (to a folder, a manifest or a listed file) is never followed: discovery
//! skips it with [`DiscoveryNote::Link`] and verification refuses it.
//! Listings, folders, models and hashed bytes are each capped.
//!
//! A folder named after an in-process engine (`ocrs`, `ocrcer`, `paddle`)
//! directly under a root, with no manifest, is a *bare* model of that engine
//! named after it. A program is never bare: running one needs a manifest with
//! its hash.

use std::collections::HashSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use sha2::Digest as _;

pub use crate::plain_open::open_seen;

pub use super::addon_manifest::MANIFEST_FILE;
use super::addon_manifest::{AddonKind, ManifestError, OcrModelManifest, parse_manifest_bytes};

/// Folder names that are a bare model of the engine of the same name.
pub const BARE_ENGINE_FOLDERS: [&str; 3] = ["ocrs", "ocrcer", "paddle"];

/// Folder levels below a root searched for add-ons (`ARCHITECTURE.md` §10).
pub const MAX_ADDON_DEPTH: usize = 3;

/// Ceiling on folders visited across all roots.
pub const MAX_FOLDERS_VISITED: usize = 2_000;

/// Ceiling on models registered across all roots.
pub const MAX_MODELS: usize = 256;

/// Ceiling on entries read from one folder listing.
pub const MAX_ENTRIES_PER_FOLDER: usize = 10_000;

/// Ceiling on folder entries read across all roots.
pub const MAX_ENTRIES_READ: usize = 100_000;

/// Largest single file [`OcrModel::verify`] hashes: 1 GiB.
pub const MAX_VERIFY_FILE_BYTES: u64 = 1 << 30;

/// Bytes one [`OcrModel::verify`] call hashes at most, across its files:
/// 4 GiB.
pub const MAX_VERIFY_BYTES: u64 = 4 << 30;

/// One discovered model folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrModel {
    /// Unique id: the manifest's `name`, or the engine for a bare folder.
    pub name: String,
    /// The engine token.
    pub engine: String,
    /// The model folder.
    pub folder: PathBuf,
    /// The search root it was found under.
    pub root: PathBuf,
    /// The manifest; `None` for a bare engine folder.
    pub manifest: Option<OcrModelManifest>,
}

impl OcrModel {
    /// The manifest's label, if any.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        self.manifest.as_ref().and_then(|m| m.label.as_deref())
    }

    /// The manifest's language tags; empty when unstated.
    #[must_use]
    pub fn languages(&self) -> &[String] {
        self.manifest.as_ref().map_or(&[], |m| &m.languages)
    }

    /// The manifest's licence, if stated.
    #[must_use]
    pub fn licence(&self) -> Option<&str> {
        self.manifest.as_ref().and_then(|m| m.licence.as_deref())
    }

    /// `data`, or `program` for an add-on carrying an engine executable.
    /// A bare folder is `data`.
    #[must_use]
    pub fn kind(&self) -> AddonKind {
        self.manifest.as_ref().map_or(AddonKind::Data, |m| m.kind)
    }

    /// The program's file name, for a `program` add-on.
    #[must_use]
    pub fn program(&self) -> Option<&str> {
        self.manifest.as_ref().and_then(|m| m.program.as_deref())
    }

    /// `rel` (a manifest path, `/`-separated) under the model folder.
    #[must_use]
    pub fn file_path(&self, rel: &str) -> PathBuf {
        rel.split('/').fold(self.folder.clone(), |p, c| p.join(c))
    }

    /// Whether every file in `required` (relative to the folder,
    /// `/`-separated) is a plain file reached without a link
    /// ([`Self::plain_file`]).
    #[must_use]
    pub fn has_files(&self, required: &[&str]) -> bool {
        required.iter().all(|f| self.plain_file(f).is_ok())
    }

    /// `rel` (a manifest path, `/`-separated) under the model folder, and
    /// its metadata, when it is a plain file and neither it nor any folder
    /// between it and the model folder is a symbolic link or junction. The
    /// model folder itself may be one.
    ///
    /// # Errors
    ///
    /// [`VerifyError::Link`] for a link on the way, [`VerifyError::NotAFile`]
    /// for anything else that is not a plain file (a folder, a device, a
    /// FIFO), [`VerifyError::Unreadable`] when a component cannot be looked
    /// at.
    pub fn plain_file(&self, rel: &str) -> Result<(PathBuf, std::fs::Metadata), VerifyError> {
        let mut path = self.folder.clone();
        let mut parts = rel.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            let meta = std::fs::symlink_metadata(&path).map_err(|e| unreadable(&path, &e))?;
            if is_link(&meta) {
                return Err(VerifyError::Link { path });
            }
            let last = parts.peek().is_none();
            if last && meta.is_file() {
                return Ok((path, meta));
            }
            if last || !meta.is_dir() {
                return Err(VerifyError::NotAFile { path });
            }
        }
        Err(VerifyError::NotAFile { path })
    }

    /// Check every `sha256` line of the manifest against the file on disk,
    /// within [`MAX_VERIFY_BYTES`]. Returns how many files were checked (0
    /// for a bare folder or a manifest without digests).
    ///
    /// # Errors
    ///
    /// [`VerifyError`] for the first file that is refused, unreadable or
    /// does not match.
    pub fn verify(&self) -> Result<usize, VerifyError> {
        let mut budget = MAX_VERIFY_BYTES;
        self.verify_within(&mut budget)
    }

    /// [`Self::verify`], hashing at most `budget` bytes; `budget` is reduced
    /// by each file's size, so one budget can span several models.
    ///
    /// Each file is looked at without following a link
    /// ([`Self::plain_file`]), refused over [`MAX_VERIFY_FILE_BYTES`] or the
    /// budget, then opened without following a link ([`open_seen`]); the
    /// handle must still be that plain file of the size seen, and exactly
    /// that many bytes must be read. A path swapped for another plain file
    /// of the same size between the look and the open is not caught on
    /// Windows: the digest then decides.
    ///
    /// # Errors
    ///
    /// As [`Self::verify`], plus [`VerifyError::TooLarge`] and
    /// [`VerifyError::Changed`].
    pub fn verify_within(&self, budget: &mut u64) -> Result<usize, VerifyError> {
        let Some(manifest) = &self.manifest else {
            return Ok(0);
        };
        for digest in &manifest.files {
            let (path, seen) = self.plain_file(&digest.file)?;
            let len = seen.len();
            let limit = MAX_VERIFY_FILE_BYTES.min(*budget);
            if len > limit {
                return Err(VerifyError::TooLarge { path, len, limit });
            }
            *budget = budget.saturating_sub(len);
            let mut file = open_seen(&path, &seen, false)?;
            check_opened(&path, &mut file, len, &digest.sha256)?;
        }
        Ok(manifest.files.len())
    }
}

/// Hash the opened `file`, which must still be a plain file of `len` bytes
/// (at most [`MAX_VERIFY_FILE_BYTES`]), reading exactly `len` bytes, and
/// compare it with `expected`. `path` only names the file in an error. For a
/// shell that keeps the handle open while the file is used (decision 184):
/// look first with [`OcrModel::plain_file`], open, then call this.
///
/// # Errors
///
/// [`VerifyError::Changed`] when the handle is not a plain file of `len`
/// bytes or yields a different count, [`VerifyError::TooLarge`] over the
/// per-file limit, [`VerifyError::Unreadable`] on a read error,
/// [`VerifyError::Mismatch`] when the digest differs.
pub fn check_opened(
    path: &Path,
    file: &mut std::fs::File,
    len: u64,
    expected: &[u8; 32],
) -> Result<(), VerifyError> {
    if len > MAX_VERIFY_FILE_BYTES {
        return Err(VerifyError::TooLarge {
            path: path.to_path_buf(),
            len,
            limit: MAX_VERIFY_FILE_BYTES,
        });
    }
    let opened = file.metadata().map_err(|e| unreadable(path, &e))?;
    let changed = || VerifyError::Changed {
        path: path.to_path_buf(),
    };
    if !opened.is_file() || opened.len() != len {
        return Err(changed());
    }
    let (actual, read) = hash_counted(path, &mut file.take(len.saturating_add(1)))?;
    if read != len {
        return Err(changed());
    }
    compare(path, &actual, expected)
}

/// Whether `meta` (from `symlink_metadata`) is a link. On Windows std
/// reports junctions and mount points (name-surrogate reparse points) here
/// too, but not cloud placeholders, so a synced add-on folder still loads.
fn is_link(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Why [`OcrModel::verify`] refused a model.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VerifyError {
    /// A listed file could not be read.
    #[error("{}: {reason}", path.display())]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The I/O error, as text.
        reason: String,
    },
    /// A listed file, or a folder on the way to it inside the add-on, is a
    /// symbolic link or junction.
    #[error("{}: is a link; add-on files are not read through links", path.display())]
    Link {
        /// The link.
        path: PathBuf,
    },
    /// A listed path is not a plain file (a folder, device or pipe), or a
    /// component on the way to it is not a folder.
    #[error("{}: is not a plain file", path.display())]
    NotAFile {
        /// The path.
        path: PathBuf,
    },
    /// A listed file is larger than the per-file limit or what is left of
    /// the call's byte budget.
    #[error("{}: {len} bytes, over the {limit}-byte limit for checking", path.display())]
    TooLarge {
        /// The file.
        path: PathBuf,
        /// Its size.
        len: u64,
        /// The limit it exceeded.
        limit: u64,
    },
    /// A listed file changed between being looked at and being read: the
    /// opened handle is not a plain file of the size seen, or a different
    /// number of bytes was read.
    #[error("{}: changed while it was being checked", path.display())]
    Changed {
        /// The file.
        path: PathBuf,
    },
    /// A listed file's SHA-256 differs from the manifest's.
    #[error("{}: SHA-256 is {actual}, the manifest says {expected}", path.display())]
    Mismatch {
        /// The file.
        path: PathBuf,
        /// Manifest value, lower-case hex.
        expected: String,
        /// Computed value, lower-case hex.
        actual: String,
    },
}

fn unreadable(path: &Path, e: &std::io::Error) -> VerifyError {
    VerifyError::Unreadable {
        path: path.to_path_buf(),
        reason: e.to_string(),
    }
}

/// Hash everything `reader` yields and compare it with `expected`. `path`
/// only names the file in the error. A shell that must keep the file open
/// while it is used (decision 184) opens it itself and passes the handle.
///
/// # Errors
///
/// [`VerifyError::Unreadable`] on a read error, [`VerifyError::Mismatch`]
/// when the digest differs.
pub fn check_digest(
    path: &Path,
    reader: &mut impl std::io::Read,
    expected: &[u8; 32],
) -> Result<(), VerifyError> {
    let (actual, _) = hash_counted(path, reader)?;
    compare(path, &actual, expected)
}

/// SHA-256 of everything `reader` yields, and how many bytes that was.
fn hash_counted(
    path: &Path,
    reader: &mut impl std::io::Read,
) -> Result<([u8; 32], u64), VerifyError> {
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut count = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| unreadable(path, &e))?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
        count = count.saturating_add(n as u64);
    }
    Ok((hasher.finalize().into(), count))
}

fn compare(path: &Path, actual: &[u8; 32], expected: &[u8; 32]) -> Result<(), VerifyError> {
    if actual == expected {
        return Ok(());
    }
    Err(VerifyError::Mismatch {
        path: path.to_path_buf(),
        expected: super::addon_manifest::to_hex(expected),
        actual: super::addon_manifest::to_hex(actual),
    })
}

/// Something discovery skipped or chose; each is a line a shell should show.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DiscoveryNote {
    /// A search root does not exist or is not a folder.
    #[error("OCR model folder {} does not exist", .0.display())]
    RootMissing(PathBuf),
    /// A folder's manifest did not parse; the folder was skipped.
    #[error("skipped {}: {MANIFEST_FILE}: {error}", folder.display())]
    BadManifest {
        /// The add-on folder.
        folder: PathBuf,
        /// Why.
        error: ManifestError,
    },
    /// A folder or manifest could not be read; it was skipped.
    #[error("skipped {}: {reason}", path.display())]
    Unreadable {
        /// The path.
        path: PathBuf,
        /// The I/O error, as text.
        reason: String,
    },
    /// A second model with an already-seen name; the first one wins.
    #[error("OCR model `{name}` in {} is shadowed by the one in {}", ignored.display(), kept.display())]
    Shadowed {
        /// The shared name.
        name: String,
        /// The folder in use.
        kept: PathBuf,
        /// The folder ignored.
        ignored: PathBuf,
    },
    /// A manifest carries keys this build does not know; they were ignored.
    #[error("{}: ignored unknown manifest key(s): {}", folder.display(), keys.join(", "))]
    UnknownKeys {
        /// The add-on folder.
        folder: PathBuf,
        /// The keys.
        keys: Vec<String>,
    },
    /// A symbolic link or junction below a root (to a folder or a
    /// manifest); it was not followed.
    #[error("skipped {}: links below an OCR model folder are not followed", .0.display())]
    Link(PathBuf),
    /// A ceiling stopped the walk, or cut one folder's listing short.
    #[error("stopped searching for OCR models at {}: {limit}", at.display())]
    Ceiling {
        /// Where it stopped.
        at: PathBuf,
        /// Which ceiling.
        limit: String,
    },
}

/// What [`discover_ocr_models`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OcrModelDiscovery {
    /// Models in priority order: root order, then sorted folder order.
    pub models: Vec<OcrModel>,
    /// Everything skipped or shadowed, in walk order.
    pub notes: Vec<DiscoveryNote>,
}

/// The result of [`OcrModelDiscovery::for_engine`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineMatch<'a> {
    /// The first model of the engine holding every required file.
    pub chosen: Option<&'a OcrModel>,
    /// Earlier models of the engine passed over for lacking a required file.
    pub incomplete: Vec<&'a OcrModel>,
}

impl OcrModelDiscovery {
    /// The model named `name`.
    #[must_use]
    pub fn by_name(&self, name: &str) -> Option<&OcrModel> {
        self.models.iter().find(|m| m.name == name)
    }

    /// The first model for `engine` that holds every file in `required`,
    /// plus the ones passed over on the way (a shell discloses those).
    #[must_use]
    pub fn for_engine(&self, engine: &str, required: &[&str]) -> EngineMatch<'_> {
        let mut out = EngineMatch::default();
        for m in self.models.iter().filter(|m| m.engine == engine) {
            if m.has_files(required) {
                out.chosen = Some(m);
                break;
            }
            out.incomplete.push(m);
        }
        out
    }
}

/// Find every OCR model under `roots`, earlier roots first.
///
/// Each root is either itself an add-on folder (it holds a manifest) or a
/// folder whose subfolders, up to [`MAX_ADDON_DEPTH`] levels down, are
/// searched. A folder with a manifest is a model and is not descended into;
/// a bare engine folder directly under a root is a model; anything else is
/// descended into. A root may itself be a link; nothing below one is
/// followed ([`DiscoveryNote::Link`]). A root listed twice is walked once.
/// On a duplicate name the first model found wins and a
/// [`DiscoveryNote::Shadowed`] is recorded.
#[must_use]
pub fn discover_ocr_models(roots: &[PathBuf]) -> OcrModelDiscovery {
    let mut walk = Walk::default();
    for root in roots {
        if walk.stopped {
            break;
        }
        if !root.is_dir() {
            walk.out
                .notes
                .push(DiscoveryNote::RootMissing(root.clone()));
            continue;
        }
        if !walk.enter(root) {
            continue;
        }
        match walk.manifest_at(root) {
            Some(Some(seen)) => walk.manifest_folder(root, root, &seen),
            Some(None) => walk.children(root, root, 1),
            None => {}
        }
    }
    walk.out
}

#[derive(Default)]
struct Walk {
    out: OcrModelDiscovery,
    seen_dirs: HashSet<PathBuf>,
    visited: usize,
    entries: usize,
    stopped: bool,
}

impl Walk {
    /// Record `dir` as visited; false on a cycle, a revisit or a ceiling.
    fn enter(&mut self, dir: &Path) -> bool {
        if self.stopped {
            return false;
        }
        if self.visited >= MAX_FOLDERS_VISITED {
            self.stop(dir, format!("{MAX_FOLDERS_VISITED} folders visited"));
            return false;
        }
        self.visited = self.visited.saturating_add(1);
        let key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        self.seen_dirs.insert(key)
    }

    fn stop(&mut self, at: &Path, limit: String) {
        self.stopped = true;
        self.out.notes.push(DiscoveryNote::Ceiling {
            at: at.to_path_buf(),
            limit,
        });
    }

    /// Whether `dir` holds a plain manifest file: `Some(Some(seen))` with
    /// what the look saw, none `Some(None)`, a linked one `None` (noted).
    fn manifest_at(&mut self, dir: &Path) -> Option<Option<std::fs::Metadata>> {
        let path = dir.join(MANIFEST_FILE);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if is_link(&m) => {
                self.out.notes.push(DiscoveryNote::Link(path));
                None
            }
            Ok(m) => Some(m.is_file().then_some(m)),
            Err(_) => Some(None),
        }
    }

    /// The plain subfolders of `dir`, sorted, within the entry ceilings;
    /// links are noted and left out.
    fn subfolders(&mut self, dir: &Path) -> Vec<PathBuf> {
        let entries = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) => {
                self.out.notes.push(DiscoveryNote::Unreadable {
                    path: dir.to_path_buf(),
                    reason: e.to_string(),
                });
                return Vec::new();
            }
        };
        let mut read = 0usize;
        let mut subdirs = Vec::new();
        for entry in entries {
            if self.entries >= MAX_ENTRIES_READ {
                self.stop(dir, format!("{MAX_ENTRIES_READ} folder entries read"));
                break;
            }
            if read >= MAX_ENTRIES_PER_FOLDER {
                self.out.notes.push(DiscoveryNote::Ceiling {
                    at: dir.to_path_buf(),
                    limit: format!("{MAX_ENTRIES_PER_FOLDER} entries in one folder"),
                });
                break;
            }
            read = read.saturating_add(1);
            self.entries = self.entries.saturating_add(1);
            let Ok(entry) = entry else { continue };
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if is_link(&meta) {
                self.out.notes.push(DiscoveryNote::Link(entry.path()));
            } else if meta.is_dir() {
                subdirs.push(entry.path());
            }
        }
        subdirs.sort();
        subdirs
    }

    fn children(&mut self, root: &Path, dir: &Path, depth: usize) {
        for sub in self.subfolders(dir) {
            if !self.enter(&sub) {
                continue;
            }
            let Some(has_manifest) = self.manifest_at(&sub) else {
                continue;
            };
            if let Some(seen) = has_manifest {
                self.manifest_folder(root, &sub, &seen);
            } else if let Some(engine) = bare_engine(&sub).filter(|_| depth == 1) {
                self.register(root, &sub, engine.to_owned(), engine.to_owned(), None);
            } else if depth < MAX_ADDON_DEPTH {
                self.children(root, &sub, depth.saturating_add(1));
            }
        }
    }

    /// Read and parse `folder`'s manifest, which a look saw as `seen`. A
    /// manifest swapped for a link since then is noted as a link and never
    /// read.
    fn manifest_folder(&mut self, root: &Path, folder: &Path, seen: &std::fs::Metadata) {
        let path = folder.join(MANIFEST_FILE);
        let file = match open_seen(&path, seen, false) {
            Ok(f) => f,
            Err(VerifyError::Changed { .. }) => {
                self.out.notes.push(DiscoveryNote::Link(path));
                return;
            }
            Err(e) => {
                let reason = match e {
                    VerifyError::Unreadable { reason, .. } => reason,
                    other => other.to_string(),
                };
                self.out
                    .notes
                    .push(DiscoveryNote::Unreadable { path, reason });
                return;
            }
        };
        let mut bytes = Vec::new();
        let cap = (super::addon_manifest::MAX_MANIFEST_BYTES as u64).saturating_add(1);
        if let Err(e) = file.take(cap).read_to_end(&mut bytes) {
            let reason = e.to_string();
            self.out
                .notes
                .push(DiscoveryNote::Unreadable { path, reason });
            return;
        }
        match parse_manifest_bytes(&bytes) {
            Ok(m) => {
                if !m.unknown_keys.is_empty() {
                    self.out.notes.push(DiscoveryNote::UnknownKeys {
                        folder: folder.to_path_buf(),
                        keys: m.unknown_keys.clone(),
                    });
                }
                self.register(root, folder, m.name.clone(), m.engine.clone(), Some(m));
            }
            Err(error) => self.out.notes.push(DiscoveryNote::BadManifest {
                folder: folder.to_path_buf(),
                error,
            }),
        }
    }

    fn register(
        &mut self,
        root: &Path,
        folder: &Path,
        name: String,
        engine: String,
        manifest: Option<OcrModelManifest>,
    ) {
        if let Some(kept) = self.out.by_name(&name) {
            let note = DiscoveryNote::Shadowed {
                kept: kept.folder.clone(),
                ignored: folder.to_path_buf(),
                name,
            };
            self.out.notes.push(note);
            return;
        }
        if self.out.models.len() >= MAX_MODELS {
            self.stop(folder, format!("{MAX_MODELS} models found"));
            return;
        }
        self.out.models.push(OcrModel {
            name,
            engine,
            folder: folder.to_path_buf(),
            root: root.to_path_buf(),
            manifest,
        });
    }
}

fn bare_engine(dir: &Path) -> Option<&'static str> {
    let name = dir.file_name()?.to_str()?;
    BARE_ENGINE_FOLDERS.into_iter().find(|e| *e == name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("pdfcer-ocr-addons-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn addon(dir: &Path, manifest: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(MANIFEST_FILE), manifest).unwrap();
    }

    #[test]
    fn bare_engine_folders_and_manifest_addons_are_found_in_root_order() {
        let a = scratch("order-a");
        let b = scratch("order-b");
        std::fs::create_dir_all(a.join("paddle")).unwrap();
        std::fs::create_dir_all(a.join("notes")).unwrap();
        addon(
            &a.join("vendor").join("ja"),
            "name = pp-ja\nengine = paddle\n",
        );
        addon(&b.join("x"), "name = big\nengine = ocrs\nlicence = MIT\n");
        let found = discover_ocr_models(&[a.clone(), b.clone()]);
        let names: Vec<&str> = found.models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["paddle", "pp-ja", "big"]);
        assert!(found.models[0].manifest.is_none());
        assert_eq!(found.models[1].root, a);
        assert_eq!(found.models[2].licence(), Some("MIT"));
        assert!(found.notes.is_empty(), "{:?}", found.notes);
    }

    #[test]
    fn a_bare_engine_name_counts_only_directly_under_a_root() {
        let r = scratch("bare-depth");
        std::fs::create_dir_all(r.join("group").join("paddle")).unwrap();
        assert!(discover_ocr_models(&[r]).models.is_empty());
    }

    #[test]
    fn a_program_is_never_bare_and_its_kind_is_reported() {
        let r = scratch("program");
        std::fs::create_dir_all(r.join("tesseract")).unwrap();
        addon(
            &r.join("tess"),
            "name = tess\nengine = tesseract\nkind = program\nprogram = t.exe\n",
        );
        std::fs::create_dir_all(r.join("ocrs")).unwrap();
        let found = discover_ocr_models(std::slice::from_ref(&r));
        let names: Vec<&str> = found.models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["ocrs", "tess"]);
        assert_eq!(found.models[0].kind(), AddonKind::Data);
        assert_eq!(found.models[1].kind(), AddonKind::Program);
        assert_eq!(found.models[1].program(), Some("t.exe"));
        assert_eq!(
            found.models[1].file_path("a/b"),
            r.join("tess").join("a").join("b")
        );
    }

    #[test]
    fn a_root_that_is_itself_an_addon_is_one_model() {
        let r = scratch("self");
        addon(&r, "name = solo\nengine = tesseract\n");
        addon(&r.join("inner"), "name = inner\nengine = ocrs\n");
        let found = discover_ocr_models(std::slice::from_ref(&r));
        assert_eq!(found.models.len(), 1);
        assert_eq!(found.models[0].folder, r);
    }

    #[test]
    fn the_first_name_wins_and_the_shadow_is_reported() {
        let a = scratch("shadow-a");
        let b = scratch("shadow-b");
        std::fs::create_dir_all(a.join("ocrs")).unwrap();
        addon(&b.join("mine"), "name = ocrs\nengine = ocrs\n");
        let found = discover_ocr_models(&[a.clone(), b.clone()]);
        assert_eq!(found.models.len(), 1);
        assert_eq!(found.models[0].folder, a.join("ocrs"));
        assert_eq!(
            found.notes,
            [DiscoveryNote::Shadowed {
                name: "ocrs".into(),
                kept: a.join("ocrs"),
                ignored: b.join("mine"),
            }]
        );
    }

    #[test]
    fn a_bad_manifest_skips_only_its_folder_and_names_it() {
        let r = scratch("bad");
        addon(&r.join("broken"), "name = x\n");
        addon(&r.join("good"), "name = g\nengine = paddle\nfuture = 1\n");
        let missing = r.join("nope");
        let found = discover_ocr_models(&[r.clone(), missing.clone()]);
        assert_eq!(found.models.len(), 1);
        let text: Vec<String> = found.notes.iter().map(ToString::to_string).collect();
        assert!(
            text[0].contains("broken") && text[0].contains("no `engine` line"),
            "{text:?}"
        );
        assert!(text[1].contains("future"), "{text:?}");
        assert_eq!(found.notes[2], DiscoveryNote::RootMissing(missing));
    }

    #[test]
    fn depth_is_bounded() {
        let r = scratch("deep");
        addon(
            &r.join("a").join("b").join("c"),
            "name = ok\nengine = ocrs\n",
        );
        addon(
            &r.join("a").join("b").join("c2").join("d"),
            "name = deep\nengine = ocrs\n",
        );
        let names: Vec<String> = discover_ocr_models(&[r])
            .models
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, ["ok"]);
    }

    #[test]
    fn a_root_listed_twice_is_walked_once() {
        let r = scratch("twice");
        addon(&r.join("m"), "name = m\nengine = ocrs\n");
        let found = discover_ocr_models(&[r.clone(), r.join(".").join("")]);
        assert_eq!(found.models.len(), 1);
        assert!(found.notes.is_empty(), "{:?}", found.notes);
    }

    #[test]
    fn for_engine_skips_and_reports_incomplete_folders() {
        let a = scratch("engine-a");
        let b = scratch("engine-b");
        std::fs::create_dir_all(a.join("paddle")).unwrap();
        addon(&b.join("full"), "name = full\nengine = paddle\n");
        std::fs::write(b.join("full").join("det.onnx"), b"x").unwrap();
        let found = discover_ocr_models(&[a.clone(), b.clone()]);
        let m = found.for_engine("paddle", &["det.onnx"]);
        assert_eq!(m.chosen.map(|m| m.name.as_str()), Some("full"));
        assert_eq!(m.incomplete.len(), 1);
        assert_eq!(m.incomplete[0].folder, a.join("paddle"));
        assert!(found.for_engine("ocrs", &[]).chosen.is_none());
        assert_eq!(
            found.by_name("paddle").map(|m| m.engine.as_str()),
            Some("paddle")
        );
    }

    #[test]
    fn verify_checks_every_listed_file() {
        let r = scratch("verify");
        let dir = r.join("m");
        // SHA-256("abc").
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        addon(
            &dir,
            &format!("name = m\nengine = ocrs\nsha256 = sub/f.bin {abc}\n"),
        );
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("f.bin"), b"abc").unwrap();
        let found = discover_ocr_models(std::slice::from_ref(&r));
        assert_eq!(found.models[0].verify().unwrap(), 1);

        std::fs::write(dir.join("sub").join("f.bin"), b"abd").unwrap();
        let err = found.models[0].verify().unwrap_err().to_string();
        assert!(
            err.contains("the manifest says") && err.contains(abc),
            "{err}"
        );

        std::fs::remove_file(dir.join("sub").join("f.bin")).unwrap();
        assert!(matches!(
            found.models[0].verify(),
            Err(VerifyError::Unreadable { .. })
        ));
    }

    /// A folder link at `link` to `target`: a symbolic link, else (Windows,
    /// no symlink privilege) a junction. `false` where neither can be made.
    fn link_dir(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, link).is_ok();
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(target, link).is_ok() {
                return true;
            }
            std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(link)
                .arg(target)
                .output()
                .is_ok_and(|o| o.status.success())
        }
        #[cfg(not(any(unix, windows)))]
        false
    }

    // X174: a manifest swapped for a link after the look is never read.
    #[test]
    fn a_manifest_swapped_for_a_link_after_the_look_is_not_parsed() {
        let r = scratch("manifest-swap");
        let dir = r.join("m");
        addon(
            &dir,
            "name = m
engine = ocrs
",
        );
        let away = r.join("away.txt");
        std::fs::write(&away, "not a manifest").unwrap();
        let mut walk = Walk::default();
        let seen = walk.manifest_at(&dir).unwrap().unwrap();
        let manifest = dir.join(MANIFEST_FILE);
        std::fs::remove_file(&manifest).unwrap();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&away, &manifest).is_ok();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&away, &manifest).is_ok();
        #[cfg(not(any(unix, windows)))]
        let linked = false;
        if !linked {
            return;
        }
        walk.manifest_folder(&r, &dir, &seen);
        assert!(walk.out.models.is_empty(), "{:?}", walk.out.models);
        assert_eq!(walk.out.notes, [DiscoveryNote::Link(manifest)]);
    }

    #[test]
    fn a_link_below_a_root_is_skipped_with_a_note() {
        let r = scratch("link-root");
        let outside = scratch("link-outside");
        addon(&outside.join("far"), "name = far\nengine = ocrs\n");
        std::fs::create_dir_all(outside.join("ocrs")).unwrap();
        let roots = r.join("roots");
        std::fs::create_dir_all(&roots).unwrap();
        if !link_dir(&outside, &roots.join("linked")) {
            return;
        }
        let found = discover_ocr_models(std::slice::from_ref(&roots));
        assert!(found.models.is_empty(), "{:?}", found.models);
        assert_eq!(
            found.notes,
            [DiscoveryNote::Link(roots.join("linked"))],
            "{:?}",
            found.notes
        );
        // The caller may name a link as a root.
        let found = discover_ocr_models(&[roots.join("linked")]);
        assert_eq!(found.models.len(), 2, "{:?}", found.notes);
    }

    #[test]
    fn verify_refuses_a_linked_folder_a_listed_folder_and_an_overrun_budget() {
        let r = scratch("verify-refusals");
        let outside = scratch("verify-outside");
        std::fs::write(outside.join("f.bin"), b"abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let dir = r.join("m");
        addon(
            &dir,
            &format!("name = m\nengine = ocrs\nsha256 = sub/f.bin {abc}\nsha256 = d {abc}\n"),
        );
        std::fs::create_dir_all(dir.join("d")).unwrap();
        let model = discover_ocr_models(std::slice::from_ref(&r)).models[0].clone();

        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("f.bin"), b"abc").unwrap();
        assert!(
            matches!(model.verify(), Err(VerifyError::NotAFile { ref path }) if path.ends_with("d")),
            "{:?}",
            model.verify()
        );
        assert!(!model.has_files(&["d"]));
        assert!(model.has_files(&["sub/f.bin"]));

        let mut budget = 2;
        assert!(matches!(
            model.verify_within(&mut budget),
            Err(VerifyError::TooLarge {
                len: 3,
                limit: 2,
                ..
            })
        ));
        let mut budget = 3;
        assert!(matches!(
            model.verify_within(&mut budget),
            Err(VerifyError::NotAFile { .. })
        ));
        assert_eq!(budget, 0);

        std::fs::remove_dir_all(dir.join("sub")).unwrap();
        if !link_dir(&outside, &dir.join("sub")) {
            return;
        }
        assert!(model.plain_file("sub/f.bin").is_err());
        assert!(!model.has_files(&["sub/f.bin"]));
        assert!(
            matches!(model.verify(), Err(VerifyError::Link { ref path }) if path.ends_with("sub")),
            "{:?}",
            model.verify()
        );
    }

    #[test]
    fn check_opened_refuses_a_size_other_than_the_one_seen() {
        let r = scratch("check-opened");
        let path = r.join("f.bin");
        std::fs::write(&path, b"abc").unwrap();
        let mut f = std::fs::File::open(&path).unwrap();
        assert!(matches!(
            check_opened(&path, &mut f, 4, &[0; 32]),
            Err(VerifyError::Changed { .. })
        ));
        let mut f = std::fs::File::open(&path).unwrap();
        assert!(matches!(
            check_opened(&path, &mut f, 3, &[0; 32]),
            Err(VerifyError::Mismatch { .. })
        ));
    }
}
