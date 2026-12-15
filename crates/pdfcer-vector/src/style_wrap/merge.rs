//! Re-styling an object that already sits in a bare `q <style> obj Q`
//! wrapper (the shape every style verb writes) adds the new operators inside
//! that wrapper instead of nesting another, dropping the ones they replace.
//!
//! Inside `q … obj Q`, operators placed right before `obj` affect `obj` alone
//! and are undone by the `Q` (ISO 32000-2 §8.4.2), so `q A q B obj Q Q` and
//! `q A B obj Q` paint the same. A `w` or `d` is replaced outright by a later
//! one; a `gs` replaces only the parameters it names (§8.4.5), so an old state
//! goes only when the new one names everything it set.
#![allow(clippy::arithmetic_side_effects)] // moved from core unchanged (decision 230): baselined debt

use crate::VectorObject;
use pdfcer_model::content::{ContentStream, ContentTokenKind};
use pdfcer_model::object::Object;

/// The style operators a bare wrapper may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleOp {
    /// `w`.
    Width,
    /// `d`.
    Dash,
    /// `gs`.
    State,
}

/// One operator in a bare wrapper, with its operands.
#[derive(Debug, Clone)]
pub struct Group {
    pub op: StyleOp,
    /// Token index of its first operand.
    first: usize,
    /// Token index of the operator.
    last: usize,
    /// The `gs` operand.
    pub name: Option<Vec<u8>>,
}

/// The new operators go in at byte `start`, after the `kept` byte ranges.
#[derive(Debug, Clone)]
pub struct Merge {
    pub start: usize,
    pub kept: Vec<(usize, usize)>,
    /// `gs` names taken out.
    pub dropped: Vec<Vec<u8>>,
}

impl Merge {
    /// Insert right before byte `at`, keeping everything.
    pub const fn insert(at: usize) -> Self {
        Self {
            start: at,
            kept: Vec::new(),
            dropped: Vec::new(),
        }
    }

    /// The replacement for bytes `start..object start`: the kept operators,
    /// then `prefix` without its opening `q`.
    pub fn body(&self, buf: &[u8], prefix: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for &(a, b) in &self.kept {
            out.extend_from_slice(buf.get(a..b).unwrap_or_default());
            out.push(b' ');
        }
        out.extend_from_slice(prefix.strip_prefix(b"q ").unwrap_or(prefix));
        out
    }
}

/// Whether token `i` is the operator `name`.
pub fn is_op(stream: &ContentStream, i: usize, name: &[u8]) -> bool {
    stream.tokens.get(i).is_some_and(|t| {
        matches!(t.kind, ContentTokenKind::Operator) && t.span.slice(&stream.buf) == Some(name)
    })
}

fn operand(stream: &ContentStream, i: usize) -> Option<&Object> {
    match &stream.tokens.get(i)?.kind {
        ContentTokenKind::Operand(o) => Some(o),
        _ => None,
    }
}

/// The groups between `obj` and the `q` it is wrapped in, when only `w`, `d`
/// and `gs` stand between them and the matching `Q` directly follows `obj`.
pub fn bare_wrapper(stream: &ContentStream, obj: &VectorObject) -> Option<Vec<Group>> {
    let t = obj.tokens();
    if !is_op(stream, t.end, b"Q") {
        return None;
    }
    let mut groups = Vec::new();
    let mut at = t.start;
    loop {
        let last = at.checked_sub(1)?;
        if is_op(stream, last, b"q") {
            groups.reverse();
            return Some(groups);
        }
        let (op, arity) = if is_op(stream, last, b"w") {
            (StyleOp::Width, 1)
        } else if is_op(stream, last, b"d") {
            (StyleOp::Dash, 2)
        } else if is_op(stream, last, b"gs") {
            (StyleOp::State, 1)
        } else {
            return None;
        };
        let first = last.checked_sub(arity)?;
        if (first..last).any(|i| operand(stream, i).is_none())
            || first
                .checked_sub(1)
                .and_then(|i| operand(stream, i))
                .is_some()
        {
            return None;
        }
        let name = match (op, operand(stream, first)) {
            (StyleOp::State, Some(Object::Name(n))) => Some(n.as_bytes().to_vec()),
            (StyleOp::State, _) => return None,
            _ => None,
        };
        groups.push(Group {
            op,
            first,
            last,
            name,
        });
        at = first;
    }
}

/// The merge into `obj`'s bare wrapper `groups`, dropping each group
/// `replaced` names.
pub fn merge(
    stream: &ContentStream,
    obj: &VectorObject,
    groups: &[Group],
    replaced: impl Fn(&Group) -> bool,
) -> Merge {
    let span = |i: usize| stream.tokens.get(i).map(|t| t.span);
    let start = groups
        .first()
        .and_then(|g| span(g.first))
        .map_or(obj.bytes().start, |s| s.start);
    let mut out = Merge {
        start,
        kept: Vec::new(),
        dropped: Vec::new(),
    };
    for g in groups {
        if replaced(g) {
            out.dropped.extend(g.name.clone());
        } else if let (Some(a), Some(b)) = (span(g.first), span(g.last)) {
            out.kept.push((a.start, b.end()));
        }
    }
    out
}

/// Whether `content` still names `/name` anywhere.
pub fn mentions(content: &[u8], name: &[u8]) -> bool {
    let needle = [b"/", name].concat();
    content.windows(needle.len()).enumerate().any(|(i, w)| {
        w == needle.as_slice()
            && content
                .get(i + needle.len())
                .is_none_or(|&c| c.is_ascii_whitespace() || c == 0 || b"()<>[]{}/%".contains(&c))
    })
}
