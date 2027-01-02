//! Inline arithmetic with the exact results of the library routines it
//! replaces, for loops that run per pixel.

/// Bits an `f64` mantissa holds beyond an `f32`'s.
const EXTRA: u64 = (1 << 29) - 1;
/// Those bits when a value lies exactly halfway between two `f32`s.
const HALFWAY: u64 = 1 << 28;

/// Fused multiply-add on `f32`.
///
/// [`f32::mul_add`] is a library call on targets built without a fused
/// instruction, which the compositing loops make dozens of times a pixel.
pub trait FusedMulAdd {
    /// `self * b + c`, rounded once. Bit-identical to [`f32::mul_add`] for
    /// every input (a NaN result is a NaN, of unspecified payload).
    #[must_use]
    fn fused(self, b: f32, c: f32) -> f32;
}

impl FusedMulAdd for f32 {
    /// The product of two `f32`s is exact in `f64`, so only the sum rounds
    /// before the narrowing does. Two roundings can differ from one only when
    /// the sum landed on a narrowing tie; below the smallest normal `f32` the
    /// tie sits at other bits. Both cases take the library call.
    #[inline]
    fn fused(self, b: f32, c: f32) -> f32 {
        let wide = f64::from(self) * f64::from(b) + f64::from(c);
        let tiny = wide != 0.0 && wide.abs() < f64::from(f32::MIN_POSITIVE);
        if tiny || wide.to_bits() & EXTRA == HALFWAY {
            return self.mul_add(b, c);
        }
        #[allow(clippy::cast_possible_truncation)] // the one intended rounding
        let narrow = wide as f32;
        narrow
    }
}

/// `v.round() as u8`: nearest byte, halves up, saturating, NaN to zero.
#[inline]
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // saturates
pub fn round_to_u8(v: f32) -> u8 {
    let whole = v as u8;
    // Exact: both operands are within a factor of two, or `whole` is zero.
    whole.saturating_add(u8::from(v - f32::from(whole) >= 0.5))
}

#[cfg(test)]
#[allow(clippy::suboptimal_flops)]
mod tests {
    use super::{FusedMulAdd, round_to_u8};

    fn same(a: f32, b: f32, c: f32) {
        let (fast, want) = (a.fused(b, c), a.mul_add(b, c));
        assert!(
            fast.to_bits() == want.to_bits() || (fast.is_nan() && want.is_nan()),
            "{a:e} * {b:e} + {c:e}: {fast:e} against {want:e}"
        );
    }

    /// A repeatable bit source (xorshift64*).
    fn bits(state: &mut u64) -> u32 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        u32::try_from(state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32).unwrap_or(0)
    }

    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn round_to_u8_equals_the_library_rounding() {
        // Every f32 bit pattern in steps, then every neighbour of a half.
        let steps = (0..=u32::MAX / 977).map(|i| f32::from_bits(i * 977));
        let halves = (0..=257_u16).flat_map(|n| {
            let h = f32::from(n) + 0.5;
            [h.next_down().next_down(), h.next_down(), h, h.next_up()]
        });
        for v in steps.chain(halves).chain([0.499_999_97, 1.0, 255.0]) {
            assert_eq!(round_to_u8(v), v.round() as u8, "{v:e}");
        }
    }

    #[test]
    fn fused_equals_mul_add_on_unit_tints_and_arbitrary_bits() {
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..2_000_000 {
            let mut unit = || f32::from_bits(0x3F80_0000 | bits(&mut state) >> 9) - 1.0;
            let (a, b, c) = (unit(), unit(), unit());
            same(a, b, c);
            same(a, b - c, c);
            same(a, -b, a + b);
            let mut any = || f32::from_bits(bits(&mut state));
            same(any(), any(), any());
        }
    }

    #[test]
    fn fused_equals_mul_add_where_two_roundings_differ() {
        // (1 + e)(1 - e) is a hair under one; scaled to half of `c`'s last
        // place, the exact sum lies just off a narrowing tie, and rounding
        // to f64 first loses which side.
        let mut differed = 0_u32;
        for k in 15..=23 {
            let e = 0.5_f32.powi(k);
            for scale in -30..=30 {
                let (a, b) = ((1.0 + e) * 2.0_f32.powi(scale), 1.0 - e);
                for low in 0..4_u32 {
                    let c = f32::from_bits(0x3F80_0000 | low) * 2.0_f32.powi(scale + 24);
                    for (b, c) in [(b, c), (-b, c), (b, -c), (-b, -c)] {
                        same(a, b, c);
                        #[allow(clippy::cast_possible_truncation)]
                        let twice = (f64::from(a) * f64::from(b) + f64::from(c)) as f32;
                        differed += u32::from(twice.to_bits() != a.mul_add(b, c).to_bits());
                    }
                }
            }
        }
        assert!(differed > 0, "no input exercised the tie");
    }

    #[test]
    fn fused_equals_mul_add_below_the_normal_range() {
        let mut state = 0x0F0F_1234_5678_9ABC;
        for _ in 0..1_000_000 {
            let a = f32::from_bits((bits(&mut state) % 0x0100_0000) | 0x2000_0000);
            let b = f32::from_bits((bits(&mut state) % 0x0100_0000) | 0x1F00_0000);
            let c = f32::from_bits(bits(&mut state) % 0x0100_0000);
            same(a, b, c);
            same(a, b, -c);
        }
    }
}
