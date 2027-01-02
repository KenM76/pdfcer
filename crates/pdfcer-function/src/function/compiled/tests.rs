//! Batch evaluation against the interpreter, over seeded random programs.
// Test code: a panic on a broken generator is the wanted outcome.
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use super::super::{MAX_PS_STEPS, parse_program};
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum T {
    I,
    R,
    B,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const INTS: &[&str] = &[
    "0",
    "1",
    "-1",
    "2",
    "3",
    "7",
    "-5",
    "31",
    "32",
    "-33",
    "255",
    "4096",
    "65536",
    "2147483647",
    "-2147483648",
    "46341",
];
const REALS: &[&str] = &[
    "0.0",
    "1.0",
    "-1.0",
    "0.5",
    "-0.5",
    "2.5",
    "3.75",
    "-7.25",
    "100.0",
    "0.001",
    "90.0",
    "360.0",
    "3000000000.0",
    "-3000000000.0",
];
const NUM2: &[&str] = &[
    "add", "sub", "mul", "div", "atan", "exp", "eq", "ne", "lt", "le", "gt", "ge",
];
const INT2: &[&str] = &[
    "idiv", "mod", "and", "or", "xor", "bitshift", "add", "sub", "mul",
];
const NUM1: &[&str] = &[
    "neg", "abs", "ceiling", "floor", "round", "truncate", "sqrt", "sin", "cos", "ln", "log",
    "cvi", "cvr",
];
const BOOL2: &[&str] = &["and", "or", "xor", "eq", "ne"];
const ANY: &[&str] = &[
    "add", "idiv", "not", "and", "bitshift", "sqrt", "pop", "exch", "dup", "cvi", "mod", "lt",
    "eq", "copy", "index", "roll",
];

/// The generator's guess at what `op` leaves, given the operand types. It
/// only steers generation towards programs that run; it need not be right.
fn result(op: &str, a: T, b: T) -> T {
    match op {
        "eq" | "ne" | "lt" | "le" | "gt" | "ge" => T::B,
        "div" | "atan" | "exp" | "sqrt" | "sin" | "cos" | "ln" | "log" | "cvr" => T::R,
        "cvi" | "idiv" | "mod" | "bitshift" => T::I,
        _ if a == T::I && b == T::I => T::I,
        _ if a == T::B => T::B,
        _ => T::R,
    }
}

fn push(rng: &mut Rng, out: &mut String, stack: &mut Vec<T>) {
    let (text, ty) = match rng.below(9) {
        0..=3 => (rng.pick(INTS), T::I),
        4..=7 => (rng.pick(REALS), T::R),
        _ => (rng.pick(&["true", "false"]), T::B),
    };
    out.push_str(text);
    out.push(' ');
    stack.push(ty);
}

fn stack_op(rng: &mut Rng, out: &mut String, stack: &mut Vec<T>) {
    let n = stack.len();
    match rng.below(6) {
        0 if n >= 1 => {
            out.push_str("dup ");
            stack.push(stack[n - 1]);
        }
        1 if n >= 2 => {
            out.push_str("exch ");
            stack.swap(n - 1, n - 2);
        }
        2 if n >= 1 => {
            out.push_str("pop ");
            stack.pop();
        }
        3 if n >= 1 => {
            let k = rng.below(n.min(4)) + 1;
            out.push_str(&format!("{k} copy "));
            stack.extend_from_within(n - k..);
        }
        4 if n >= 1 => {
            let k = rng.below(n.min(6));
            out.push_str(&format!("{k} index "));
            stack.push(stack[n - 1 - k]);
        }
        5 if n >= 2 => {
            let k = rng.below(n.min(5) - 1) + 2;
            let j = rng.below(2 * k + 1) as isize - k as isize;
            out.push_str(&format!("{k} {j} roll "));
            stack[n - k..].rotate_right(j.rem_euclid(k as isize) as usize);
        }
        _ => push(rng, out, stack),
    }
}

fn operate(rng: &mut Rng, out: &mut String, stack: &mut Vec<T>) {
    let n = stack.len();
    let top = stack.last().copied();
    let under = n.checked_sub(2).map(|i| stack[i]);
    let (op, arity) = match (under, top) {
        _ if rng.below(25) == 0 => (rng.pick(ANY), 0),
        (Some(T::B), Some(T::B)) if rng.below(2) == 0 => (rng.pick(BOOL2), 2),
        (_, Some(T::B)) => ("not", 1),
        (Some(T::I), Some(T::I)) if rng.below(2) == 0 => (rng.pick(INT2), 2),
        (Some(T::I | T::R), Some(_)) if rng.below(3) != 0 => (rng.pick(NUM2), 2),
        (_, Some(T::I)) if rng.below(8) == 0 => ("not", 1),
        (_, Some(_)) => (rng.pick(NUM1), 1),
        _ => return push(rng, out, stack),
    };
    out.push_str(op);
    out.push(' ');
    if arity == 0 {
        return;
    }
    let b = stack.pop().unwrap_or(T::R);
    let a = if arity == 2 {
        stack.pop().unwrap_or(T::R)
    } else {
        b
    };
    stack.push(result(op, a, b));
}

/// Append what makes `stack` as long as `want`.
fn fit(rng: &mut Rng, out: &mut String, stack: &mut Vec<T>, want: usize) {
    while stack.len() > want {
        out.push_str("pop ");
        stack.pop();
    }
    while stack.len() < want {
        push(rng, out, stack);
    }
}

fn branch(rng: &mut Rng, out: &mut String, stack: &mut Vec<T>, depth: usize) {
    if stack.last() != Some(&T::B) {
        if stack.len() >= 2 && stack[stack.len() - 2..].iter().all(|&t| t != T::B) {
            out.push_str("2 copy ");
            out.push_str(rng.pick(&["lt ", "le ", "gt ", "ge ", "eq ", "ne "]));
        } else {
            out.push_str(rng.pick(&["true ", "false "]));
        }
        stack.push(T::B);
    }
    stack.pop();
    let len = rng.below(6);
    let mut then = stack.clone();
    out.push_str("{ ");
    block(rng, out, &mut then, depth + 1, len);
    if rng.below(2) == 0 {
        if rng.below(4) != 0 {
            fit(rng, out, &mut then, stack.len());
        }
        out.push_str("} if ");
    } else {
        out.push_str("} { ");
        let mut other = stack.clone();
        block(rng, out, &mut other, depth + 1, len);
        if rng.below(4) != 0 {
            fit(rng, out, &mut other, then.len());
        }
        out.push_str("} ifelse ");
    }
    *stack = then;
}

fn block(rng: &mut Rng, out: &mut String, stack: &mut Vec<T>, depth: usize, len: usize) {
    for _ in 0..len {
        match rng.below(20) {
            0..=4 => push(rng, out, stack),
            5..=7 => stack_op(rng, out, stack),
            8 | 9 if depth < 3 => branch(rng, out, stack, depth),
            _ => operate(rng, out, stack),
        }
    }
}

fn program(rng: &mut Rng, m: usize, n: usize) -> String {
    let mut out = String::from("{ ");
    let mut stack = vec![T::R; m];
    if rng.below(3) == 0 {
        out.push_str("cvi ");
        stack[m - 1] = T::I;
    }
    let len = 4 + rng.below(40);
    block(rng, &mut out, &mut stack, 0, len);
    while stack.len() > n || stack.last() == Some(&T::B) {
        out.push_str("pop ");
        stack.pop();
    }
    fit(rng, &mut out, &mut stack, n);
    out.push('}');
    out
}

fn function(
    src: &str,
    m: usize,
    n: usize,
    domain: [f64; 2],
    range: Option<[f64; 2]>,
) -> PdfFunction {
    let program = parse_program(src.as_bytes()).unwrap();
    let ps = PostScript {
        program,
        outputs: n,
        max_steps: MAX_PS_STEPS,
        compiled: Cache::default(),
    };
    PdfFunction {
        domain: vec![domain; m],
        range: range.map(|r| vec![r; n]),
        kind: Kind::PostScript(ps),
    }
}

fn input(rng: &mut Rng) -> f64 {
    match rng.below(16) {
        0 => 0.0,
        1 => -0.0,
        2 => 1.0,
        3 => rng.below(9) as f64 - 4.0,
        4 => 3.0e9,
        5 => -2_147_483_648.0,
        6 => (rng.below(2000) as f64 - 1000.0) / 4.0,
        7 if rng.below(8) == 0 => [f64::NAN, f64::INFINITY][rng.below(2)],
        _ => (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * 8.0 - 4.0,
    }
}

/// How many of `points` evaluations the batch finished, after checking each
/// one against the interpreter.
fn check(f: &PdfFunction, rng: &mut Rng, points: usize, src: &str) -> (usize, usize) {
    let (m, n) = (f.inputs(), f.outputs());
    let inputs: Vec<f64> = (0..points * m).map(|_| input(rng)).collect();
    let mut out = vec![0.0; points * n];
    let mut done = vec![false; points];
    f.eval_batch(&mut BatchScratch::default(), &inputs, &mut out, &mut done);
    let (mut finished, mut valid) = (0, 0);
    let mut scalar = Vec::new();
    for (i, row) in inputs.chunks_exact(m).enumerate() {
        let truth = f.eval_into(row, &mut scalar);
        valid += usize::from(truth.is_ok());
        if !done[i] {
            continue;
        }
        finished += 1;
        assert!(
            truth.is_ok(),
            "{src}\nat {row:?}: batch finished, interpreter says {truth:?}"
        );
        let got = &out[i * n..(i + 1) * n];
        let same = got
            .iter()
            .zip(&scalar)
            .all(|(a, b)| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()));
        assert!(
            same,
            "{src}\nat {row:?}: batch {got:?}, interpreter {scalar:?}"
        );
    }
    (finished, valid)
}

#[test]
fn random_programs_match_the_interpreter() {
    let mut rng = Rng(0x1051);
    let rounds = 4000;
    let (mut finished, mut valid, mut compiled) = (0, 0, 0);
    for round in 0..rounds {
        let (m, n) = (1 + rng.below(3), 1 + rng.below(3));
        let src = program(&mut rng, m, n);
        let domain = if round % 5 == 0 {
            [-1.0, 2.0]
        } else {
            [-1e12, 1e12]
        };
        let range = match round % 7 {
            0 => None,
            1 => Some([0.0, 1.0]),
            _ => Some([-1e300, 1e300]),
        };
        let f = function(&src, m, n, domain, range);
        compiled += usize::from(f.batches());
        let (a, b) = check(&f, &mut rng, 48, &src);
        finished += a;
        valid += b;
    }
    // The comparison above is empty unless the batch finishes most of what
    // the interpreter can evaluate.
    assert!(compiled > 2000, "{compiled} programs compiled");
    assert!(finished * 10 > valid * 8, "{finished} of {valid} finished");
}

/// A guarded iteration written out many times, as producers emit when
/// unrolling a loop: inputs leave at different rounds.
#[test]
fn an_unrolled_iteration_matches_the_interpreter() {
    let round = "2 copy dup mul exch dup mul add 4 lt { 2 copy mul 2 mul 3 index add 3 1 roll dup mul exch dup mul sub 4 index add exch 3 -1 roll 1 add 3 1 roll } if ";
    let spelled = "2 copy dup mul exch dup mul add 4 exch gt { 2 copy mul 2 mul 3 index add 3 1 roll dup mul exch dup mul sub 4 index add exch 3 -1 roll -1 sub 3 1 roll } if ";
    let mut src = String::from("{ 0 0 0 ");
    for i in 0..60 {
        src.push_str(if i % 3 == 0 { spelled } else { round });
    }
    src.push_str("pop pop 3 1 roll pop pop 60 div }");
    let f = function(&src, 2, 1, [-2.0, 2.0], Some([0.0, 1.0]));
    assert!(f.batches());
    let (finished, valid) = check(&f, &mut Rng(7), 3000, "unrolled");
    assert!(valid > 2900 && finished == valid, "{finished} of {valid}");
}

#[test]
fn a_program_over_the_step_cap_is_left_to_the_interpreter() {
    let f = function("{ 1 add 2 mul }", 1, 1, [0.0, 1.0], Some([0.0, 9.0]));
    assert!(f.batches());
    let capped = f.with_max_ps_steps(Some(3));
    assert!(!capped.batches());
    let (mut out, mut done) = ([0.0], [true]);
    assert_eq!(
        capped.eval_batch(&mut BatchScratch::default(), &[0.5], &mut out, &mut done),
        0
    );
    assert_eq!(done, [false]);
}
