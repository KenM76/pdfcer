//! Pruning fields from the form tree: which container holds a field and the
//! `/Fields` and `/Kids` writes that remove it (ISO 32000-1 §12.7.3.1).

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::FormEditError;

/// The object id that holds the `/AcroForm` dictionary: the referenced
/// object when `/AcroForm` is an indirect reference, else the catalog
/// (an inline `/AcroForm`).
pub fn acroform_id(core: &SessionCore) -> Option<ObjId> {
    let graph = core;
    let catalog_id = graph.catalog_id()?;
    let catalog = graph.resolved(catalog_id).as_dict()?;
    match catalog.get(b"AcroForm") {
        Some(Object::Reference(r)) => Some(*r),
        Some(_) => Some(catalog_id),
        None => None,
    }
}

/// **Which object's `/Kids` holds each field**, derived by walking DOWN
/// from `/AcroForm` `/Fields` (`Pass 190.0`).
///
/// # Why this exists, and why `/Parent` was the wrong source
///
/// §12.7.3.1 makes `/Parent` a required entry on every non-root field, so
/// reading a node's container from it looks safe and was, for a year. It is
/// a **back-link** the producer supplies; `/Kids` is the **structure**. A
/// file where the two disagree — or where `/Parent` is simply absent, which
/// a truncated file and a fuzzer both produce in seconds — is one where a
/// `/Parent`-derived map has an entry missing.
///
/// The consequence was not a wrong number. `remove_fields_from_form` uses
/// that map twice: once to cascade emptied parents, and once to build the
/// `/Kids` patches. A field with no `/Parent` was therefore **deleted while
/// the array still naming it was never patched** — a dangling reference
/// written into the saved file, in the release build, with `Ok` returned.
/// Measured on `fixtures/synthetic/forms/group-delete-orphan-no-parent.pdf`:
/// object 5 gone, object 4 still holding `/Kids [5 0 R]`.
///
/// `delete_field` and `delete_field_group` both route through that
/// function, so both had it, and no assertion anywhere guarded it.
///
/// # `/Parent` is still consulted, as a FALLBACK
///
/// A field that is not reachable from `/Fields` at all — an orphan the
/// document holds but the form does not list — has no `/Kids` owner to
/// find, and its `/Parent` is the only thing that names one. Falling back
/// there preserves every case the old map got right while adding the ones
/// it could not see. Where both exist and disagree, `/Kids` wins, because
/// `/Kids` is what a reader traverses.
///
/// # Guards
///
/// Cycle-safe by construction (`seen`), and depth is bounded by the number
/// of distinct objects rather than by recursion — a `/Kids` array naming
/// its own ancestor terminates instead of overflowing the stack
/// (`ARCHITECTURE.md` §10).
fn field_owner_index(core: &SessionCore) -> BTreeMap<ObjId, ObjId> {
    let graph = core;
    let mut owner: BTreeMap<ObjId, ObjId> = BTreeMap::new();
    let mut stack: Vec<ObjId> = Vec::new();
    let mut seen: BTreeSet<ObjId> = BTreeSet::new();

    if let Some(holder) = acroform_id(core)
        && let Some(fields) = graph
            .resolved(holder)
            .as_dict()
            .and_then(|d| d.get(b"AcroForm").map(|o| graph.resolve(o)))
            .and_then(Object::as_dict)
            .or_else(|| graph.resolved(holder).as_dict())
            .and_then(|d| d.get(b"Fields").map(|o| graph.resolve(o)))
            .and_then(Object::as_array)
    {
        for root in fields.iter().filter_map(Object::as_reference) {
            if seen.insert(root) {
                stack.push(root);
            }
        }
    }

    while let Some(id) = stack.pop() {
        let Some(kids) = graph
            .resolved(id)
            .as_dict()
            .and_then(|d| d.get(b"Kids").map(|o| graph.resolve(o)))
            .and_then(Object::as_array)
        else {
            continue;
        };
        for child in kids.iter().filter_map(Object::as_reference) {
            // First writer wins. A node named by two `/Kids` arrays is
            // malformed; taking the first keeps the walk deterministic and
            // patches one of the two, which is strictly better than
            // patching neither.
            owner.entry(child).or_insert(id);
            if seen.insert(child) {
                stack.push(child);
            }
        }
    }
    owner
}

/// **Every field object at or beneath `roots`**, by walking `/Kids`
/// (`Pass 190.0`).
///
/// # Why this is not `Form::descendants_of`
///
/// That helper answers by **string prefix** — a field is a descendant of
/// `A` when its fully qualified name starts with `"A."`. That is the right
/// answer to a question about NAMES and the wrong answer to a question
/// about STRUCTURE, and §12.7.3.2 is where the two come apart: a field
/// with no `/T` contributes no segment, so its FQN *equals* its parent's
/// and never carries the prefix. Such a subtree is invisible to the name
/// walk while being perfectly ordinary in the file.
///
/// `delete_field_group` used the name walk to choose what to delete, so on
/// `A -> (no /T)` it selected nothing, deleted nothing, and returned `Ok`.
/// A success that changes nothing is worse than a refusal: the operator
/// has no reason to look.
///
/// # What it returns
///
/// The roots themselves **and** every reachable descendant, so a caller
/// can intersect it with `form.fields` for the terminals or with
/// `form.groups` for the nodes. Cycle-safe and iterative, so a `/Kids`
/// naming its own ancestor terminates rather than overflowing the stack
/// (`ARCHITECTURE.md` §10).
pub(super) fn field_subtree_ids(core: &SessionCore, roots: &BTreeSet<ObjId>) -> BTreeSet<ObjId> {
    let graph = core;
    let mut out: BTreeSet<ObjId> = roots.clone();
    let mut stack: Vec<ObjId> = roots.iter().copied().collect();
    while let Some(id) = stack.pop() {
        let Some(kids) = graph
            .resolved(id)
            .as_dict()
            .and_then(|d| d.get(b"Kids").map(|o| graph.resolve(o)))
            .and_then(Object::as_array)
        else {
            continue;
        };
        for child in kids.iter().filter_map(Object::as_reference) {
            if out.insert(child) {
                stack.push(child);
            }
        }
    }
    out
}

/// Remove flattened fields from the `/AcroForm` `/Fields` array and from
/// any parent field's `/Kids`. Root fields drop from `/Fields`; a nested
/// field drops from its `/Parent`'s `/Kids`.
///
/// # Returns
///
/// The container patches, **and** the ids of any additional grouping
/// nodes the removal emptied — see the cascade below. The caller owns
/// deleting the field dictionaries themselves and must delete these too,
/// or an emptied node survives as an unreferenced object.
pub fn remove_fields_from_form(
    core: &SessionCore,
    field_ids: &[ObjId],
) -> Result<(Vec<ObjectWrite>, Vec<ObjId>), FormEditError> {
    let mut writes: Vec<ObjectWrite> = Vec::new();
    let graph = core;
    // Group the removals by the container that holds each field id: its
    // /Parent's /Kids, or the AcroForm /Fields root.
    let acro_holder = acroform_id(core);

    // CASCADE FIRST: a parent left with no kids is itself removed.
    //
    // Removing the last child of a non-terminal grouping node leaves a
    // node with `/Kids []` — a field with a name, no type of its own
    // (Table 220), and nothing beneath it. It is not merely untidy: it is
    // a name that still OCCUPIES its slot in the field tree, so
    // §12.7.3.2's FQN space still has `Personal.Address` in it, and a
    // later request to create a terminal field called `Personal.Address`
    // is refused as a grouping-node collision by a node that exists only
    // because a deletion did not finish.
    //
    // Recursive because emptying a parent can empty ITS parent: deleting
    // `Personal.Address.Zip` when `Zip` is `Address`'s only child empties
    // `Address`, which is `Personal`'s only child, which empties
    // `Personal`. A single pass would leave two dead nodes behind.
    //
    // The fixed point is computed BEFORE any write, so the patches below
    // see the final removal set and no container is patched to keep a kid
    // that a later round decided to remove.
    // THE OWNER MAP IS DERIVED FROM `/Kids`, NOT FROM `/Parent`
    // (`Pass 190.0`). Both uses below take it. See `field_owner_index`
    // for what a `/Parent`-derived map could not see, and for the dangling
    // reference that cost.
    let owner = field_owner_index(core);
    let parent_of = |id: ObjId| -> Option<ObjId> {
        owner.get(&id).copied().or_else(|| {
            graph
                .resolved(id)
                .as_dict()
                .and_then(|d| d.get(b"Parent").and_then(Object::as_reference))
        })
    };

    let mut removing: BTreeSet<ObjId> = field_ids.iter().copied().collect();
    loop {
        let mut added = false;
        // Candidate parents: the container of everything currently marked
        // for removal that is not itself already marked.
        let parents: Vec<ObjId> = removing
            .iter()
            .filter_map(|id| parent_of(*id))
            .filter(|p| !removing.contains(p))
            .collect();
        for p in parents {
            let survives = graph
                .resolved(p)
                .as_dict()
                .and_then(|d| d.get(b"Kids").map(|o| graph.resolve(o)))
                .and_then(Object::as_array)
                .is_some_and(|kids| {
                    kids.iter()
                        .filter_map(Object::as_reference)
                        .any(|k| !removing.contains(&k))
                });
            // A parent whose `/Kids` cannot be read at all is LEFT ALONE.
            // `survives == false` there would mean "it has no surviving
            // kids", which is true but useless: the node's structure is
            // not understood, and deleting what is not understood is how
            // a repair becomes a data loss.
            let readable = graph
                .resolved(p)
                .as_dict()
                .and_then(|d| d.get(b"Kids").map(|o| graph.resolve(o)))
                .and_then(Object::as_array)
                .is_some();
            if readable && !survives && removing.insert(p) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    // The nodes the cascade ADDED, reported so the caller deletes their
    // dictionaries alongside the fields it already owns.
    let requested: BTreeSet<ObjId> = field_ids.iter().copied().collect();
    let cascaded: Vec<ObjId> = removing.difference(&requested).copied().collect();
    let field_ids: Vec<ObjId> = removing.iter().copied().collect();
    let field_ids = &field_ids[..];

    // Map container-object-id -> (array-key, ids to drop).
    let mut by_parent: BTreeMap<ObjId, Vec<ObjId>> = BTreeMap::new();
    let mut root_drop: Vec<ObjId> = Vec::new();
    for id in field_ids {
        // The SAME derivation the cascade used. Two lookups of "who holds
        // this node" is how a node comes to be deleted by one and left
        // referenced by the other, which is exactly the defect this fixes.
        let parent = parent_of(*id);
        match parent {
            // A parent that is ITSELF being removed needs no `/Kids`
            // patch — the whole node is going, and patching it would emit
            // a write for an object that is about to be dropped.
            Some(p) if !removing.contains(&p) => by_parent.entry(p).or_default().push(*id),
            Some(_) => {}
            None => root_drop.push(*id),
        }
    }
    // Parent /Kids patches.
    for (parent_id, drop) in &by_parent {
        if let Some(Object::Dict(pd)) = core.value(*parent_id) {
            let mut updated = pd.clone();
            if let Some(kids) = pd
                .get(b"Kids")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_array)
            {
                let kept: Vec<Object> = kids
                    .iter()
                    .filter(|o| o.as_reference().is_none_or(|id| !drop.contains(&id)))
                    .cloned()
                    .collect();
                updated.insert(Name::from(b"Kids"), Object::Array(kept));
                writes.push(ObjectWrite {
                    id: *parent_id,
                    before: core.state.get(parent_id).cloned(),
                    after: Some(Object::Dict(updated)),
                });
            }
        }
    }
    // AcroForm /Fields root patch.
    //
    // # `holder_id` is not always the AcroForm dictionary
    //
    // `acroform_id` returns the object that HOLDS the form: the
    // referenced object when `/AcroForm` is indirect, and **the catalog**
    // when it is a direct dictionary. Those are two different
    // dictionaries, and the difference is the whole of a defect this
    // slice found by running the shipped flatten over the shipped
    // `demo-form.pdf`:
    //
    //     flatten ... fields_flattened=2
    //     /AcroForm << /Fields [4 0 R 5 0 R] ...
    //
    // Objects 4 and 5 were deleted; `/Fields` still referenced them. The
    // code read `/Fields` off the CATALOG, found nothing there (it lives
    // one level down, inside the direct `/AcroForm`), and the `if let`
    // guarding the patch simply did not fire — so removal silently did
    // nothing and left `/AcroForm /Fields` pointing at deleted objects.
    //
    // No test caught it because every forms test asserted through
    // `parse_acroform`, which resolves each `/Fields` entry and drops the
    // ones that no longer resolve. The projection looked right; the FILE
    // was wrong. `add_field`'s registration path had the direct case
    // right all along — this brings removal into line with it.
    if let Some(holder_id) = acro_holder {
        let catalog_id = graph.catalog_id();
        let holder_is_catalog = Some(holder_id) == catalog_id;
        let holder = graph.resolved(holder_id).as_dict().cloned();
        // The actual AcroForm dict: the holder itself, or the direct
        // `/AcroForm` value inside the catalog.
        let acro: Option<Dict> = if holder_is_catalog {
            holder
                .as_ref()
                .and_then(|c| c.get(b"AcroForm"))
                .and_then(Object::as_dict)
                .cloned()
        } else {
            holder.clone()
        };
        let fields_owned: Option<Vec<Object>> = acro
            .as_ref()
            .and_then(|d| d.get(b"Fields"))
            .map(|o| graph.resolve(o))
            .and_then(Object::as_array)
            .map(<[Object]>::to_vec);
        if let (Some(mut acro), Some(fields)) = (acro, fields_owned) {
            let fields_holder = match acro.get(b"Fields") {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            };
            let kept: Vec<Object> = fields
                .into_iter()
                .filter(|o| o.as_reference().is_none_or(|id| !root_drop.contains(&id)))
                .collect();

            // /CO — THE CALCULATION ORDER, pruned here (`Pass 168.0`).
            //
            // §12.7.2 Table 218: `/CO` is "an array of INDIRECT
            // REFERENCES TO FIELD DICTIONARIES with calculation actions".
            // Removing a field and leaving its reference in `/CO` leaves
            // the array naming an object that is gone.
            //
            // Not corruption — §7.3.10 resolves a dangling reference to
            // null and calls it legal — but it is a lie the file tells
            // about itself, and it is COUNTED: `list-fields` on a
            // document whose only field had just been deleted reported
            // `fields=0 calc_order=1`. That readout is how this was
            // found, while smoke-testing the cut verb one class up.
            //
            // Filtered against `removing`, not `root_drop`: a calculated
            // field can sit anywhere in the tree, not only at the root.
            let co_original: Option<Vec<Object>> = acro
                .get(b"CO")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_array)
                .map(<[Object]>::to_vec);
            let co_holder = match acro.get(b"CO") {
                Some(Object::Reference(r)) => Some(*r),
                _ => None,
            };
            let co_pruned: Option<Vec<Object>> = co_original.and_then(|co| {
                let before = co.len();
                let pruned: Vec<Object> = co
                    .into_iter()
                    .filter(|o| o.as_reference().is_none_or(|id| !removing.contains(&id)))
                    .collect();
                // Written only when it CHANGED. Re-emitting an identical
                // array would touch an object the operator did not
                // logically modify -- a minimal-diff violation
                // (`ARCHITECTURE.md` §5) for no gain.
                (pruned.len() != before).then_some(pruned)
            });

            // The AcroForm dictionary is written AT MOST ONCE in this
            // command: two whole-dictionary writes to one object do not
            // compose -- each is computed from the pre-command state, so
            // the second silently discards the first.
            let mut acro_dirty = false;
            if let Some(pruned) = co_pruned {
                match co_holder {
                    // /CO is its own indirect array object: patch it.
                    Some(arr_id) => writes.push(ObjectWrite {
                        id: arr_id,
                        before: core.state.get(&arr_id).cloned(),
                        after: Some(Object::Array(pruned)),
                    }),
                    // /CO is a direct array in the AcroForm dictionary.
                    None => {
                        acro.insert(Name::from(b"CO"), Object::Array(pruned));
                        acro_dirty = true;
                    }
                }
            }

            match fields_holder {
                // /Fields is an indirect array object: patch it directly.
                // Correct whichever dictionary points at it.
                Some(arr_id) => {
                    writes.push(ObjectWrite {
                        id: arr_id,
                        before: core.state.get(&arr_id).cloned(),
                        after: Some(Object::Array(kept)),
                    });
                    if acro_dirty {
                        let after = if holder_is_catalog {
                            let mut cat = holder.unwrap_or_default();
                            cat.insert(Name::from(b"AcroForm"), Object::Dict(acro));
                            Object::Dict(cat)
                        } else {
                            Object::Dict(acro)
                        };
                        writes.push(ObjectWrite {
                            id: holder_id,
                            before: core.state.get(&holder_id).cloned(),
                            after: Some(after),
                        });
                    }
                }
                // /Fields is a direct array. Rewrite the dictionary that
                // contains it — nesting the corrected AcroForm back into
                // the catalog when that is where it lives. This write
                // carries the /CO prune too, when there was one.
                None => {
                    acro.insert(Name::from(b"Fields"), Object::Array(kept));
                    let after = if holder_is_catalog {
                        let mut cat = holder.unwrap_or_default();
                        cat.insert(Name::from(b"AcroForm"), Object::Dict(acro));
                        Object::Dict(cat)
                    } else {
                        Object::Dict(acro)
                    };
                    writes.push(ObjectWrite {
                        id: holder_id,
                        before: core.state.get(&holder_id).cloned(),
                        after: Some(after),
                    });
                }
            }
        }
    }
    Ok((writes, cascaded))
}
