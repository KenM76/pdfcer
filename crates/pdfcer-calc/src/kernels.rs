//! Lane loops: one operation applied to every lane of a group. Constant
//! folding runs the same code on a single lane, so a folded value is the
//! value the loop would have produced.

use crate::kop::{self, EQ, GT, Kop, LT, UN};

/// Where an operand's lanes come from.
#[derive(Clone, Copy)]
pub(crate) enum Src<'a> {
    Lanes(&'a [f64]),
    /// The same value in every lane.
    Imm(f64),
    /// The destination register, read before it is written.
    Dst,
}

macro_rules! put {
    ($d:expr, $fl:expr, $r:expr) => {{
        let (v, bad) = $r;
        *$d = v;
        *$fl |= u8::from(bad);
    }};
}

/// `d = f(a, b)` per lane; a lane whose result carries `true` is flagged.
#[inline(always)]
fn each2(
    d: &mut [f64],
    fl: &mut [u8],
    a: Src<'_>,
    b: Src<'_>,
    f: impl Fn(f64, f64) -> (f64, bool),
) {
    let lanes = d.iter_mut().zip(fl.iter_mut());
    match (a, b) {
        (Src::Lanes(a), Src::Lanes(b)) => {
            for (((d, fl), &a), &b) in lanes.zip(a).zip(b) {
                put!(d, fl, f(a, b));
            }
        }
        (Src::Lanes(a), Src::Imm(b)) => {
            for ((d, fl), &a) in lanes.zip(a) {
                put!(d, fl, f(a, b));
            }
        }
        (Src::Imm(a), Src::Lanes(b)) => {
            for ((d, fl), &b) in lanes.zip(b) {
                put!(d, fl, f(a, b));
            }
        }
        (Src::Lanes(a), Src::Dst) => {
            for ((d, fl), &a) in lanes.zip(a) {
                put!(d, fl, f(a, *d));
            }
        }
        (Src::Dst, Src::Lanes(b)) => {
            for ((d, fl), &b) in lanes.zip(b) {
                put!(d, fl, f(*d, b));
            }
        }
        (Src::Dst, Src::Imm(b)) => {
            for (d, fl) in lanes {
                put!(d, fl, f(*d, b));
            }
        }
        (Src::Imm(a), Src::Dst) => {
            for (d, fl) in lanes {
                put!(d, fl, f(a, *d));
            }
        }
        (Src::Dst, Src::Dst) => {
            for (d, fl) in lanes {
                put!(d, fl, f(*d, *d));
            }
        }
        (Src::Imm(a), Src::Imm(b)) => {
            let r = f(a, b);
            for (d, fl) in lanes {
                put!(d, fl, r);
            }
        }
    }
}

#[inline(always)]
fn each1(d: &mut [f64], fl: &mut [u8], a: Src<'_>, f: impl Fn(f64) -> (f64, bool)) {
    let lanes = d.iter_mut().zip(fl.iter_mut());
    match a {
        Src::Lanes(a) => {
            for ((d, fl), &a) in lanes.zip(a) {
                put!(d, fl, f(a));
            }
        }
        Src::Dst => {
            for (d, fl) in lanes {
                put!(d, fl, f(*d));
            }
        }
        Src::Imm(a) => {
            let r = f(a);
            for (d, fl) in lanes {
                put!(d, fl, r);
            }
        }
    }
}

// The negated forms differ from the reversed comparison: they are true when
// an operand is NaN, which is what the complement of a relation means.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn compare(mask: u8, d: &mut [f64], fl: &mut [u8], a: Src<'_>, b: Src<'_>) {
    const LE: u8 = LT | EQ;
    const GE: u8 = GT | EQ;
    const NE: u8 = LT | GT | UN;
    const NLT: u8 = GE | UN;
    const NLE: u8 = GT | UN;
    const NGT: u8 = LE | UN;
    const NGE: u8 = LT | UN;
    match mask {
        LT => each2(d, fl, a, b, |x, y| (kop::flag(x < y), false)),
        LE => each2(d, fl, a, b, |x, y| (kop::flag(x <= y), false)),
        GT => each2(d, fl, a, b, |x, y| (kop::flag(x > y), false)),
        GE => each2(d, fl, a, b, |x, y| (kop::flag(x >= y), false)),
        EQ => each2(d, fl, a, b, |x, y| (kop::flag(x == y), false)),
        NE => each2(d, fl, a, b, |x, y| (kop::flag(x != y), false)),
        NLT => each2(d, fl, a, b, |x, y| (kop::flag(!(x < y)), false)),
        NLE => each2(d, fl, a, b, |x, y| (kop::flag(!(x <= y)), false)),
        NGT => each2(d, fl, a, b, |x, y| (kop::flag(!(x > y)), false)),
        NGE => each2(d, fl, a, b, |x, y| (kop::flag(!(x >= y)), false)),
        _ => each2(d, fl, a, b, |x, y| (kop::cmp(mask, x, y), false)),
    }
}

/// Flag the lanes of `d` that no longer hold an `i32`. The values are sums
/// of integers, so none is NaN and the extremes decide for the whole group.
fn flag_outside(d: &[f64], fl: &mut [u8]) {
    // Eight running extremes: one would chain every lane behind the last.
    let (mut los, mut his) = ([0.0f64; 8], [0.0f64; 8]);
    let (chunks, tail) = d.as_chunks::<8>();
    for chunk in chunks {
        for ((lo, hi), &v) in los.iter_mut().zip(&mut his).zip(chunk) {
            *lo = if v < *lo { v } else { *lo };
            *hi = if v > *hi { v } else { *hi };
        }
    }
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for &v in los.iter().chain(&his).chain(tail) {
        lo = if v < lo { v } else { lo };
        hi = if v > hi { v } else { hi };
    }
    if kop::outside(lo) || kop::outside(hi) {
        for (fl, &v) in fl.iter_mut().zip(d) {
            *fl |= u8::from(kop::outside(v));
        }
    }
}

fn binary(op: Kop, d: &mut [f64], fl: &mut [u8], a: Src<'_>, b: Src<'_>) {
    use Kop as K;
    match op {
        K::AddI => {
            each2(d, fl, a, b, |x, y| (x + y, false));
            flag_outside(d, fl);
        }
        K::SubI => {
            each2(d, fl, a, b, |x, y| (x - y, false));
            flag_outside(d, fl);
        }
        K::MulI => each2(d, fl, a, b, kop::mul_i),
        K::AddR => each2(d, fl, a, b, |x, y| (x + y, false)),
        K::SubR => each2(d, fl, a, b, |x, y| (x - y, false)),
        K::MulR => each2(d, fl, a, b, |x, y| (x * y, false)),
        K::Div => each2(d, fl, a, b, kop::div),
        K::Idiv => each2(d, fl, a, b, kop::idiv),
        K::Mod => each2(d, fl, a, b, kop::modulo),
        K::Atan => each2(d, fl, a, b, kop::atan),
        K::Exp => each2(d, fl, a, b, kop::exp),
        K::AndB => each2(d, fl, a, b, |x, y| (kop::flag(x != 0.0 && y != 0.0), false)),
        K::OrB => each2(d, fl, a, b, |x, y| (kop::flag(x != 0.0 || y != 0.0), false)),
        K::XorB => each2(d, fl, a, b, |x, y| (kop::flag(x != y), false)),
        K::AndI => each2(d, fl, a, b, |x, y| (kop::int2(x, y, |p, q| p & q), false)),
        K::OrI => each2(d, fl, a, b, |x, y| (kop::int2(x, y, |p, q| p | q), false)),
        K::XorI => each2(d, fl, a, b, |x, y| (kop::int2(x, y, |p, q| p ^ q), false)),
        K::Shift => each2(d, fl, a, b, |x, y| (kop::shift(x, y), false)),
        _ => {}
    }
}

fn unary(op: Kop, d: &mut [f64], fl: &mut [u8], a: Src<'_>) {
    use Kop as K;
    match op {
        K::NegI => each1(d, fl, a, kop::neg_i),
        K::NegR => each1(d, fl, a, |x| (-x, false)),
        K::AbsI => each1(d, fl, a, kop::abs_i),
        K::AbsR => each1(d, fl, a, |x| (x.abs(), false)),
        K::Ceil => each1(d, fl, a, |x| (x.ceil(), false)),
        K::Floor => each1(d, fl, a, |x| (x.floor(), false)),
        K::Round => each1(d, fl, a, |x| (kop::round(x), false)),
        K::Trunc => each1(d, fl, a, |x| (x.trunc(), false)),
        K::Sqrt => each1(d, fl, a, kop::sqrt),
        K::Sin => each1(d, fl, a, |x| (kop::sin(x), false)),
        K::Cos => each1(d, fl, a, |x| (kop::cos(x), false)),
        K::Ln => each1(d, fl, a, kop::ln),
        K::Log => each1(d, fl, a, kop::log),
        K::Cvi => each1(d, fl, a, kop::cvi),
        K::NotB => each1(d, fl, a, |x| (kop::flag(x == 0.0), false)),
        K::NotI => each1(d, fl, a, |x| (kop::not_i(x), false)),
        _ => each1(d, fl, a, |x| (x, false)),
    }
}

/// Apply `op` to the lanes of `d`. `fl` has one flag per lane, set (never
/// cleared) where the lane must leave compiled evaluation.
pub(crate) fn run(op: Kop, d: &mut [f64], fl: &mut [u8], a: Src<'_>, b: Src<'_>) {
    match op {
        Kop::Cmp(mask) => compare(mask, d, fl, a, b),
        _ if op.binary() => binary(op, d, fl, a, b),
        _ => unary(op, d, fl, a),
    }
}

/// A binary operation on constants: the value, and whether it must not be
/// folded.
pub(crate) fn fold2(op: Kop, a: f64, b: f64) -> (f64, bool) {
    let (mut d, mut fl) = ([0.0], [0]);
    run(op, &mut d, &mut fl, Src::Imm(a), Src::Imm(b));
    let ([v], [bad]) = (d, fl);
    (v, bad != 0)
}

/// A unary operation on a constant; see [`fold2`].
pub(crate) fn fold1(op: Kop, a: f64) -> (f64, bool) {
    fold2(op, a, 0.0)
}
