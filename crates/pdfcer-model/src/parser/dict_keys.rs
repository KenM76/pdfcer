//! Key lookup for a dictionary while the parser is building it.

use std::collections::HashMap;

use crate::object::Dict;

/// Below this many entries a linear scan is cheaper than hashing.
const INDEX_FROM: usize = 32;

/// Position of a key in the dictionary under construction.
///
/// The parser keeps keys unique (a duplicate replaces its slot or is
/// dropped), so a key has at most one position. Small dictionaries are
/// scanned; past [`INDEX_FROM`] entries lookups go through a hash index, so
/// a dictionary of hundreds of thousands of keys parses in linear time
/// rather than comparing every key against every earlier one.
#[derive(Default)]
pub(super) struct KeyIndex(Option<HashMap<Vec<u8>, usize>>);

impl KeyIndex {
    /// Where `key` already sits in `dict`, if anywhere.
    pub(super) fn position(&mut self, dict: &Dict, key: &[u8]) -> Option<usize> {
        if self.0.is_none() {
            if dict.0.len() < INDEX_FROM {
                return dict.0.iter().position(|(k, _)| k.as_bytes() == key);
            }
            let index = dict.0.iter().enumerate();
            self.0 = Some(
                index
                    .map(|(i, (k, _))| (k.as_bytes().to_vec(), i))
                    .collect(),
            );
        }
        self.0.as_ref().and_then(|m| m.get(key).copied())
    }

    /// Record that `key` was appended to `dict` at position `at`.
    pub(super) fn pushed(&mut self, key: &[u8], at: usize) {
        if let Some(m) = &mut self.0 {
            m.insert(key.to_vec(), at);
        }
    }
}
