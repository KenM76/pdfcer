//! Typed lane operations and their one-lane semantics (ISO 32000-1 §7.10.5.2,
//! Table 42). Every value is carried as an `f64`: an integer exactly, a
//! boolean as `0.0` or `1.0`.

/// The static type of a value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Ty {
    Int,
    Real,
    Bool,
}

/// Relation bits of a comparison: which orderings make it true.
pub(crate) const LT: u8 = 1;
pub(crate) const EQ: u8 = 2;
pub(crate) const GT: u8 = 4;
/// Unordered: at least one operand is NaN.
pub(crate) const UN: u8 = 8;
pub(crate) const ALL: u8 = 15;

const IMIN: f64 = -2_147_483_648.0;
const IMAX: f64 = 2_147_483_647.0;

/// One operation on lanes. The `I`, `R` and `B` suffixes name the operand
/// type the compiler proved.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Kop {
    AddI,
    SubI,
    MulI,
    AddR,
    SubR,
    MulR,
    Div,
    Idiv,
    Mod,
    Atan,
    Exp,
    /// True where the relation of the operands is in the mask.
    Cmp(u8),
    AndB,
    OrB,
    XorB,
    AndI,
    OrI,
    XorI,
    Shift,
    NegI,
    NegR,
    AbsI,
    AbsR,
    Ceil,
    Floor,
    Round,
    Trunc,
    Sqrt,
    Sin,
    Cos,
    Ln,
    Log,
    Cvi,
    NotB,
    NotI,
    /// The operand unchanged: a move, or `cvr` of an integer.
    Copy,
}

/// Whether `r` is not an `i32` value.
pub(crate) fn outside(r: f64) -> bool {
    !(IMIN..=IMAX).contains(&r)
}

// Each function returns the result and whether the lane must leave compiled
// evaluation: the interpreter would raise an error there, or would change the
// value's type (integer overflow promotes to real).

/// The product is exact when it fits an `i32`, and rounding cannot carry an
/// out-of-range product back into range. `+ 0.0` turns `-0.0` into `0.0`.
#[inline(always)]
pub(crate) fn mul_i(a: f64, b: f64) -> (f64, bool) {
    let r = a * b + 0.0;
    (r, outside(r))
}
/// `div`, flagged for a zero divisor.
#[inline(always)]
pub(crate) fn div(a: f64, b: f64) -> (f64, bool) {
    (a / b, b == 0.0)
}
/// `a / b` rounded to `f64` never crosses an integer for `i32` operands, so
/// truncating it gives the integer quotient.
#[inline(always)]
pub(crate) fn idiv(a: f64, b: f64) -> (f64, bool) {
    let bad = b == 0.0 || (a == IMIN && b == -1.0);
    (f64::from((a / b) as i32), bad)
}
/// `mod`, flagged for a zero divisor.
#[inline(always)]
pub(crate) fn modulo(a: f64, b: f64) -> (f64, bool) {
    let bad = b == 0.0 || (a == IMIN && b == -1.0);
    let q = f64::from((a / b) as i32);
    (a - q * b, bad)
}
/// `atan` in degrees, 0 to 360; flagged when both operands are zero.
#[inline(always)]
pub(crate) fn atan(num: f64, den: f64) -> (f64, bool) {
    let degrees = num.atan2(den).to_degrees();
    let r = if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees + 0.0
    };
    (r, num == 0.0 && den == 0.0)
}
/// `exp`, flagged when the result is not finite.
#[inline(always)]
pub(crate) fn exp(base: f64, exponent: f64) -> (f64, bool) {
    let r = base.powf(exponent);
    (r, !r.is_finite())
}
/// 1 when the ordering of `a` and `b` is in `mask`, else 0.
#[inline(always)]
pub(crate) fn cmp(mask: u8, a: f64, b: f64) -> f64 {
    let rel = if a < b {
        LT
    } else if a == b {
        EQ
    } else if a > b {
        GT
    } else {
        UN
    };
    f64::from(u8::from(mask & rel != 0))
}
/// A truth value as a lane: 1 or 0.
#[inline(always)]
pub(crate) fn flag(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}
/// `f` over two integer lanes.
#[inline(always)]
pub(crate) fn int2(a: f64, b: f64, f: impl Fn(i32, i32) -> i32) -> f64 {
    f64::from(f(a as i32, b as i32))
}
/// `bitshift`: a logical shift of the 32-bit pattern, left for a positive
/// count; a count of 32 or more either way gives 0.
#[inline(always)]
pub(crate) fn shift(a: f64, s: f64) -> f64 {
    let value = (a as i32).cast_unsigned();
    let by = (s as i32).unsigned_abs();
    let shifted = if by >= 32 {
        0
    } else if s >= 0.0 {
        value << by
    } else {
        value >> by
    };
    f64::from(shifted.cast_signed())
}
/// `neg` of an integer, flagged when the result leaves `i32`.
#[inline(always)]
pub(crate) fn neg_i(a: f64) -> (f64, bool) {
    (0.0 - a, a == IMIN)
}
/// `abs` of an integer, flagged when the result leaves `i32`.
#[inline(always)]
pub(crate) fn abs_i(a: f64) -> (f64, bool) {
    (a.abs(), a == IMIN)
}
/// `round`: to the nearest integer, halves upward.
#[inline(always)]
pub(crate) fn round(a: f64) -> f64 {
    (a + 0.5).floor()
}
/// `sqrt`, flagged for a negative operand.
#[inline(always)]
pub(crate) fn sqrt(a: f64) -> (f64, bool) {
    (a.sqrt(), a < 0.0)
}
/// `sin` of an angle in degrees.
#[inline(always)]
pub(crate) fn sin(a: f64) -> f64 {
    a.to_radians().sin()
}
/// `cos` of an angle in degrees.
#[inline(always)]
pub(crate) fn cos(a: f64) -> f64 {
    a.to_radians().cos()
}
/// `ln`, flagged for an operand that is not positive.
#[inline(always)]
pub(crate) fn ln(a: f64) -> (f64, bool) {
    (a.ln(), a <= 0.0)
}
/// `log`, flagged for an operand that is not positive.
#[inline(always)]
pub(crate) fn log(a: f64) -> (f64, bool) {
    (a.log10(), a <= 0.0)
}
/// `cvi`: truncation toward zero, flagged when it leaves `i32`.
#[inline(always)]
pub(crate) fn cvi(a: f64) -> (f64, bool) {
    let t = a.trunc();
    (f64::from(t as i32), !t.is_finite() || outside(t))
}
/// Bitwise `not` of an integer.
#[inline(always)]
pub(crate) fn not_i(a: f64) -> f64 {
    f64::from(!(a as i32))
}

impl Kop {
    /// The result type.
    pub(crate) fn ty(self) -> Ty {
        use Kop as K;
        match self {
            K::AddI | K::SubI | K::MulI | K::Idiv | K::Mod | K::AndI | K::OrI | K::XorI => Ty::Int,
            K::Shift | K::NegI | K::AbsI | K::Cvi | K::NotI => Ty::Int,
            K::Cmp(_) | K::AndB | K::OrB | K::XorB | K::NotB => Ty::Bool,
            _ => Ty::Real,
        }
    }

    /// Whether a lane can leave compiled evaluation at this operation: the
    /// interpreter raises an error there, or gives an integer operation a
    /// real result, which the types assumed for what follows do not allow
    /// for. Such an operation is kept even when nothing reads its result,
    /// because what the interpreter then does with that result is not known.
    pub(crate) fn fallible(self) -> bool {
        use Kop as K;
        matches!(
            self,
            K::Div
                | K::Idiv
                | K::Mod
                | K::Atan
                | K::Exp
                | K::Sqrt
                | K::Ln
                | K::Log
                | K::Cvi
                | K::AddI
                | K::SubI
                | K::MulI
                | K::NegI
                | K::AbsI
        )
    }

    /// Whether the operands may be exchanged.
    pub(crate) fn commutes(self) -> bool {
        use Kop as K;
        matches!(
            self,
            K::AddI
                | K::AddR
                | K::MulI
                | K::MulR
                | K::AndB
                | K::OrB
                | K::XorB
                | K::AndI
                | K::OrI
                | K::XorI
        )
    }

    /// Relative cost of one lane, for work accounting.
    pub(crate) fn weight(self) -> u32 {
        use Kop as K;
        match self {
            K::Sin | K::Cos | K::Atan | K::Exp | K::Ln | K::Log => 24,
            K::Div | K::Idiv | K::Mod | K::Sqrt => 6,
            K::AddI | K::SubI | K::MulI | K::Cvi | K::Shift => 2,
            _ => 1,
        }
    }

    /// Whether this operation takes two operands.
    pub(crate) fn binary(self) -> bool {
        use Kop as K;
        !matches!(
            self,
            K::NegI
                | K::NegR
                | K::AbsI
                | K::AbsR
                | K::Ceil
                | K::Floor
                | K::Round
                | K::Trunc
                | K::Sqrt
                | K::Sin
                | K::Cos
                | K::Ln
                | K::Log
                | K::Cvi
                | K::NotB
                | K::NotI
                | K::Copy
        )
    }
}
