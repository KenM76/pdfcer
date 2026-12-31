//! Bit-level decoding of a mesh-shading stream (ISO 32000-2 §8.7.4.5.5,
//! `MSH3`, `MSH4`, `MSH5`, `MSH6`, `MSH11`, `MSH12`, `MSH-A1`).
/// An MSB-first bit reader over a decoded mesh stream.
///
/// `MSH3`, verbatim: the data for each vertex is read *"in sequence from
/// higher-order to lower-order bit positions"*. So bit 7 of byte 0 is the
/// first bit of the stream, fields are big-endian within themselves, and a
/// field may straddle a byte boundary without changing that rule.
///
/// Written as a plain loop rather than a word-at-a-time shift because the
/// legal widths are `1, 2, 4, 8, 12, 16, 24, 32` (`MSH4`) — several of
/// which are not byte multiples — and a word-at-a-time reader has to
/// special-case exactly those. At the volumes involved (a 188 kB stream is
/// ~1.5 M bit reads) the loop is not the cost.
pub(super) struct BitReader<'a> {
    data: &'a [u8],
    /// Position in **bits** from the start of `data`.
    pos: usize,
}

impl<'a> BitReader<'a> {
    /// Starts reading at the first bit of `data`.
    pub(super) const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Bits still unread.
    pub(super) const fn remaining(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.pos)
    }

    /// Read `bits` bits as an unsigned integer, MSB first.
    ///
    /// Returns `None` when fewer than `bits` bits remain — which is how the
    /// callers detect the partial tail `MSH-N2` leaves undefined.
    pub(super) fn read(&mut self, bits: u32) -> Option<u64> {
        if bits == 0 || bits > 32 || self.remaining() < bits as usize {
            return None;
        }
        let mut value: u64 = 0;
        for _ in 0..bits {
            let &byte = self.data.get(self.pos >> 3)?;
            let bit = (byte >> (7 - (self.pos & 7))) & 1;
            value = (value << 1) | u64::from(bit);
            self.pos += 1;
        }
        Some(value)
    }

    /// Advance to the next byte boundary, discarding the pad bits.
    ///
    /// `MSH12`, verbatim: *"the last data byte for each vertex is padded at
    /// the end with extra bits, **which shall be ignored**."* Ignored, not
    /// zero — a writer may put anything there and a reader may not check.
    pub(super) const fn align(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }

    /// Step over `bits` bits unread.
    pub(super) const fn skip(&mut self, bits: usize) {
        self.pos = self.pos.saturating_add(bits);
    }
}

/// Map a raw field to its decoded value (`MSH11`).
///
/// > `y = Dmin + x × (Dmax − Dmin) / (2ⁿ − 1)`
///
/// `Dmin > Dmax` is legal — the map simply takes a negative slope, exactly
/// as it does for an image `/Decode` (§8.9.5.2). The `n` used here is the
/// width of *this* field: `BitsPerCoordinate` for `x`/`y`,
/// `BitsPerComponent` for a colour component. **They are different values
/// in the same record**, and using one for both is the classic parse bug
/// this signature is shaped to make hard.
pub(super) fn decode_field(raw: u64, bits: u32, range: [f32; 2]) -> f32 {
    // `1 << 32` would overflow a u32 and `(1u64 << bits) - 1` is exact for
    // every legal width, including 32.
    let max = (1u64 << bits) - 1;
    #[allow(clippy::cast_precision_loss)]
    let frac = raw as f64 / max as f64;
    let lo = f64::from(range[0]);
    let hi = f64::from(range[1]);
    #[allow(clippy::cast_possible_truncation)]
    {
        frac.mul_add(hi - lo, lo) as f32
    }
}

/// `/Decode`'s `x` and `y` ranges read in `f64`, and the shading-space point
/// a deep-zoom paint stores every coordinate relative to (MSH11). Narrowing a
/// page coordinate to `f32` before the subtraction would place it to only
/// `ulp(x)`, thousands of pixels at deep zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CoordShift {
    pub(crate) ranges: [[f64; 2]; 2],
    pub(crate) origin: [f64; 2],
}

/// [`decode_field`] in `f64`, minus `origin`, narrowed last.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(super) fn decode_shifted(raw: u64, bits: u32, [lo, hi]: [f64; 2], origin: f64) -> f32 {
    let frac = raw as f64 / ((1u64 << bits) - 1) as f64;
    (frac.mul_add(hi - lo, lo) - origin) as f32
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------
    // MSH3 — bit order
    // -----------------------------------------------------------------

    #[test]
    fn bits_are_read_most_significant_first() {
        // 0b1011_0010 read as 4 + 4 must give 0b1011 then 0b0010, not the
        // other way round. MSH3: "reading in sequence from higher-order to
        // lower-order bit positions".
        let mut r = BitReader::new(&[0b1011_0010]);
        assert_eq!(r.read(4), Some(0b1011));
        assert_eq!(r.read(4), Some(0b0010));
        assert_eq!(r.read(1), None);
    }

    #[test]
    fn a_field_may_straddle_a_byte_boundary() {
        // 12-bit coordinates are legal (MSH4) and are exactly the case a
        // word-at-a-time reader gets wrong.
        let mut r = BitReader::new(&[0xAB, 0xCD, 0xEF]);
        assert_eq!(r.read(12), Some(0xABC));
        assert_eq!(r.read(12), Some(0xDEF));
    }

    #[test]
    fn align_discards_to_the_next_byte_and_is_a_no_op_when_already_aligned() {
        let mut r = BitReader::new(&[0xFF, 0x00, 0xFF]);
        assert_eq!(r.read(3), Some(0b111));
        r.align();
        assert_eq!(r.pos, 8);
        r.align();
        assert_eq!(r.pos, 8, "aligning twice must not skip a whole byte");
    }

    // -----------------------------------------------------------------
    // MSH11 — /Decode
    // -----------------------------------------------------------------

    #[test]
    fn decode_maps_the_endpoints_exactly() {
        assert!((decode_field(0, 8, [10.0, 20.0]) - 10.0).abs() < 1e-5);
        assert!((decode_field(255, 8, [10.0, 20.0]) - 20.0).abs() < 1e-5);
        // 32 bits is the widest legal coordinate and the one where a
        // `1 << bits` in u32 would overflow.
        assert!((decode_field(u64::from(u32::MAX), 32, [0.0, 1.0]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn decode_accepts_an_inverted_range() {
        // Dmin > Dmax is legal for the same reason it is for an image
        // /Decode: the map simply takes a negative slope.
        assert!((decode_field(0, 8, [1.0, 0.0]) - 1.0).abs() < 1e-5);
        assert!((decode_field(255, 8, [1.0, 0.0]) - 0.0).abs() < 1e-5);
    }
}
