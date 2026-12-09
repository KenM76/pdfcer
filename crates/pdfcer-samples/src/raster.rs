//! The packed sample layout of ISO 32000-2 §8.9.3.

/// The layout of a sample buffer (§8.9.3).
#[derive(Debug, Clone, Copy)]
#[doc(hidden)] // workspace-internal: pdfcer-core
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub components: u32,
    pub bpc: u32,
    /// Paper is the all-ones sample (additive and grey spaces, image masks)
    /// rather than all-zeros (subtractive spaces).
    pub paper_is_ones: bool,
    /// Samples are palette indices (§8.6.6.3): never blended, and ink is
    /// any pixel that differs from the background.
    pub indexed: bool,
}

impl Raster {
    /// Bytes per packed row, padded to a whole byte (§8.9.3).
    pub fn row_bytes(&self) -> usize {
        (self.width as usize)
            .saturating_mul(self.components as usize)
            .saturating_mul(self.bpc as usize)
            .div_ceil(8)
    }

    /// The largest sample value at this bit depth.
    pub fn max(&self) -> u32 {
        1u32.checked_shl(self.bpc)
            .map_or(u32::MAX, |m| m.saturating_sub(1))
    }

    /// The byte holding sample `c` of pixel `(x, y)` and the sample's bit
    /// offset within it; `None` when the position overflows, which no buffer
    /// can hold.
    fn locate(&self, x: u32, y: u32, c: u32) -> Option<(usize, u32)> {
        let row = (y as usize).checked_mul(self.row_bytes())?;
        let index = (x as usize)
            .checked_mul(self.components as usize)?
            .checked_add(c as usize)?
            .checked_mul(self.bpc as usize)?;
        let bit = u32::try_from(index % 8).ok()?;
        Some((row.checked_add(index / 8)?, bit))
    }

    /// The left shift that places a sub-byte sample at bit offset `bit`;
    /// `None` for a depth that does not pack into bytes.
    fn sub_byte_shift(bpc: u32, bit: u32) -> Option<u32> {
        8u32.checked_sub(bpc)?.checked_sub(bit)
    }

    /// Sample `c` of pixel `(x, y)`; 0 when out of the buffer.
    pub fn get(&self, samples: &[u8], x: u32, y: u32, c: u32) -> u32 {
        let Some((at, bit)) = self.locate(x, y, c) else {
            return 0;
        };
        let byte_at = |i: Option<usize>| i.and_then(|i| samples.get(i)).copied().unwrap_or(0);
        match self.bpc {
            16 => {
                let hi = byte_at(Some(at));
                let lo = byte_at(at.checked_add(1));
                u32::from(u16::from_be_bytes([hi, lo]))
            }
            8 => u32::from(byte_at(Some(at))),
            bpc => {
                let byte = u32::from(byte_at(Some(at)));
                Self::sub_byte_shift(bpc, bit)
                    .and_then(|shift| byte.checked_shr(shift))
                    .map_or(0, |v| v & self.max())
            }
        }
    }

    /// Write sample `c` of pixel `(x, y)`; ignored when out of the buffer.
    pub fn put(&self, samples: &mut [u8], x: u32, y: u32, c: u32, value: u32) {
        let Some((at, bit)) = self.locate(x, y, c) else {
            return;
        };
        match self.bpc {
            16 => {
                let [hi, lo] = u16::try_from(value).unwrap_or(u16::MAX).to_be_bytes();
                if let Some(b) = samples.get_mut(at) {
                    *b = hi;
                }
                if let Some(b) = at.checked_add(1).and_then(|i| samples.get_mut(i)) {
                    *b = lo;
                }
            }
            8 => {
                if let Some(b) = samples.get_mut(at) {
                    *b = u8::try_from(value).unwrap_or(u8::MAX);
                }
            }
            bpc => {
                let Some(shift) = Self::sub_byte_shift(bpc, bit) else {
                    return;
                };
                let shl = |v: u32| v.checked_shl(shift).unwrap_or(0);
                let mask = shl(self.max());
                if let Some(b) = samples.get_mut(at) {
                    let cleared = u32::from(*b) & !mask;
                    *b = u8::try_from(cleared | (shl(value) & mask)).unwrap_or(0);
                }
            }
        }
    }

    /// Whether pixel `(x, y)` is ink: its mean sample is nearer full ink than
    /// paper, or for an indexed image, it is not the background.
    pub(crate) fn is_ink(&self, samples: &[u8], x: u32, y: u32, background: &[u32]) -> bool {
        if self.indexed {
            return (0..self.components)
                .zip(background)
                .any(|(c, &b)| self.get(samples, x, y, c) != b);
        }
        let sum = (0..self.components)
            .map(|c| u64::from(self.get(samples, x, y, c)))
            .fold(0u64, u64::saturating_add);
        // Each sample is at most `max`, so `sum <= full` and neither the
        // product nor the difference saturates.
        let full = u64::from(self.max()).saturating_mul(u64::from(self.components));
        let level = if self.paper_is_ones {
            full.saturating_sub(sum)
        } else {
            sum
        };
        // `level * 2 > full`, without the doubling.
        level > full.saturating_sub(level)
    }
}
