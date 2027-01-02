//! A fixed-size memo of colour conversions in front of an image's texel loop.
//!
//! Direct-mapped and small enough to stay in cache; a displaced entry is
//! asked for again. So the conversion behind it must be pure, or must itself
//! remember every tuple, as `TintCache` does to count diagnostics once.

/// Answers by packed raw sample tuple.
pub(super) struct ColourMemo<T> {
    /// Empty until the first answer, which then fills every slot: a slot
    /// always holds a real pair, so no key is reserved for "vacant".
    slots: Vec<(u32, T)>,
    bits: u32,
}

impl<T: Copy> ColourMemo<T> {
    /// Slots for the largest image, as a power of two.
    const MAX_BITS: u32 = 14;

    /// A memo sized for an image of `texels`.
    pub(super) fn new(texels: usize) -> Self {
        Self {
            slots: Vec::new(),
            bits: texels.max(2).ilog2().clamp(1, Self::MAX_BITS),
        }
    }

    /// The answer for `key`, from `convert` when its slot holds another.
    #[inline]
    pub(super) fn get(&mut self, key: u32, convert: impl FnOnce() -> T) -> T {
        // Fibonacci hashing: neighbouring colours land in different slots.
        let at = (key.wrapping_mul(0x9E37_79B1) >> (32 - self.bits)) as usize;
        match self.slots.get_mut(at) {
            Some((seen, answer)) if *seen == key => *answer,
            Some(slot) => {
                let answer = convert();
                *slot = (key, answer);
                answer
            }
            None => {
                let answer = convert();
                self.slots = vec![(key, answer); 1 << self.bits];
                answer
            }
        }
    }
}

/// Up to four 8-bit samples as one key.
#[inline]
pub(super) fn pack(raw: [u8; 4]) -> u32 {
    u32::from_le_bytes(raw)
}
