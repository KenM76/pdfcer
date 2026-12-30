//! Finding a face for text in a non-embedded Chinese, Japanese or Korean
//! font (decision 240). The engine never looks for fonts; a shell hands it
//! the faces found here, so every shell draws such text with the same file.
//!
//! For each Adobe character collection the search tries, in order:
//!
//! 1. the add-on folder ([`CjkSearch::addon_dir`], by convention
//!    [`ADDON_DIR`] beside the executable): the first `.otf`/`.ttf`/`.ttc`
//!    (by file name) whose name carries the collection's language marker
//!    (`jp`, `sc`, `tc`, `kr`, e.g. `NotoSansCJKjp-Regular.otf`,
//!    `NotoSansSC-Regular.otf`);
//! 2. a known font of the system font folders ([`system_candidates`],
//!    Windows only: MS Gothic / Yu Gothic, Microsoft YaHei / SimSun,
//!    Microsoft JhengHei / MingLiU, Malgun Gothic / Batang).
//!
//! A `.ttc` collection is read at its first face. A file outside 4 bytes to
//! [`CjkSearch::max_face_bytes`] is not read. Nothing here touches the
//! network or any global state: the search is exactly its [`CjkSearch`].
//!
//! A shell that renders more than once keeps one [`CjkFaces`] and attaches
//! it to every [`FontEnvironment`] it builds; each font file is then read at
//! most once, on the first page that needs it. The face the renderer used is
//! named in its render notes as `<font> -> <label>`; which file that was and
//! what was passed over is in [`CjkFaces::report`].
//!
//! # Example
//!
//! ```
//! use pdfcer_host::cjk_fonts::{CjkFaces, CjkSearch};
//! use pdfcer_render::FontEnvironment;
//!
//! // Once per process: where to look. Nothing is read yet.
//! let faces = CjkFaces::new(CjkSearch::for_this_machine());
//!
//! // Per render: a fresh environment, the same faces.
//! let mut env = FontEnvironment::bundled();
//! faces.attach(&mut env);
//! assert_eq!(faces.file_reads(), 0);
//! ```

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use pdfcer_render::{CidCollection, CjkFace, FontData, FontEnvironment};

/// The add-on folder, relative to the application's folder.
pub const ADDON_DIR: &str = "fonts/cjk";

/// The default [`CjkSearch::max_face_bytes`]: a font file larger than this
/// is not read (the largest Windows CJK collection is about 20 MB).
pub const MAX_FACE_BYTES: u64 = 64 * 1024 * 1024;

/// A file shorter than an sfnt version tag is not a font.
const MIN_FACE_BYTES: u64 = 4;

/// The collections a face is looked for, in report order.
pub const COLLECTIONS: [CidCollection; 4] = [
    CidCollection::Japan1,
    CidCollection::Gb1,
    CidCollection::Cns1,
    CidCollection::Korea1,
];

/// The add-on folder of the application installed in `app_dir`:
/// `app_dir/fonts/cjk`.
///
/// ```
/// use std::path::Path;
/// let dir = pdfcer_host::cjk_fonts::addon_dir_in(Path::new("app"));
/// assert_eq!(dir, Path::new("app").join("fonts/cjk"));
/// ```
#[must_use]
pub fn addon_dir_in(app_dir: &Path) -> PathBuf {
    app_dir.join(ADDON_DIR)
}

/// The add-on folder beside the running executable, `None` when the
/// executable's path cannot be read.
///
/// ```
/// if let Some(dir) = pdfcer_host::cjk_fonts::exe_addon_dir() {
///     assert!(dir.ends_with("fonts/cjk"));
/// }
/// ```
#[must_use]
pub fn exe_addon_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(addon_dir_in)
}

/// The system font file names tried for `collection`, most preferred
/// first. Empty off Windows, where no stock CJK file name is known.
///
/// ```
/// use pdfcer_host::cjk_fonts::system_candidates;
/// use pdfcer_render::CidCollection;
///
/// let names = system_candidates(CidCollection::Japan1);
/// assert_eq!(names.first().copied(), cfg!(windows).then_some("msgothic.ttc"));
/// ```
#[must_use]
pub fn system_candidates(collection: CidCollection) -> &'static [&'static str] {
    if cfg!(windows) {
        windows_candidates(collection)
    } else {
        &[]
    }
}

fn windows_candidates(c: CidCollection) -> &'static [&'static str] {
    match c {
        CidCollection::Japan1 => &["msgothic.ttc", "YuGothM.ttc", "msmincho.ttc"],
        CidCollection::Gb1 => &["msyh.ttc", "simsun.ttc", "simhei.ttf"],
        CidCollection::Cns1 => &["msjh.ttc", "mingliu.ttc"],
        CidCollection::Korea1 => &["malgun.ttf", "batang.ttc", "gulim.ttc"],
        _ => &[],
    }
}

/// Where CJK faces are looked for. A value, not machine state: two equal
/// searches over unchanged folders find the same files.
///
/// ```
/// use pdfcer_host::cjk_fonts::{CjkSearch, MAX_FACE_BYTES};
///
/// let search = CjkSearch::new().with_addon_dir("resources/fonts/cjk");
/// assert!(search.system_dirs.is_empty());
/// assert_eq!(search.max_face_bytes, MAX_FACE_BYTES);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CjkSearch {
    /// The add-on folder, searched first; `None` searches none.
    pub addon_dir: Option<PathBuf>,
    /// The folders [`system_candidates`] are looked for in, in order.
    pub system_dirs: Vec<PathBuf>,
    /// A font file larger than this many bytes is not read.
    pub max_face_bytes: u64,
}

impl Default for CjkSearch {
    fn default() -> Self {
        Self::new()
    }
}

impl CjkSearch {
    /// A search of no folder, with the [`MAX_FACE_BYTES`] cap.
    ///
    /// ```
    /// let search = pdfcer_host::cjk_fonts::CjkSearch::new();
    /// assert!(search.addon_dir.is_none());
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self {
            addon_dir: None,
            system_dirs: Vec::new(),
            max_face_bytes: MAX_FACE_BYTES,
        }
    }

    /// What the `pdfcer` command line searches: [`exe_addon_dir`], then
    /// [`crate::system_font_folders`].
    ///
    /// ```
    /// let search = pdfcer_host::cjk_fonts::CjkSearch::for_this_machine();
    /// assert_eq!(search.system_dirs, pdfcer_host::system_font_folders());
    /// ```
    #[must_use]
    pub fn for_this_machine() -> Self {
        Self {
            addon_dir: exe_addon_dir(),
            system_dirs: crate::system_font_folders(),
            max_face_bytes: MAX_FACE_BYTES,
        }
    }

    /// Search `dir` as the add-on folder.
    ///
    /// ```
    /// use std::path::Path;
    /// let search = pdfcer_host::cjk_fonts::CjkSearch::new().with_addon_dir("cjk");
    /// assert_eq!(search.addon_dir.as_deref(), Some(Path::new("cjk")));
    /// ```
    #[must_use]
    pub fn with_addon_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.addon_dir = Some(dir.into());
        self
    }

    /// Look for [`system_candidates`] in `dirs`, in order, replacing any
    /// earlier list.
    ///
    /// ```
    /// use pdfcer_host::cjk_fonts::CjkSearch;
    /// let search = CjkSearch::new().with_system_dirs(pdfcer_host::system_font_folders());
    /// assert_eq!(search.system_dirs, pdfcer_host::system_font_folders());
    /// ```
    #[must_use]
    pub fn with_system_dirs(mut self, dirs: impl IntoIterator<Item = PathBuf>) -> Self {
        self.system_dirs = dirs.into_iter().collect();
        self
    }

    /// Read no font file larger than `bytes`.
    ///
    /// ```
    /// let search = pdfcer_host::cjk_fonts::CjkSearch::new().with_max_face_bytes(1 << 20);
    /// assert_eq!(search.max_face_bytes, 1 << 20);
    /// ```
    #[must_use]
    pub const fn with_max_face_bytes(mut self, bytes: u64) -> Self {
        self.max_face_bytes = bytes;
        self
    }
}

/// Which part of the search a file came from.
///
/// ```
/// use pdfcer_host::cjk_fonts::CjkOrigin;
/// assert_eq!(CjkOrigin::AddOn.as_str(), "add-on");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CjkOrigin {
    /// The add-on folder.
    AddOn,
    /// A system font folder.
    System,
}

impl CjkOrigin {
    /// The word a face's label carries: `add-on` or `system`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AddOn => "add-on",
            Self::System => "system",
        }
    }
}

/// Why a candidate was passed over.
///
/// ```
/// use pdfcer_host::cjk_fonts::CjkSkipReason;
/// let reason = CjkSkipReason::TooLarge { bytes: 9, limit: 8 };
/// assert_eq!(reason.to_string(), "9 bytes is over the 8-byte limit");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CjkSkipReason {
    /// No such file or folder.
    Missing,
    /// It exists and could not be read.
    Unreadable,
    /// Shorter than a font's four-byte version tag.
    TooSmall {
        /// The file's length.
        bytes: u64,
    },
    /// Longer than [`CjkSearch::max_face_bytes`].
    TooLarge {
        /// The file's length.
        bytes: u64,
        /// The cap in force.
        limit: u64,
    },
}

impl fmt::Display for CjkSkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("not found"),
            Self::Unreadable => f.write_str("could not be read"),
            Self::TooSmall { bytes } => write!(f, "{bytes} bytes is too short for a font"),
            Self::TooLarge { bytes, limit } => {
                write!(f, "{bytes} bytes is over the {limit}-byte limit")
            }
        }
    }
}

impl CjkSkipReason {
    fn of(e: &std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::NotFound {
            Self::Missing
        } else {
            Self::Unreadable
        }
    }
}

/// A file or folder the search tried and did not use. Read from
/// [`CjkScriptReport::skipped`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CjkSkipped {
    /// The file, or the add-on folder itself when it could not be listed.
    pub path: PathBuf,
    /// The part of the search that named it.
    pub origin: CjkOrigin,
    /// Why it was not used.
    pub reason: CjkSkipReason,
}

/// The file serving one collection. Read from [`CjkScriptReport::chosen`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CjkChosen {
    /// The file read.
    pub path: PathBuf,
    /// The face's label in render notes: `<file name> (<origin>)`.
    pub label: String,
    /// The part of the search that found it.
    pub origin: CjkOrigin,
    /// The file's length.
    pub bytes: u64,
}

/// What the search did for one collection: the file chosen, and every
/// candidate tried before it. Read from [`CjkAttachReport::scripts`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CjkScriptReport {
    /// The collection.
    pub collection: CidCollection,
    /// The file serving it; `None` leaves the engine's Latin floor.
    pub chosen: Option<CjkChosen>,
    /// Candidates passed over, in the order tried.
    pub skipped: Vec<CjkSkipped>,
}

impl CjkScriptReport {
    /// One line per fact, for a log or a results panel: the chosen file or
    /// `no face found`, then each skipped candidate.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let name = self.collection.ordering();
        let head = self.chosen.as_ref().map_or_else(
            || format!("Adobe-{name}: no face found"),
            |c| format!("Adobe-{name}: {} from {}", c.label, c.path.display()),
        );
        let skipped = self.skipped.iter().map(|s| {
            format!(
                "Adobe-{name}: skipped {} ({}): {}",
                s.path.display(),
                s.origin.as_str(),
                s.reason
            )
        });
        std::iter::once(head).chain(skipped).collect()
    }
}

/// Which file serves which collection, and what was passed over.
///
/// ```
/// use pdfcer_host::cjk_fonts::{attach_cjk_faces, CjkSearch};
/// use pdfcer_render::{CidCollection, FontEnvironment};
///
/// let mut env = FontEnvironment::bundled();
/// let report = attach_cjk_faces(&mut env, &CjkSearch::new());
/// let japanese = report.script(CidCollection::Japan1);
/// assert!(japanese.is_some_and(|s| s.chosen.is_none()));
/// assert_eq!(report.lines()[0], "Adobe-Japan1: no face found");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct CjkAttachReport {
    /// One entry per collection resolved, in [`COLLECTIONS`] order.
    pub scripts: Vec<CjkScriptReport>,
}

impl CjkAttachReport {
    /// The entry for `collection`, `None` when it was not resolved.
    #[must_use]
    pub fn script(&self, collection: CidCollection) -> Option<&CjkScriptReport> {
        self.scripts.iter().find(|s| s.collection == collection)
    }

    /// Every entry's [`CjkScriptReport::lines`], in order.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.scripts
            .iter()
            .flat_map(CjkScriptReport::lines)
            .collect()
    }
}

/// The language markers an add-on file name carries for `c`.
fn markers(c: CidCollection) -> &'static [&'static str] {
    match c {
        CidCollection::Japan1 => &["jp", "ja"],
        CidCollection::Gb1 => &["sc", "cn", "hans"],
        CidCollection::Cns1 => &["tc", "tw", "hk", "hant"],
        CidCollection::Korea1 => &["kr", "ko"],
        _ => &[],
    }
}

/// Whether the file stem `stem` names a face for `c`: one of its
/// non-alphanumeric-separated words is a marker, or ends in `cjk`, `sans`,
/// `serif` or `han` followed by a marker.
fn names_collection(stem: &str, c: CidCollection) -> bool {
    let stem = stem.to_ascii_lowercase();
    stem.split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|word| {
            markers(c).iter().any(|m| {
                word == *m
                    || ["cjk", "sans", "serif", "han"]
                        .iter()
                        .any(|p| word.ends_with(&format!("{p}{m}")))
            })
        })
}

fn is_font_file(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["otf", "ttf", "ttc"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// The add-on folder's font files named for `c`, sorted by path.
fn addon_candidates(dir: &Path, c: CidCollection) -> std::io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| is_font_file(p))
        .filter(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| names_collection(s, c))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// What a [`CjkFaces`] has read and decided so far.
#[derive(Default)]
struct State {
    resolved: HashMap<CidCollection, (Option<CjkFace>, CjkScriptReport)>,
    files: HashMap<PathBuf, FontData>,
    reads: u64,
}

impl State {
    /// The program at `path`, read from disk only the first time.
    fn read(&mut self, path: &Path, cap: u64) -> Result<(FontData, u64), CjkSkipReason> {
        let bytes = std::fs::metadata(path)
            .map_err(|e| CjkSkipReason::of(&e))?
            .len();
        if bytes < MIN_FACE_BYTES {
            return Err(CjkSkipReason::TooSmall { bytes });
        }
        if bytes > cap {
            return Err(CjkSkipReason::TooLarge { bytes, limit: cap });
        }
        if let Some(data) = self.files.get(path) {
            return Ok((data.clone(), bytes));
        }
        let data = FontData::new(std::fs::read(path).map_err(|e| CjkSkipReason::of(&e))?);
        self.reads += 1;
        self.files.insert(path.to_owned(), data.clone());
        Ok((data, bytes))
    }

    /// The first of `paths` that reads as a face, the rest of the tried
    /// ones pushed to `skipped`.
    fn first_face(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        origin: CjkOrigin,
        cap: u64,
        skipped: &mut Vec<CjkSkipped>,
    ) -> Option<(CjkFace, CjkChosen)> {
        for path in paths {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let read = name
                .ok_or(CjkSkipReason::Unreadable)
                .and_then(|name| self.read(&path, cap).map(|r| (name, r)));
            match read {
                Ok((name, (data, bytes))) => {
                    let label = format!("{name} ({})", origin.as_str());
                    let chosen = CjkChosen {
                        path,
                        label: label.clone(),
                        origin,
                        bytes,
                    };
                    return Some((CjkFace::new(label, data), chosen));
                }
                Err(reason) => skipped.push(CjkSkipped {
                    path,
                    origin,
                    reason,
                }),
            }
        }
        None
    }

    /// Run the search for `c`, `system` being its system file names.
    fn resolve(
        &mut self,
        search: &CjkSearch,
        c: CidCollection,
        system: &[&str],
    ) -> (Option<CjkFace>, CjkScriptReport) {
        let cap = search.max_face_bytes;
        let mut skipped = Vec::new();
        let mut found = None;
        if let Some(dir) = search.addon_dir.as_deref() {
            match addon_candidates(dir, c) {
                Ok(files) => found = self.first_face(files, CjkOrigin::AddOn, cap, &mut skipped),
                Err(e) => skipped.push(CjkSkipped {
                    path: dir.to_owned(),
                    origin: CjkOrigin::AddOn,
                    reason: CjkSkipReason::of(&e),
                }),
            }
        }
        if found.is_none() {
            let paths = system
                .iter()
                .flat_map(|name| search.system_dirs.iter().map(move |dir| dir.join(name)));
            found = self.first_face(paths, CjkOrigin::System, cap, &mut skipped);
        }
        let (face, chosen) = found.unzip();
        let report = CjkScriptReport {
            collection: c,
            chosen,
            skipped,
        };
        (face, report)
    }
}

struct Inner {
    search: CjkSearch,
    state: Mutex<State>,
}

/// The faces of one [`CjkSearch`], found on first need and kept.
///
/// Cloning shares the cache, and the type is `Send + Sync`: keep one for the
/// process and [`attach`](Self::attach) it to every environment built. A
/// font file is read at most once however many environments, clones or
/// threads ask; a collection's answer, a miss included, is decided once and
/// is not revisited when the folders later change.
///
/// ```
/// use pdfcer_host::cjk_fonts::{CjkFaces, CjkSearch};
/// use pdfcer_render::{CidCollection, FontEnvironment};
///
/// let faces = CjkFaces::new(CjkSearch::new());
/// for _page in 0..3 {
///     let mut env = FontEnvironment::bundled();
///     faces.attach(&mut env);
///     assert!(env.cjk(CidCollection::Korea1).is_none());
/// }
/// assert_eq!(faces.report().scripts.len(), 1);
/// ```
#[derive(Clone)]
pub struct CjkFaces {
    inner: Arc<Inner>,
}

impl fmt::Debug for CjkFaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CjkFaces")
            .field("search", &self.inner.search)
            .field("file_reads", &self.file_reads())
            .finish_non_exhaustive()
    }
}

impl CjkFaces {
    /// A cache over `search`. Reads nothing until a face is asked for.
    #[must_use]
    pub fn new(search: CjkSearch) -> Self {
        Self {
            inner: Arc::new(Inner {
                search,
                state: Mutex::new(State::default()),
            }),
        }
    }

    /// The search this cache answers from.
    #[must_use]
    pub fn search(&self) -> &CjkSearch {
        &self.inner.search
    }

    fn with_state<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        // A panic while the lock was held leaves whole entries: each is
        // inserted after its search finished.
        let mut state = self
            .inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        f(&mut state)
    }

    fn resolved(&self, c: CidCollection, system: &[&str]) -> (Option<CjkFace>, CjkScriptReport) {
        self.with_state(|state| {
            if let Some(hit) = state.resolved.get(&c) {
                return hit.clone();
            }
            let answer = state.resolve(&self.inner.search, c, system);
            state.resolved.insert(c, answer.clone());
            answer
        })
    }

    /// The face for `collection`, searching for it on the first call.
    ///
    /// ```
    /// use pdfcer_host::cjk_fonts::{CjkFaces, CjkSearch};
    /// use pdfcer_render::CidCollection;
    ///
    /// let faces = CjkFaces::new(CjkSearch::new());
    /// assert!(faces.face(CidCollection::Gb1).is_none());
    /// ```
    #[must_use]
    pub fn face(&self, collection: CidCollection) -> Option<CjkFace> {
        self.resolved(collection, system_candidates(collection)).0
    }

    /// Install these faces on `env` as its lazy loader
    /// ([`FontEnvironment::set_cjk_loader`]): nothing is read until a page
    /// needs a collection, and then through this cache. Cheap; call it for
    /// every environment built. Faces given with
    /// [`FontEnvironment::insert_cjk`] still win.
    pub fn attach(&self, env: &mut FontEnvironment) {
        let faces = self.clone();
        env.set_cjk_loader(Arc::new(move |c| faces.face(c)));
    }

    /// Search for every collection now and report all four.
    ///
    /// ```
    /// use pdfcer_host::cjk_fonts::{CjkFaces, CjkSearch, COLLECTIONS};
    ///
    /// let report = CjkFaces::new(CjkSearch::new()).resolve_all();
    /// assert_eq!(report.scripts.len(), COLLECTIONS.len());
    /// ```
    #[must_use]
    pub fn resolve_all(&self) -> CjkAttachReport {
        for c in COLLECTIONS {
            let _ = self.face(c);
        }
        self.report()
    }

    /// What has been decided so far: an entry for each collection a page
    /// (or [`face`](Self::face), or [`resolve_all`](Self::resolve_all)) has
    /// asked for. Reads nothing.
    #[must_use]
    pub fn report(&self) -> CjkAttachReport {
        self.with_state(|state| CjkAttachReport {
            scripts: COLLECTIONS
                .iter()
                .filter_map(|c| state.resolved.get(c).map(|(_, r)| r.clone()))
                .collect(),
        })
    }

    /// How many font files have been read from disk so far.
    #[must_use]
    pub fn file_reads(&self) -> u64 {
        self.with_state(|state| state.reads)
    }
}

/// Search `search` now and give `env` every face found
/// ([`FontEnvironment::insert_cjk`]), reporting all four collections.
///
/// This reads up to four font files before returning and keeps nothing for
/// the next environment. A shell that builds an environment per render keeps
/// a [`CjkFaces`] and calls [`CjkFaces::attach`] instead.
///
/// ```
/// use pdfcer_host::cjk_fonts::{attach_cjk_faces, CjkSearch};
/// use pdfcer_render::FontEnvironment;
///
/// let mut env = FontEnvironment::bundled();
/// let report = attach_cjk_faces(&mut env, &CjkSearch::for_this_machine());
/// for line in report.lines() {
///     println!("{line}");
/// }
/// ```
pub fn attach_cjk_faces(env: &mut FontEnvironment, search: &CjkSearch) -> CjkAttachReport {
    let faces = CjkFaces::new(search.clone());
    for c in COLLECTIONS {
        if let Some(face) = faces.face(c) {
            env.insert_cjk(c, face);
        }
    }
    faces.report()
}

#[cfg(test)]
mod tests;
