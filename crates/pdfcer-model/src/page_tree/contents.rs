//! A page's `/Contents` array, flattened under a depth and a total-entry
//! bound (`ARCHITECTURE.md` §10).

use super::PageTreeError;
use crate::graph::ObjectGraph;
use crate::object::{ObjId, Object};

/// [`walk`] from the top of a `/Contents` array with a fresh budget.
pub(super) fn from_array<G: ObjectGraph + ?Sized>(
    doc: &G,
    items: &[Object],
) -> Result<(Vec<ObjId>, usize, usize), PageTreeError> {
    let mut budget = Budget::default();
    walk(doc, items, 0, false, &mut budget)
}

/// The walk's work bound, derived from memory the parser already spent.
///
/// An array the walk meets for the first time is already materialized, so
/// visiting it costs nothing new and there is no count to refuse a long
/// flat array at. Only a REPEAT visit (an indirect nested array named a
/// second time, and everything under it) produces output the file did not
/// spell out, and repeats are refused once they exceed the elements first
/// visits supplied. The flattened list is therefore at most twice the size
/// of what the parser holds, while sharing that fans out exponentially is
/// still stopped.
#[derive(Default)]
struct Budget {
    seen: std::collections::HashSet<ObjId>,
    materialized: usize,
    repeated: usize,
}

impl Budget {
    fn charge(&mut self, len: usize, repeat: bool) -> Result<(), PageTreeError> {
        if repeat {
            self.repeated = self.repeated.saturating_add(len);
        } else {
            self.materialized = self.materialized.saturating_add(len);
        }
        if self.repeated > self.materialized {
            return Err(PageTreeError::ContentsTooLarge);
        }
        Ok(())
    }
}

/// The deepest nesting [`from_array`] will flatten before refusing.
///
/// Realistically the damage is ONE level deep — a wrapped reference — and two
/// only if a damaged page was damaged again. The bound is generous rather than
/// tight because its job is to stop unbounded recursion on hostile input, not
/// to second-guess an unusual file (`ARCHITECTURE.md` §10).
const MAX_CONTENTS_NESTING: usize = 8;

/// Collect the stream ids of a `Contents` array, degrading unresolvable
/// elements, FLATTENING nested arrays, and rejecting wrong-typed ones.
///
/// Returns the ids that resolved to real streams, in order, plus the count
/// of elements that resolved to null (§7.3.10) and so contribute nothing.
/// The surviving elements still concatenate in order — Table 30's "the
/// division between streams may occur only at the boundaries between
/// lexical tokens" means a dropped element leaves a *shorter* content
/// stream, never a syntactically broken one.
///
/// # Errors
///
/// [`PageTreeError::ContentsTooLarge`] when repeated nested arrays would
/// expand past the elements the file spells out (see [`Budget`]).
///
/// [`PageTreeError::BadContents`] if an element is not an indirect
/// reference at all, or resolves to something other than a stream or null
/// — a type error, which stays an error (see the caller's commentary).
fn walk<G: ObjectGraph + ?Sized>(
    doc: &G,
    items: &[Object],
    depth: usize,
    repeat: bool,
    budget: &mut Budget,
) -> Result<(Vec<ObjId>, usize, usize), PageTreeError> {
    if depth > MAX_CONTENTS_NESTING {
        return Err(PageTreeError::BadContents);
    }
    budget.charge(items.len(), repeat)?;
    let mut ids = Vec::with_capacity(items.len());
    let mut unresolved = 0usize;
    let mut flattened = 0usize;
    for item in items {
        match (item.as_reference(), doc.resolve(item)) {
            (Some(id), Object::Stream(_)) => ids.push(id),
            // A reference whose target is missing from the file: §7.3.10
            // says this IS the null object, not an error. Count and skip.
            (Some(_), Object::Null) => unresolved += 1,
            // A DIRECT null element (`[ 4 0 R null 6 0 R ]`): §7.3.9 makes
            // it equivalent to an omitted value. Nothing is missing from
            // the file, so it is skipped WITHOUT counting — the count is
            // reserved for content that should have been there and wasn't.
            (None, Object::Null) => {}
            // A NESTED ARRAY. Not legal, and specifically the damage a
            // pdfcer build older than `Pass 111.0` wrote into any page whose
            // `/Contents` was an indirect reference to an array (see
            // `Page::contents_flattened`). Flattened rather than refused,
            // because the repair is EXACT — the nesting carries no
            // information and the streams inside it are already in the order
            // Table 30 concatenates them — and because refusing costs the
            // operator a document pdfcer itself damaged.
            //
            // Depth-guarded (`MAX_CONTENTS_NESTING`) rather than trusted:
            // this is a recursive walk over attacker-controllable structure,
            // which `ARCHITECTURE.md` §10 requires a bound on. A cycle
            // (`38 0 obj [ 38 0 R ] endobj`) terminates by depth or by the
            // repeat budget, whichever is reached first.
            (_, Object::Array(inner)) => {
                let again = repeat
                    || item
                        .as_reference()
                        .is_some_and(|id| !budget.seen.insert(id));
                let (mut nested, unres, flat) = walk(doc, inner, depth + 1, again, budget)?;
                ids.append(&mut nested);
                unresolved += unres;
                flattened += flat + 1;
            }
            // Anything else — a number, a dict, a reference to a non-stream
            // — is a type error.
            _ => return Err(PageTreeError::BadContents),
        }
    }
    Ok((ids, unresolved, flattened))
}
