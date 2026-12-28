//! Loading a type 3 stitching function (ISO 32000-1 §7.10.4), with the
//! depth and total-function bounds its recursion runs under.

use std::cell::Cell;

use super::*;

/// Where a load is in a function tree: its nesting level, and the functions
/// the whole tree may still build ([`MAX_FUNCTION_NODES`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct Depth<'a> {
    pub(super) level: usize,
    left: &'a Cell<usize>,
}

impl<'a> Depth<'a> {
    /// The root of a tree that may build `left` more functions.
    pub(super) fn top(left: &'a Cell<usize>) -> Self {
        Self { level: 0, left }
    }

    /// One level down, spending one function from the tree's budget.
    fn child(self) -> Result<Self, FunctionError> {
        let left = self
            .left
            .get()
            .checked_sub(1)
            .ok_or(FunctionError::TooManySubFunctions {
                limit: MAX_FUNCTION_NODES,
            })?;
        self.left.set(left);
        Ok(Self {
            level: self.level + 1,
            left: self.left,
        })
    }
}

/// Build a [`Stitching`], validating Table 41 and the partition rule.
///
/// # Errors
///
/// [`FunctionError`] — see [`PdfFunction::load`].
pub(super) fn load_stitching(
    view: &DocumentView<'_>,
    dict: &Dict,
    domain: &[[f64; 2]],
    range: Option<&[[f64; 2]]>,
    depth: Depth<'_>,
) -> Result<Stitching, FunctionError> {
    // §7.10.4: "Domain shall be of size 2 (that is, m = 1)".
    if domain.len() != 1 {
        return Err(FunctionError::NotOneInput {
            function_type: 3,
            got: domain.len(),
        });
    }
    let bounds_of_domain = domain.first().copied().unwrap_or([0.0, 1.0]);

    // --- /Functions ------------------------------------------------------
    let entries: Vec<Object> = entry(view, dict, b"Functions")
        .and_then(Object::as_array)
        .ok_or(FunctionError::MissingEntry {
            key: "Functions",
            function_type: 3,
        })?
        // Cloned because each sub-function load re-borrows the view, and a
        // borrow of the array would alias that. The array holds at most a
        // handful of references; this is not a hot path (load, not eval).
        .to_vec();
    if entries.is_empty() {
        return Err(FunctionError::NoSubFunctions);
    }

    let mut functions = Vec::with_capacity(entries.len());
    let mut outputs = 0usize;
    for (index, sub) in entries.iter().enumerate() {
        let f = PdfFunction::load_at_depth(view, sub, depth.child()?)?;
        // §7.10.4: "an array of k 1-input functions".
        if f.inputs() != 1 {
            return Err(FunctionError::BadEntry {
                key: "Functions",
                detail: format!(
                    "sub-function {index} takes {} inputs; stitching sub-functions take one",
                    f.inputs()
                ),
            });
        }
        // §7.10.4: "The output dimensionality of all functions shall be the
        // same". Sub-function 0 sets it.
        if index == 0 {
            outputs = f.outputs();
        } else if f.outputs() != outputs {
            return Err(FunctionError::SubFunctionArity {
                index,
                expected: outputs,
                got: f.outputs(),
            });
        }
        functions.push(f);
    }
    let k = functions.len();

    // Table 38's consistency rule, applied to the one place a type 3 can
    // contradict itself: /Range says n, the sub-functions say something else.
    if let Some(r) = range
        && r.len() != outputs
    {
        return Err(FunctionError::BadArrayLength {
            key: "Range",
            expected: outputs * 2,
            got: r.len() * 2,
        });
    }

    // --- /Bounds ---------------------------------------------------------
    let bounds = numbers(view, dict, "Bounds")?.ok_or(FunctionError::MissingEntry {
        key: "Bounds",
        function_type: 3,
    })?;
    // §7.10.4: "an array of k − 1 numbers"; "The value of k may be 1, in which
    // case the Bounds array shall be empty".
    if bounds.len() + 1 != k {
        return Err(FunctionError::BadArrayLength {
            key: "Bounds",
            expected: k - 1,
            got: bounds.len(),
        });
    }
    // "Bounds elements shall be in order of increasing value, and each value
    // shall be within the domain defined by Domain."
    //
    // Two deliberate readings, both narrower than a maximally strict one:
    //
    //  * EQUAL adjacent bounds are ACCEPTED. The partition rule is written with
    //    strict `<`, but `[b, b)` is an unambiguously empty interval whose
    //    sub-function is simply never selected — there is nothing to guess.
    //    Refusing it would reject files over a defect with no observable
    //    consequence. Only a strictly DECREASING pair is refused, because that
    //    has no reading at all.
    //  * A bound EQUAL to Domain_0 or Domain_1 is accepted, for the same
    //    reason and because §7.10.4 explicitly contemplates the second case
    //    ("If the last bound … is equal to Domain_1 …").
    let mut previous = f64::NEG_INFINITY;
    for (i, &b) in bounds.iter().enumerate() {
        if b < previous {
            return Err(FunctionError::BadBounds {
                detail: format!(
                    "element {i} ({b}) is less than element {} ({previous})",
                    i - 1
                ),
            });
        }
        if b < bounds_of_domain[0] || b > bounds_of_domain[1] {
            return Err(FunctionError::BadBounds {
                detail: format!(
                    "element {i} ({b}) is outside /Domain [{}, {}]",
                    bounds_of_domain[0], bounds_of_domain[1]
                ),
            });
        }
        previous = b;
    }

    // --- /Encode ---------------------------------------------------------
    let encode = pairs(view, dict, b"Encode")?.ok_or(FunctionError::MissingEntry {
        key: "Encode",
        function_type: 3,
    })?;
    if encode.len() != k {
        return Err(FunctionError::BadArrayLength {
            key: "Encode",
            expected: k * 2,
            got: encode.len() * 2,
        });
    }
    // /Encode pairs are NOT checked with `check_ordered`: unlike /Domain and
    // /Range they are a mapping, not an interval, and `[1 0]` is the documented
    // domain-reversal idiom (see this type's docs).

    Ok(Stitching {
        functions,
        bounds,
        encode,
        outputs,
    })
}
