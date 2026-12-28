//! The hasher for `TintCache`: a seeded SplitMix64 finaliser over the packed
//! sample tuple.
//!
//! The cache is probed once per texel, and on a photograph nearly every
//! probe misses, so SipHash's cost was a large share of decoding an
//! ICC-tagged image. The per-cache random seed keeps a crafted image from
//! choosing keys that collide: the finaliser is a bijection, so without the
//! seed a file could invert it.

use std::hash::{BuildHasher, Hasher};

/// Builds [`TintHasher`]s that share one per-cache random seed.
#[derive(Clone)]
pub(super) struct TintHash(u64);

impl TintHash {
    /// A builder with a fresh seed drawn from the standard library's
    /// per-process random keys.
    pub(super) fn new() -> Self {
        Self(std::hash::RandomState::new().hash_one(0x7105_u64))
    }
}

impl BuildHasher for TintHash {
    type Hasher = TintHasher;

    fn build_hasher(&self) -> TintHasher {
        TintHasher(self.0)
    }
}

/// Hashes one `u64` key; other writes fold their bytes in.
pub(super) struct TintHasher(u64);

impl Hasher for TintHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u64(&mut self, k: u64) {
        let mut z = (self.0 ^ k).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        self.0 = z ^ (z >> 31);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
