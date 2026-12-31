//! Type 2 arithmetic, storage and conditional operators, which `read-fonts`
//! does not evaluate (Adobe TN5177 §4.4 arithmetic, §4.5 storage, §4.6
//! conditional).
//!
//! A glyph that uses them is flattened: subroutines are inlined, the operand
//! stack is simulated, and those operators are folded into the numbers they
//! leave, so the result holds only path, hint and `endchar` operators that
//! the evaluator draws. `random` is refused: its value is not reproducible.

use skrifa::raw::ps::cff::index::Index;
use skrifa::raw::ps::error::Error;

use super::{MAX_GLYPH_CHARSTRING_BYTES, MeteredError};

/// Subroutine calls nest at most this deep (TN5177 Appendix B).
const NESTING_LIMIT: u32 = 10;
/// The Type 2 argument stack depth (TN5177 Appendix B).
const STACK_LIMIT: usize = 48;
/// Elements in the transient array (TN5177 Appendix B).
const TRANSIENT: usize = 32;

/// `charstring` with its subroutines inlined and its arithmetic, storage and
/// conditional operators folded, charged against
/// [`MAX_GLYPH_CHARSTRING_BYTES`] like a metered draw; `None` when it uses
/// none of them.
pub(super) fn flatten(
    charstring: &[u8],
    global: &Index<'_>,
    local: &Index<'_>,
) -> Result<Option<Vec<u8>>, MeteredError> {
    let mut f = Folder {
        global,
        local,
        stack: Vec::new(),
        transient: [0.0; TRANSIENT],
        stems: 0,
        out: Vec::new(),
        spent: 0,
        ended: false,
        folded: false,
    };
    f.run(charstring, 0)?;
    Ok(f.folded.then_some(f.out))
}

struct Folder<'i, 'a> {
    global: &'i Index<'a>,
    local: &'i Index<'a>,
    stack: Vec<f64>,
    transient: [f64; TRANSIENT],
    stems: usize,
    out: Vec<u8>,
    spent: usize,
    ended: bool,
    folded: bool,
}

fn font(e: Error) -> MeteredError {
    MeteredError::Font(e)
}

impl<'a> Folder<'_, 'a> {
    fn run(&mut self, cs: &[u8], depth: u32) -> Result<(), MeteredError> {
        if depth > NESTING_LIMIT {
            return Err(font(Error::CharstringNestingDepthLimitExceeded));
        }
        self.spent = self.spent.saturating_add(cs.len().max(1));
        if self.spent > MAX_GLYPH_CHARSTRING_BYTES {
            return Err(MeteredError::Budget);
        }
        let mut at = 0;
        while let Some(&b0) = cs.get(at) {
            at += 1;
            match b0 {
                28 | 32.. => {
                    let (value, len) = number(b0, cs.get(at..).unwrap_or(&[]))?;
                    at += len;
                    self.push(value)?;
                }
                10 | 29 => {
                    let body = self.subr(b0 == 29)?;
                    self.run(body, depth + 1)?;
                }
                11 => return Ok(()),
                12 => {
                    let op = *cs.get(at).ok_or(font(Error::InvalidNumber))?;
                    at += 1;
                    self.escape(op)?;
                }
                _ => {
                    let mask = self.pass(&[b0])?;
                    let bytes = cs.get(at..at + mask).ok_or(font(Error::InvalidNumber))?;
                    self.out.extend_from_slice(bytes);
                    at += mask;
                }
            }
            if self.ended {
                return Ok(());
            }
            if self.out.len() > MAX_GLYPH_CHARSTRING_BYTES {
                return Err(MeteredError::Budget);
            }
        }
        Ok(())
    }

    /// The body `callsubr` / `callgsubr` names, its biased index popped
    /// (TN5176 §16).
    fn subr(&mut self, global: bool) -> Result<&'a [u8], MeteredError> {
        let index = if global { self.global } else { self.local };
        let bias = match index.count() {
            ..1240 => 107,
            1240..33900 => 1131,
            _ => 32768,
        };
        let n = self.pop()?;
        let at = usize::try_from(n as i64 + bias).map_err(|_| font(Error::MissingSubroutines))?;
        index.get(at).map_err(font)
    }

    /// Emits the stack and the operator `op` (a path or hint operator), and
    /// returns how many hint-mask bytes follow it in the charstring.
    fn pass(&mut self, op: &[u8]) -> Result<usize, MeteredError> {
        let mut mask = 0;
        match op {
            [1 | 3 | 18 | 23] => self.stems += self.stack.len() / 2,
            [19 | 20] => {
                self.stems += self.stack.len() / 2;
                mask = self.stems.div_ceil(8);
            }
            [14] => self.ended = true,
            [4..=8 | 21 | 22 | 24..=27 | 30 | 31] | [12, 0 | 34..=37] => {}
            [b, ..] => return Err(font(Error::InvalidCharstringOperator(*b))),
            [] => {}
        }
        for v in std::mem::take(&mut self.stack) {
            encode(v, &mut self.out)?;
        }
        self.out.extend_from_slice(op);
        Ok(mask)
    }

    fn escape(&mut self, op: u8) -> Result<(), MeteredError> {
        let truth = |b: bool| if b { 1.0 } else { 0.0 };
        match op {
            0 | 34..=37 => {
                self.pass(&[12, op])?;
                return Ok(());
            }
            3 | 4 | 10 | 11 | 12 | 15 | 24 => {
                let b = self.pop()?;
                let a = self.pop()?;
                let v = match op {
                    3 => truth(a != 0.0 && b != 0.0),
                    4 => truth(a != 0.0 || b != 0.0),
                    10 => a + b,
                    11 => a - b,
                    12 if b == 0.0 => return Err(font(Error::InvalidNumber)),
                    12 => a / b,
                    15 => truth(a == b),
                    _ => a * b,
                };
                self.push(v)?;
            }
            5 | 9 | 14 | 26 => {
                let a = self.pop()?;
                let v = match op {
                    5 => truth(a == 0.0),
                    9 => a.abs(),
                    14 => -a,
                    _ if a < 0.0 => return Err(font(Error::InvalidNumber)),
                    _ => a.sqrt(),
                };
                self.push(v)?;
            }
            _ => self.stack_op(op)?,
        }
        self.folded = true;
        Ok(())
    }

    fn stack_op(&mut self, op: u8) -> Result<(), MeteredError> {
        match op {
            18 => {
                self.pop()?;
            }
            20 => {
                let i = self.slot()?;
                let v = self.pop()?;
                *self.transient.get_mut(i).ok_or(underflow())? = v;
            }
            21 => {
                let i = self.slot()?;
                let v = *self.transient.get(i).ok_or(underflow())?;
                self.push(v)?;
            }
            22 => {
                let (v2, v1, s2, s1) = (self.pop()?, self.pop()?, self.pop()?, self.pop()?);
                self.push(if v1 <= v2 { s1 } else { s2 })?;
            }
            27 => {
                let a = self.pop()?;
                self.push(a)?;
                self.push(a)?;
            }
            28 => {
                let (b, a) = (self.pop()?, self.pop()?);
                self.push(b)?;
                self.push(a)?;
            }
            29 => {
                let i = self.pop()? as i64;
                let len = self.stack.len();
                let back = usize::try_from(i.max(0)).map_err(|_| underflow())?;
                let v = *len
                    .checked_sub(back + 1)
                    .and_then(|at| self.stack.get(at))
                    .ok_or(underflow())?;
                self.push(v)?;
            }
            30 => {
                let (j, n) = (self.pop()? as i64, self.pop()? as i64);
                let n = usize::try_from(n).map_err(|_| underflow())?;
                let from = self.stack.len().checked_sub(n).ok_or(underflow())?;
                if let Some(top) = self.stack.get_mut(from..).filter(|t| !t.is_empty()) {
                    let k = usize::try_from(j.rem_euclid(n as i64)).unwrap_or(0);
                    top.rotate_right(k);
                }
            }
            _ => return Err(font(Error::InvalidCharstringOperator(op))),
        }
        Ok(())
    }

    /// A transient-array index popped from the stack.
    fn slot(&mut self) -> Result<usize, MeteredError> {
        let i = self.pop()?;
        usize::try_from(i as i64)
            .ok()
            .filter(|&i| i < TRANSIENT)
            .ok_or(font(Error::InvalidStackAccess(TRANSIENT)))
    }

    fn push(&mut self, v: f64) -> Result<(), MeteredError> {
        if self.stack.len() >= STACK_LIMIT || !v.is_finite() {
            return Err(font(Error::StackOverflow));
        }
        self.stack.push(v);
        Ok(())
    }

    fn pop(&mut self) -> Result<f64, MeteredError> {
        self.stack.pop().ok_or(underflow())
    }
}

fn underflow() -> MeteredError {
    font(Error::StackUnderflow)
}

/// A Type 2 operand starting with `b0` (TN5177 §3.2), and how many bytes
/// of `rest` it used.
fn number(b0: u8, rest: &[u8]) -> Result<(f64, usize), MeteredError> {
    let byte = |i: usize| {
        rest.get(i)
            .copied()
            .map(i32::from)
            .ok_or(font(Error::InvalidNumber))
    };
    Ok(match b0 {
        28 => (f64::from(i16::from_be_bytes(bytes(rest)?)), 2),
        32..=246 => (f64::from(i32::from(b0) - 139), 0),
        247..=250 => (f64::from((i32::from(b0) - 247) * 256 + byte(0)? + 108), 1),
        251..=254 => (f64::from(-(i32::from(b0) - 251) * 256 - byte(0)? - 108), 1),
        _ => (f64::from(i32::from_be_bytes(bytes(rest)?)) / 65536.0, 4),
    })
}

fn bytes<const N: usize>(rest: &[u8]) -> Result<[u8; N], MeteredError> {
    rest.get(..N)
        .and_then(|b| b.try_into().ok())
        .ok_or(font(Error::InvalidNumber))
}

/// `v` as a Type 2 operand: a short integer when exact, else 16.16 fixed.
fn encode(v: f64, out: &mut Vec<u8>) -> Result<(), MeteredError> {
    if v.fract() == 0.0 && (f64::from(i16::MIN)..=f64::from(i16::MAX)).contains(&v) {
        out.push(28);
        out.extend_from_slice(&(v as i16).to_be_bytes());
        return Ok(());
    }
    let fixed = (v * 65536.0).round();
    if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&fixed) {
        return Err(font(Error::InvalidNumber));
    }
    out.push(255);
    out.extend_from_slice(&(fixed as i32).to_be_bytes());
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn fold(cs: &[u8]) -> Vec<u8> {
        flatten(cs, &Index::Empty, &Index::Empty).unwrap().unwrap()
    }

    fn op(v: i32) -> u8 {
        u8::try_from(v + 139).unwrap()
    }

    #[test]
    fn arithmetic_folds_into_the_operands_of_the_next_path_operator() {
        // 10 3 sub  4 neg  6 2 div  rmoveto-with-three-args (width first)
        let cs = [
            op(10),
            op(3),
            12,
            11,
            op(4),
            12,
            14,
            op(6),
            op(2),
            12,
            12,
            21,
            14,
        ];
        let mut want = Vec::new();
        for v in [7.0, -4.0, 3.0] {
            encode(v, &mut want).unwrap();
        }
        want.extend_from_slice(&[21, 14]);
        assert_eq!(fold(&cs), want);
    }

    #[test]
    fn storage_conditionals_and_stack_operators_fold() {
        // 5 0 put  0 get(5)  1 2 3 3 1 roll -> 3 1 2 ; then 1 index -> 1
        // 9 8 1 2 ifelse -> 9
        let cs = [
            op(5),
            op(0),
            12,
            20,
            op(0),
            12,
            21,
            op(1),
            op(2),
            op(3),
            op(3),
            op(1),
            12,
            30,
            op(1),
            12,
            29,
            op(9),
            op(8),
            op(1),
            op(2),
            12,
            22,
            14,
        ];
        let mut want = Vec::new();
        for v in [5.0, 3.0, 1.0, 2.0, 1.0, 9.0] {
            encode(v, &mut want).unwrap();
        }
        want.push(14);
        assert_eq!(fold(&cs), want);
    }

    #[test]
    fn a_fractional_result_is_emitted_as_fixed_and_errors_are_kept() {
        let mut out = Vec::new();
        encode(0.5, &mut out).unwrap();
        assert_eq!(out, [255, 0, 0, 0x80, 0]);
        let refused = |cs: &[u8]| flatten(cs, &Index::Empty, &Index::Empty).is_err();
        assert!(refused(&[op(1), op(0), 12, 12, 14]), "divide by zero");
        assert!(refused(&[12, 23, 14]), "random");
        assert!(refused(&[12, 11, 14]), "underflow");
        assert!(refused(&[op(0), 10, 14]), "missing subroutine");
    }

    #[test]
    fn a_charstring_without_those_operators_is_left_alone() {
        let cs = [op(1), op(2), 21, 14];
        assert!(
            flatten(&cs, &Index::Empty, &Index::Empty)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn hint_masks_are_copied_after_counting_stems() {
        // 9 stems (18 args, hstemhm) then hintmask with two mask bytes.
        let mut cs = vec![op(1), op(1), 12, 10, 12, 18];
        cs.extend((0..18).map(|_| op(1)));
        cs.extend_from_slice(&[18, 19, 0xAA, 0x80, 14]);
        let out = fold(&cs);
        assert_eq!(&out[out.len() - 5..], &[18, 19, 0xAA, 0x80, 14]);
    }
}
