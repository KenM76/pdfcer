//! Soft masks already built during one render, so a mask group reached
//! twice under the same transform is run once (ARCHITECTURE.md §10.1).
//!
//! A chain of mask groups each setting the next mask twice is `2^n`
//! builds without this; with it, `n`.

use std::cell::RefCell;
use std::collections::HashMap;

use std::sync::Arc;

use pdfcer_model::object::ObjId;
use tiny_skia::Mask;

use crate::gstate::Mat64;
use crate::mask_source::MaskSource;

/// A built mask and, on an export recording, its recorded source.
pub(crate) type Built = (Mask, Option<Arc<MaskSource>>);

/// Mask bytes the memo holds before it stops taking entries.
pub(crate) const MAX_MEMO_BYTES: usize = 64 << 20;

/// What a paint-route mask build depends on: the group stream, the
/// `/SMask` entries other than `/G` as written, the inherited resources
/// (by address: they live for the whole render; null when the group has
/// its own), the transform, the buffer size and whether the canvas
/// records an export (only then is there a source).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MaskKey {
    group: ObjId,
    smask: String,
    resources: usize,
    ctm: [u64; 6],
    size: (u32, u32),
    records: bool,
}

impl MaskKey {
    /// The key for one build; `ctm` is compared bit for bit in `f64`, so
    /// only an identical transform reuses a mask, at deep zoom too.
    pub(crate) fn new(
        group: ObjId,
        smask: String,
        resources: *const (),
        ctm: Mat64,
        size: (u32, u32),
        records: bool,
    ) -> Self {
        let Mat64 {
            sx,
            kx,
            ky,
            sy,
            tx,
            ty,
        } = ctm;
        Self {
            group,
            smask,
            resources: resources as usize,
            ctm: [sx, kx, ky, sy, tx, ty].map(f64::to_bits),
            size,
            records,
        }
    }
}

/// The masks built so far in one render, up to [`MAX_MEMO_BYTES`].
#[derive(Debug, Default)]
pub(crate) struct MaskMemo {
    masks: RefCell<HashMap<MaskKey, Built>>,
    bytes: std::cell::Cell<usize>,
}

impl MaskMemo {
    /// A copy of the mask built for `key`, if one was kept.
    pub(crate) fn get(&self, key: &MaskKey) -> Option<Built> {
        self.masks.borrow().get(key).cloned()
    }

    /// Keep `built` unless the memo is full.
    pub(crate) fn insert(&self, key: MaskKey, built: &Built) {
        let bytes = self.bytes.get().saturating_add(built.0.data().len());
        if bytes > MAX_MEMO_BYTES {
            return;
        }
        self.bytes.set(bytes);
        self.masks.borrow_mut().insert(key, built.clone());
    }
}

#[cfg(test)]
// Test code: a failed expectation should panic with its message.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    fn key(n: u32) -> MaskKey {
        MaskKey::new(
            ObjId::new(n, 0),
            String::new(),
            std::ptr::null(),
            Mat64::IDENTITY,
            (4, 4),
            false,
        )
    }

    #[test]
    fn a_stored_mask_is_returned_for_its_key_only() {
        let memo = MaskMemo::default();
        memo.insert(key(1), &(Mask::new(4, 4).unwrap(), None));
        assert_eq!(memo.get(&key(1)).map(|m| m.0.data().len()), Some(16));
        assert!(memo.get(&key(2)).is_none());
    }

    #[test]
    fn the_memo_stops_taking_masks_when_full() {
        let memo = MaskMemo::default();
        memo.bytes.set(MAX_MEMO_BYTES - 8);
        memo.insert(key(1), &(Mask::new(4, 4).unwrap(), None));
        assert!(memo.get(&key(1)).is_none());
    }
}
