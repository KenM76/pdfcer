//! Substitute faces for non-embedded Chinese, Japanese and Korean
//! composite fonts (decision 240).
//!
//! The engine bundles none and finds none: the shell supplies a face per
//! Adobe character collection, either up front ([`FontEnvironment::insert_cjk`])
//! or on first need through a loader ([`FontEnvironment::set_cjk_loader`]),
//! so a run that meets no CJK font reads no CJK font file.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

pub use pdfcer_cmap_data::Collection as CidCollection;

use super::{FontData, FontEnvironment};

/// A face standing in for the non-embedded fonts of one collection.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CjkFace {
    /// What the disclosure names: a family or file name, never a path the
    /// page could expose.
    pub label: String,
    /// The program; an sfnt (`.otf`/`.ttf`, the first face of a `.ttc`).
    pub data: FontData,
}

impl CjkFace {
    /// A face disclosed as `label`.
    #[must_use]
    pub fn new(label: impl Into<String>, data: FontData) -> Self {
        Self {
            label: label.into(),
            data,
        }
    }
}

/// Produces the face for a collection when a page first needs one; `None`
/// when the shell has none. Called at most once per collection per
/// environment and its clones.
pub type CjkLoader = dyn Fn(CidCollection) -> Option<CjkFace> + Send + Sync;

/// The environment's CJK slots: eager faces, then the loader's memoised
/// answers.
#[derive(Clone, Default)]
pub(super) struct CjkFaces {
    eager: HashMap<CidCollection, CjkFace>,
    loader: Option<Arc<CjkLoader>>,
    loaded: Arc<Mutex<HashMap<CidCollection, Option<CjkFace>>>>,
}

impl fmt::Debug for CjkFaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CjkFaces")
            .field("eager", &self.eager.keys().collect::<Vec<_>>())
            .field("loader", &self.loader.is_some())
            .finish_non_exhaustive()
    }
}

impl FontEnvironment {
    /// Use `face` for non-embedded fonts of `collection`, ahead of any
    /// loader. The face is disclosed as supplied (decision 012).
    pub fn insert_cjk(&mut self, collection: CidCollection, face: CjkFace) {
        self.cjk.eager.insert(collection, face);
    }

    /// Ask `loader` for a collection's face the first time a page needs
    /// one that [`FontEnvironment::insert_cjk`] did not give.
    pub fn set_cjk_loader(&mut self, loader: Arc<CjkLoader>) {
        self.cjk.loader = Some(loader);
        self.cjk.loaded = Arc::default();
    }

    /// The face for `collection`, if the shell supplied one.
    #[must_use]
    pub fn cjk(&self, collection: CidCollection) -> Option<CjkFace> {
        if let Some(face) = self.cjk.eager.get(&collection) {
            return Some(face.clone());
        }
        let loader = self.cjk.loader.as_ref()?;
        let mut loaded = self.cjk.loaded.lock().ok()?;
        loaded
            .entry(collection)
            .or_insert_with(|| loader(collection))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn eager_face_wins_and_loader_runs_once_per_collection() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let mut env = FontEnvironment::bundled();
        env.set_cjk_loader(Arc::new(move |c| {
            seen.fetch_add(1, Ordering::Relaxed);
            (c == CidCollection::Korea1).then(|| CjkFace::new("k", FontData::from_static(b"k")))
        }));
        env.insert_cjk(
            CidCollection::Japan1,
            CjkFace::new("j", FontData::from_static(b"j")),
        );
        assert_eq!(
            env.cjk(CidCollection::Japan1).map(|f| f.label),
            Some("j".into())
        );
        let clone = env.clone();
        assert_eq!(
            env.cjk(CidCollection::Korea1).map(|f| f.label),
            Some("k".into())
        );
        assert!(clone.cjk(CidCollection::Korea1).is_some());
        assert!(env.cjk(CidCollection::Gb1).is_none());
        assert!(env.cjk(CidCollection::Gb1).is_none());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }
}
