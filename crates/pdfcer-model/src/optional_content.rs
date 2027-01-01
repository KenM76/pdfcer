//! Optional-content visibility (ISO 32000-1 §8.11): the default-OFF group
//! set from `/OCProperties /D`, OCMD and `/VE` evaluation, and the `/AS`
//! usage-application auto-state. Document-level, shared by the annotation,
//! vector, layers and render code.

use std::collections::{BTreeMap, BTreeSet};

use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId, Object};

mod members;
use members::group_off;
pub use members::{group_id, oc_value_groups};

/// The set of optional-content groups that are **OFF by default** per the
/// catalog `/OCProperties /D` configuration (ISO 32000-1 §8.11.4.3, Table
/// 101). Pass 12.M2 render-visibility input: an annotation whose `/OC`
/// resolves to (or through an OCMD to) an OFF group is hidden.
///
/// Follows the spec initialisation order: `/BaseState` (default `ON`) sets
/// all groups, then `/ON`/`/OFF` override. If `/OCProperties` or `/D` is
/// absent, the set is empty (nothing hidden by default). A missing
/// `/OCProperties` means optional content is ignored entirely (§8.11.4.2) —
/// returning an empty OFF set realises exactly that.
#[must_use]
pub fn optional_content_default_off<G: ObjectGraph + ?Sized>(graph: &G) -> BTreeSet<ObjId> {
    let mut off = BTreeSet::new();
    let Some(catalog) = graph.catalog_dict() else {
        return off;
    };
    let Some(ocp) = graph
        .resolve(catalog.get(b"OCProperties").unwrap_or(&Object::Null))
        .as_dict()
    else {
        return off;
    };
    let Some(d) = graph
        .resolve(ocp.get(b"D").unwrap_or(&Object::Null))
        .as_dict()
    else {
        return off;
    };
    let base_off = graph
        .resolve(d.get(b"BaseState").unwrap_or(&Object::Null))
        .as_name()
        .is_some_and(|n| n.as_bytes() == b"OFF");
    // Each group goes in as listed and as its chain's end ([`group_id`]), so
    // a test by either id finds it.
    let both = |g: ObjId| [g, group_id(graph, g)];
    if base_off {
        // All OCGs start OFF; /ON re-enables.
        off.extend(oc_refs(graph, ocp.get(b"OCGs")).into_iter().flat_map(both));
        let on: BTreeSet<ObjId> = oc_refs(graph, d.get(b"ON"))
            .into_iter()
            .map(|g| group_id(graph, g))
            .collect();
        off.retain(|g| !on.contains(&group_id(graph, *g)));
    } else {
        // Default BaseState ON; /OFF disables specific groups.
        off.extend(oc_refs(graph, d.get(b"OFF")).into_iter().flat_map(both));
    }

    // §8.11.2.3 INTENT — which groups participate in visibility at all.
    //
    // Not consulted until 2026-08-10, so a `Design`-only group hid
    // content in a `View` render. `/Design` is the author's structural
    // organisation of artwork — scaffolding a consumer is not supposed
    // to be affected by — and pdfcer was letting it blank out content for
    // a reader that had never asked to see design layers.
    //
    // The rule is a SET INTERSECTION, not a name comparison: both the
    // configuration and each group carry an intent that may be a single
    // name or an array, and a group participates when the two sets meet.
    // Table 101 additionally allows `All` on the configuration, which
    // matches everything.
    //
    // Applied as a FILTER over the already-computed set rather than
    // woven into the two branches above, because it applies identically
    // to both and the `/BaseState /OFF` branch is subtle enough already.
    let config_intent = intent_set(graph, d.get(b"Intent"));
    if config_intent.is_empty() {
        // §8.11.2.3: an empty intent array means no group participates,
        // which the clause states as "all content visible". An empty set
        // here, not the unfiltered one — this is the one case where
        // fewer intents means MORE visible content, and reading it as
        // "no filter" would inverte it.
        return BTreeSet::new();
    }
    if !config_intent.iter().any(|i| i == b"All") {
        off.retain(|id| {
            let group_intent = graph.resolved(*id).as_dict().map_or_else(
                || intent_set(graph, None),
                |g| intent_set(graph, g.get(b"Intent")),
            );
            group_intent.iter().any(|g| config_intent.contains(g))
        });
    }
    off
}

/// An `/Intent` entry as a set of names, defaulting to `[View]`
/// (§8.11.2.3, Table 98 and Table 101 both give `View` as the default).
///
/// Accepts a single name or an array, the same tolerance
/// [`oc_refs`] applies to `/OCGs`. A present-but-empty array is returned
/// EMPTY rather than defaulted, because §8.11.2.3 gives an empty array
/// its own meaning ("all content visible") — defaulting it to `View`
/// would silently discard the one intent value that changes the answer.
fn intent_set<G: ObjectGraph + ?Sized>(graph: &G, obj: Option<&Object>) -> Vec<Vec<u8>> {
    match obj.map(|o| graph.resolve(o)) {
        Some(Object::Name(n)) => vec![n.as_bytes().to_vec()],
        Some(Object::Array(items)) => items
            .iter()
            .map(|o| graph.resolve(o))
            .filter_map(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
            .collect(),
        // Absent, null, or a type Table 98 does not allow: the default.
        _ => vec![b"View".to_vec()],
    }
}

/// How deep a `/VE` visibility expression may nest before pdfcer stops
/// descending (§8.11.2.2).
///
/// **This is pdfcer POLICY, not a spec requirement** — §8.11.2.2 sets no
/// depth limit and Annex C's architectural limits never mention
/// visibility expressions (`DA-N18`). Cite it as a choice, not a clause.
///
/// The standard sets no limit, and a boolean expression tree is a shape
/// a hostile or broken file can nest arbitrarily. 32 matches
/// `crate::layers::MAX_ORDER_DEPTH` deliberately — both are
/// optional-content trees walked from the same document, and two
/// different caps would mean a file that renders but cannot be listed,
/// or the reverse.
///
/// A real expression is two or three levels deep; anything past 32 is
/// not an expression an author wrote.
pub const MAX_VE_DEPTH: usize = 32;

/// Evaluate a `/VE` visibility expression (§8.11.2.2), or `None` if it
/// is not one pdfcer can evaluate.
///
/// # Returning `None` rather than a default is the whole design
///
/// `None` means *"this is not an expression I can evaluate"*, and the
/// caller responds by falling back to `/OCGs` + `/P`. That fallback is
/// not a guess: §8.11.2.2 NOTE 2 tells authors to supply `/OCGs` and
/// `/P` **alongside** `/VE` precisely so a reader without visibility-
/// expression support has something correct to use. Falling back is
/// therefore the behaviour the standard designed for, not a repair
/// pdfcer invented.
///
/// The alternative — treating a malformed `/VE` as "visible" — would
/// discard the author's `/P` for no reason, and treating it as "hidden"
/// would remove content because pdfcer could not read a *hint*.
///
/// # Grammar
///
/// An array whose first element is the name `And`, `Or` or `Not`.
/// Remaining elements are operands: either an OCG (ON = true) or a
/// nested expression array. `Not` takes exactly one operand; `And` and
/// `Or` take one or more.
///
/// `visited` carries the object ids of indirect arrays already entered,
/// because an expression may reference itself through an indirect
/// reference — legal syntax describing an infinite tree, the same hazard
/// `/Order` has and the same guard.
///
/// The cycle guard is **pdfcer policy too** (`DA-N19` — §8.11.2.2 states
/// no cycle rule), though it is the one policy here that is arguably
/// forced: the grammar permits arbitrary indirect nesting, so without it
/// a conforming-looking file ends the stack.
///
/// # `/VE` is preferred by a `should`, not a `shall`
///
/// NOTE 2 recommends supporting `/VE` in preference to `/OCGs` + `/P`;
/// there is no `shall` anywhere requiring it (`DA-A16`). A reader that
/// ignored visibility expressions entirely would violate nothing. So the
/// fallback below is not a concession — the whole arrangement is
/// NOTE 2's design, and a conforming file may legitimately carry `/VE`
/// with no `/OCGs` at all.
fn eval_ve<G: ObjectGraph + ?Sized>(
    graph: &G,
    obj: &Object,
    off: &BTreeSet<ObjId>,
    depth: usize,
    visited: &mut Vec<ObjId>,
) -> Option<bool> {
    if depth > MAX_VE_DEPTH {
        return None;
    }
    // Capture identity BEFORE resolving: the cycle guard's key exists
    // only on the reference.
    let id = obj.as_reference();
    if let Some(id) = id {
        if visited.contains(&id) {
            return None;
        }
        visited.push(id);
    }
    let result = eval_ve_resolved(graph, graph.resolve(obj), off, depth, visited);
    if id.is_some() {
        visited.pop();
    }
    result
}

/// [`eval_ve`] once the reference (if any) has been resolved and the
/// cycle guard has recorded it.
fn eval_ve_resolved<G: ObjectGraph + ?Sized>(
    graph: &G,
    resolved: &Object,
    off: &BTreeSet<ObjId>,
    depth: usize,
    visited: &mut Vec<ObjId>,
) -> Option<bool> {
    let Object::Array(items) = resolved else {
        return None;
    };
    let op = graph
        .resolve(items.first()?)
        .as_name()
        .map(|n| n.as_bytes().to_vec())?;
    // `get(1..)` rather than `&items[1..]`: `first()?` above proves
    // the array is non-empty, but the slicing lint is right that the
    // proof lives in another expression and a later edit could move it.
    let operands = items.get(1..)?;
    if operands.is_empty() {
        // `And`/`Or` take "one or more"; an operator with none is not an
        // expression, and inventing an identity element (`And` of
        // nothing = true) would be pdfcer deciding what the author meant.
        return None;
    }
    match op.as_slice() {
        b"Not" => {
            if operands.len() != 1 {
                // §8.11.2.2: `Not` takes EXACTLY one operand. A `Not`
                // with two is ambiguous — it could be read as
                // `Not(And(a, b))` or as a typo for `Or` — so it is not
                // evaluated rather than resolved by a house rule.
                return None;
            }
            Some(!eval_ve_operand(
                graph,
                operands.first()?,
                off,
                depth,
                visited,
            )?)
        }
        b"And" => {
            // Every operand must be evaluable: one unreadable operand
            // makes the whole conjunction unknown, because it is the
            // operand that could have been the false one.
            let mut all = true;
            for o in operands {
                all &= eval_ve_operand(graph, o, off, depth, visited)?;
            }
            Some(all)
        }
        b"Or" => {
            let mut any = false;
            for o in operands {
                any |= eval_ve_operand(graph, o, off, depth, visited)?;
            }
            Some(any)
        }
        // §8.11.2.2 names three operators. A fourth is not an expression
        // pdfcer can evaluate, and guessing at it is how a reader shows
        // content an author hid.
        _ => None,
    }
}

/// One operand of a `/VE` array: a nested expression, or an OCG whose
/// state is its truth value (ON = true).
fn eval_ve_operand<G: ObjectGraph + ?Sized>(
    graph: &G,
    obj: &Object,
    off: &BTreeSet<ObjId>,
    depth: usize,
    visited: &mut Vec<ObjId>,
) -> Option<bool> {
    // An array is a nested expression whatever it contains; try that
    // first, because an OCG is never an array.
    if matches!(graph.resolve(obj), Object::Array(_)) {
        return eval_ve(graph, obj, off, depth + 1, visited);
    }
    // Otherwise it must be an OCG, and it must be an indirect reference
    // — visibility is keyed on object identity, so a direct dictionary
    // has nothing to look up in `off`.
    let id = obj.as_reference()?;
    // §8.11.2.2: "Subsequent elements shall be either optional content
    // groups or other visibility expressions." An **OCMD is not a legal
    // operand** (`DA-N17`), and accepting one would silently treat a
    // membership dictionary as though it were a group — testing the
    // wrong object's state and producing a confident wrong answer rather
    // than an abstention.
    if graph
        .resolved(id)
        .as_dict()
        .is_some_and(|d| is_ocmd(graph, d))
    {
        return None;
    }
    Some(!group_off(graph, off, id))
}

/// Whether an annotation's `/OC` reference resolves to a hidden state, given
/// the default-OFF set from [`optional_content_default_off`] (§8.11.3.3).
///
/// A direct `/OCG` is hidden iff it is in `off`. An `/OCMD` is evaluated with
/// its default `AnyOn` policy (§8.11.2.2): hidden iff **all** its member OCGs
/// are OFF (an empty/undetermined membership is visible — the spec's "no
/// effect" rule). An unresolvable or non-optional-content target is treated as
/// visible (never hide by guessing).
#[must_use]
pub fn oc_is_hidden<G: ObjectGraph + ?Sized>(graph: &G, oc: ObjId, off: &BTreeSet<ObjId>) -> bool {
    match graph.resolved(oc).as_dict() {
        Some(d) if is_ocmd(graph, d) => ocmd_is_hidden(graph, d, off),
        // Treat the reference itself as the OCG (Type /OCG or an untyped
        // group-shaped dict — the authored-layer case, §8.11 NOTE 3).
        Some(_) => group_off(graph, off, oc),
        None => false,
    }
}

/// [`oc_is_hidden`] for an `/OC` value as written: a reference, or a
/// membership dictionary written in place.
///
/// §8.11.3.2 requires an optional content group to be indirect, but not a
/// membership dictionary: one written directly as a `/Properties` value or
/// an `/OC` entry is evaluated like a referenced one. Any other direct
/// value is visible.
#[must_use]
pub fn oc_object_is_hidden<G: ObjectGraph + ?Sized>(
    graph: &G,
    oc: &Object,
    off: &BTreeSet<ObjId>,
) -> bool {
    match oc {
        Object::Reference(id) => oc_is_hidden(graph, *id, off),
        Object::Dict(d) if is_ocmd(graph, d) => ocmd_is_hidden(graph, d, off),
        _ => false,
    }
}

/// Whether `d` is an optional content membership dictionary: its `/Type`
/// is `/OCMD` (ISO 32000-2 §8.11.2.2, Table 99), read through any reference
/// chain, since every dictionary value may be indirect (§7.3.10). Every
/// reader and edit verb that tells a membership dictionary from a group
/// asks this, so they cannot disagree about one.
#[must_use]
pub fn is_ocmd<G: ObjectGraph + ?Sized>(graph: &G, d: &Dict) -> bool {
    graph
        .resolve(d.get(b"Type").unwrap_or(&Object::Null))
        .as_name()
        .is_some_and(|n| n.as_bytes() == b"OCMD")
}

/// Whether the membership dictionary `d` hides its content (§8.11.2.2).
fn ocmd_is_hidden<G: ObjectGraph + ?Sized>(graph: &G, d: &Dict, off: &BTreeSet<ObjId>) -> bool {
    // §8.11.2.2: `/VE` is a full boolean expression and OVERRIDES
    // `/OCGs` + `/P` where a reader supports it. Tried first for
    // that reason, and `None` — "not an expression pdfcer can
    // evaluate" — falls through to the `/P` path below, which NOTE 2
    // tells authors to supply for exactly this reader.
    if let Some(visible) = eval_ve(
        graph,
        d.get(b"VE").unwrap_or(&Object::Null),
        off,
        0,
        &mut Vec::new(),
    ) {
        return !visible;
    }
    let members = oc_refs(graph, d.get(b"OCGs"));
    if members.is_empty() {
        // Table 99: with no `/OCGs` there is nothing to test, and
        // §8.11.3.3 makes visibility the default. `/VE` could still
        // decide it, but pdfcer does not evaluate visibility
        // expressions (see the fn docs), and refusing to guess shows
        // the content rather than hiding it.
        return false;
    }
    // Table 99 `/P` — the visibility POLICY, default `AnyOn`.
    //
    // This was not read at all until 2026-08-10, so every
    // membership dictionary was evaluated as `AnyOn`. The divergence
    // is not a rounding error: under `/P /AllOff` with every member
    // group OFF the standard says the content is VISIBLE, and pdfcer
    // hid it — the exact inverse of the answer, on the policy whose
    // whole purpose is "show this when the layers are off".
    //
    // Note that each arm is written as the VISIBILITY test from the
    // table and then negated once, rather than as four hand-derived
    // hidden-tests. Deriving them by hand is how `AnyOff` and
    // `AllOff` get swapped: the negation of "any member is off" is
    // "every member is on", which is not any of the other three
    // policies and is easy to write as one by mistake.
    let on = |g: &ObjId| !group_off(graph, off, *g);
    let visible = match graph
        .resolve(d.get(b"P").unwrap_or(&Object::Null))
        .as_name()
        .map(|n| n.as_bytes().to_vec())
        .as_deref()
    {
        Some(b"AllOn") => members.iter().all(on),
        Some(b"AnyOff") => members.iter().any(|g| !on(g)),
        Some(b"AllOff") => members.iter().all(|g| !on(g)),
        // `AnyOn` explicitly, and every other value: Table 99 names
        // four policies and gives `AnyOn` as the default, so an
        // unrecognised name falls back to the default rather than
        // inventing a fifth behaviour.
        _ => members.iter().any(on),
    };
    !visible
}

/// What a viewer's `/AS` usage application left unapplied, and why.
///
/// Returned alongside the state so a shell can say what it did not do.
/// A layer whose visibility is auto-managed by a category pdfcer cannot
/// evaluate is a layer showing the `/D` answer while the document asked
/// for a computed one — indistinguishable, from outside, from pdfcer
/// ignoring `/AS` entirely.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageNotes {
    /// Usage application dictionaries of the applied event examined.
    pub applications: usize,
    /// Groups whose state a category actually decided.
    pub groups_managed: usize,
    /// Categories named in a `/Category` array that pdfcer cannot
    /// evaluate: `Language` (needs a system locale), `User` (needs an
    /// identity), and `CreatorInfo`/`PageElement` (§8.11.4.4 defines no
    /// behaviour for them at all — `DA-N13`).
    pub categories_unevaluable: usize,
    /// `/AS` entries of another `/Event`. Counted, not applied: §8.11.4.5
    /// scopes the viewer's examination to `Event` `View`, and `Print`/`Export`
    /// apply only for the duration of that operation.
    pub non_view_events: usize,
}

/// A single category's recommendation for one group, or `None` for
/// "this category yielded no recommendation".
///
/// # `None` is not `OFF`, and that distinction is the whole clause
///
/// §8.11.4.4's aggregation sentence reads *"If all the entries yield a
/// recommended state of `ON`, the group's state shall be set to `ON`;
/// otherwise, its state shall be set to `OFF`"*, which taken alone makes
/// a missing sub-dictionary an `OFF`. The standard then refutes that
/// twice in its own text: the `Print` bullet says an absent `PrintState`
/// leaves the state *"unchanged"*, and the §8.11.4.4 EXAMPLE says a
/// group with no `/Zoom` *"shall not be affected by zoom level
/// changes"*. `Language` goes the other way and explicitly assigns `OFF`
/// to non-matching groups.
///
/// Three loci, three answers. The reading that makes all four sentences
/// simultaneously true — and the one implemented here — is that an
/// absent category yields NO recommendation and is excluded from the
/// conjunction, rather than contributing a false.
///
/// Corroborated by the standard's own stated rationale for permitting
/// multiple same-`Event` entries: *"to allow documents with incompatible
/// usage application dictionaries to be combined into larger documents
/// and have their behaviour preserved"*. Under absent-means-`OFF`,
/// merging two documents blacks out every layer lacking a merged
/// category — precisely what that sentence exists to prevent.
///
/// Recorded in the spec corpus as `DA.16.4`, and registered as setting
/// candidate `DA-A13` (*absent usage category ⇒ skip | force OFF*). No
/// knob is offered: the alternative reading contradicts the standard's
/// own assembly rationale, which makes this a defended default rather
/// than a fork. See `ARCHITECTURE.md` for the difference.
type Recommendation = Option<bool>;

/// Evaluate one usage category for one group (§8.11.4.4, Table 102).
///
/// `magnification` is a SCALE FACTOR where `1.0` is 100 %.
/// §8.11.4.4 never defines the quantity it compares against — it says
/// only "the current magnification level of the document" — so the unit
/// is sourced from §12.3.2.2 (`/XYZ`: "magnified by the **factor**
/// `zoom`") and Annex C.2 ("between approximately 8 percent and 6400
/// percent"), plus the clause's own EXAMPLE, whose `[0,1) [1,2) [2,20)`
/// bands are captioned "20000 foot view" through "1000 foot view".
fn usage_recommendation<G: ObjectGraph + ?Sized>(
    graph: &G,
    usage: &Dict,
    category: &[u8],
    magnification: f32,
) -> Recommendation {
    let sub = graph
        .resolve(usage.get(category).unwrap_or(&Object::Null))
        .as_dict()?;
    match category {
        // Table 102: "A dictionary that shall have a single entry,
        // ViewState, a name that shall have a value of either ON or
        // OFF". A missing or unrecognised value is not repaired — it
        // yields no recommendation, which leaves the `/D` state standing.
        b"View" => state_name(graph, sub, b"ViewState"),
        // Table 102's `Print` is the loose one: "may contain the
        // following optional entries", both optional. §8.11.4.4 states
        // the absent case outright — "If PrintState is not present, the
        // state of the optional content group shall be left unchanged" —
        // which is `None`, and is where the excluded-from-the-conjunction
        // reading is sourced rather than inferred.
        b"Print" => state_name(graph, sub, b"PrintState"),
        b"Export" => state_name(graph, sub, b"ExportState"),
        // §8.11.4.4: "If the current magnification level of the document
        // is greater than or equal to `min` and less than `max`, the ON
        // state shall be used; otherwise, OFF shall be used."
        //
        // HALF-OPEN, `[min, max)`, and deliberately implemented with no
        // epsilon: `/max 1.0` is OFF at exactly 100 % and ON at 99.99 %.
        // That is the specified boundary and softening it would make a
        // layer appear at a magnification the document excluded.
        //
        // Defaults are Table 102's own: `min` 0, `max` infinity — so an
        // absent bound is unbounded on that side. An inverted or empty
        // range (`min >= max`) is NOT repaired: the standard imposes no
        // `min <= max` constraint and states no recovery, and the
        // predicate degrades to permanently-OFF, which is the honest
        // reading of a range that admits nothing.
        b"Zoom" => {
            let min = number(graph, sub.get(b"min")).unwrap_or(0.0);
            let max = number(graph, sub.get(b"max")).unwrap_or(f32::INFINITY);
            Some(magnification >= min && magnification < max)
        }
        // `Language` and `User` need a system locale and an identity
        // that pdfcer has no concept of; `CreatorInfo` and `PageElement`
        // have no defined effect on state at all (`DA-N13`). All four
        // are counted as unevaluable by the caller rather than guessed.
        _ => None,
    }
}

/// A `/ViewState`-style name as a boolean, `None` for absent or
/// unrecognised.
fn state_name<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict, key: &[u8]) -> Recommendation {
    match graph
        .resolve(dict.get(key).unwrap_or(&Object::Null))
        .as_name()?
        .as_bytes()
    {
        b"ON" => Some(true),
        b"OFF" => Some(false),
        _ => None,
    }
}

/// A number entry as `f32`, `None` if absent or not numeric.
fn number<G: ObjectGraph + ?Sized>(graph: &G, obj: Option<&Object>) -> Option<f32> {
    match graph.resolve(obj?) {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

/// Apply the `View`-event `/AS` usage applications on top of the
/// `/D`-initial state (§8.11.4.4 and §8.11.4.5).
///
/// # This function must never be reachable from a print or export path
///
/// That is a `shall not`, not a preference. §8.11.4.5, of the
/// `/D`-initial state: *"This state shall be the state used by printing
/// and aggregating application. **Such applications shall not apply the
/// changes based on usage application dictionaries described below.**"*
/// Only then: *"The remaining discussion in this sub-clause applies only
/// to viewer applications. Such applications shall examine the `AS`
/// array…"*
///
/// So [`optional_content_default_off`] is not merely a first step that
/// this refines — it is the complete and correct answer for printing and
/// for aggregation, and calling this on the way to a printed page would
/// violate the standard rather than merely differ from it. The two are
/// separate functions so that the print path cannot acquire this one by
/// accident. An interactive viewer's print has its own rule:
/// [`apply_print_usage`].
///
/// # It must be re-run when the magnification changes
///
/// §8.11.4.5: *"Whenever there is a change to a factor that the usage
/// application dictionaries with event type `View` depend on (such as
/// zoom level), the corresponding dictionaries shall be reapplied."*
/// Without the re-run the `Zoom` category does not work at all — a
/// layer banded to `[2.0, 20.0)` would keep whatever state it had when
/// the document opened.
///
/// # The operator's manual overrides sit ABOVE this, and stay
///
/// §8.11.4.5: *"Manual changes shall override the states that were set
/// automatically. The states of these groups remain overridden and shall
/// not be readjusted based on usage application dictionaries with event
/// type `View` as long as the document is open (or until the user
/// reverts the document to its original state)."*
///
/// That is why `pdfcer_render::LayerVisibility` REPLACES the document's
/// answer rather than merging with it — a merge would let a zoom change
/// re-decide a layer the operator had toggled, which the sentence above
/// forbids. The contract was argued for on its own terms before this
/// clause was read; the clause turns out to require it.
///
/// Two details of that sentence are worth carrying: the stickiness is
/// **per group** (*"the states of these groups"*), so toggling layer A
/// must not freeze layer B's zoom behaviour; and the standard names the
/// release — *"until the user reverts the document to its original
/// state"* — which is exactly the Layers panel's **Reset**.
///
/// # Aggregation across several applications
///
/// §8.11.4.4: *"If a given optional content group appears in more than
/// one `OCGs` array, its state shall be `ON` only if all categories in
/// all the usage application dictionaries it appears in shall have a
/// state of `ON`."*
///
/// A global conjunction: `OFF` dominates, and the result is
/// **order-independent**. Note that this is the opposite algebra to the
/// `/D` `/ON`//`/OFF` arrays in the same clause, where the order is
/// load-bearing (decision 038) — do not carry last-writer-wins thinking
/// across that boundary.
#[must_use]
pub fn apply_view_usage<G: ObjectGraph + ?Sized>(
    graph: &G,
    off: &mut BTreeSet<ObjId>,
    magnification: f32,
) -> UsageNotes {
    apply_event_usage(graph, off, b"View", magnification)
}

/// Apply the `Print`-event `/AS` usage applications over `off`, the state an
/// interactive viewer's layers are in as it prints (§8.11.4.5).
///
/// **For an interactive print only.** §8.11.4.5 gives printing two answers:
/// a printing application that interacts with no one uses the `/D`-initial
/// state and *"shall not apply"* usage applications
/// ([`optional_content_default_off`] is its whole answer), while *"when a
/// document is printed by an interactive PDF processor, usage application
/// dictionaries with an event type `Print` shall be applied over the current
/// states"*. The change lasts for the print, so `off` is the caller's copy.
///
/// `Event` and `Category` are independent, so a `Zoom` category under a
/// `Print` event is legal; the standard names no magnification for a print and
/// this reads it as 1.0, actual size. `/PrintState` absent leaves a group
/// unchanged. In the returned notes, `non_view_events` counts entries whose
/// `/Event` is not `Print`.
#[must_use]
pub fn apply_print_usage<G: ObjectGraph + ?Sized>(
    graph: &G,
    off: &mut BTreeSet<ObjId>,
) -> UsageNotes {
    apply_event_usage(graph, off, b"Print", 1.0)
}

/// Apply `/AS` entries of `event` over `off`. §8.11.4.4's conjunction runs over
/// those entries alone (`DA-A14`): a `Print` entry cannot veto a group on screen.
fn apply_event_usage<G: ObjectGraph + ?Sized>(
    graph: &G,
    off: &mut BTreeSet<ObjId>,
    event: &[u8],
    magnification: f32,
) -> UsageNotes {
    let mut notes = UsageNotes::default();
    let Some(catalog) = graph.catalog_dict() else {
        return notes;
    };
    let Some(ocp) = graph
        .resolve(catalog.get(b"OCProperties").unwrap_or(&Object::Null))
        .as_dict()
    else {
        return notes;
    };
    let Some(d) = graph
        .resolve(ocp.get(b"D").unwrap_or(&Object::Null))
        .as_dict()
    else {
        return notes;
    };
    let Some(Object::Array(applications)) = d.get(b"AS").map(|o| graph.resolve(o)) else {
        return notes;
    };

    // Accumulated across every application before anything is written back,
    // because the rule is a conjunction: writing per-application would make
    // the outcome depend on order.
    let mut verdicts: BTreeMap<ObjId, bool> = BTreeMap::new();
    for app in applications {
        let Some(app) = graph.resolve(app).as_dict() else {
            continue;
        };
        // Table 103: `/Event` is Required and shall be View, Print or Export.
        let this_event = graph
            .resolve(app.get(b"Event").unwrap_or(&Object::Null))
            .as_name()
            .map(|n| n.as_bytes().to_vec());
        if this_event.as_deref() != Some(event) {
            notes.non_view_events += 1;
            continue;
        }
        notes.applications += 1;
        usage_application(graph, app, magnification, &mut notes, &mut verdicts);
    }

    notes.groups_managed = verdicts.len();
    for (group, on) in verdicts {
        if on {
            off.remove(&group);
        } else {
            off.insert(group);
        }
    }
    notes
}

/// One usage application dictionary's verdicts, joined into `verdicts`.
fn usage_application<G: ObjectGraph + ?Sized>(
    graph: &G,
    app: &Dict,
    magnification: f32,
    notes: &mut UsageNotes,
    verdicts: &mut BTreeMap<ObjId, bool>,
) {
    // NOTE 3's trap: `Event` and `Category` share the names View, Print and
    // Export and are independent. `<< /Event /View /Category [/Zoom] >>` is
    // legal and common, so the categories are read from `/Category` and never
    // inferred from the event.
    let categories: Vec<Vec<u8>> = match app.get(b"Category").map(|o| graph.resolve(o)) {
        Some(Object::Array(items)) => items
            .iter()
            .map(|o| graph.resolve(o))
            .filter_map(Object::as_name)
            .map(|n| n.as_bytes().to_vec())
            .collect(),
        _ => Vec::new(),
    };

    // Table 103: `/OCGs` default is an empty array, "indicating that no groups
    // shall be affected".
    for group in oc_refs(graph, app.get(b"OCGs")) {
        let Some(usage) = graph.resolved(group).as_dict().and_then(|g| {
            graph
                .resolve(g.get(b"Usage").unwrap_or(&Object::Null))
                .as_dict()
        }) else {
            continue;
        };
        for category in &categories {
            if matches!(
                category.as_slice(),
                b"Language" | b"User" | b"CreatorInfo" | b"PageElement"
            ) {
                notes.categories_unevaluable += 1;
                continue;
            }
            if let Some(recommended) = usage_recommendation(graph, usage, category, magnification) {
                // Conjunction: once any category anywhere says OFF, no later
                // ON can revive it.
                let slot = verdicts.entry(group).or_insert(true);
                *slot &= recommended;
            }
        }
    }
}

/// Collect the OCG references an `/OCGs`/`/ON`/`/OFF` entry names — either a
/// single indirect reference or an array of them (§8.11 Table 99/100/101).
///
/// # `pub(crate)` on purpose, and it must stay that way
///
/// [`crate::layers`] calls this. It briefly carried a byte-for-byte copy,
/// because this was private — and its own doc comment said so and asked
/// for the copy to be deleted if this ever became reachable. It has, and
/// it was.
///
/// The duplication mattered for a specific reason worth keeping: the
/// layers panel and the renderer must agree about **which groups a `/D`
/// array names**, or `locked` and `off` end up computed over different
/// sets of the same document — and the visible symptom is a panel that
/// says "shown" about content the page hides. Two functions cannot
/// guarantee that; one can.
///
/// Note the tolerance being shared as well as the behaviour: a single
/// reference is accepted where Table 101 says array. Both callers must
/// tolerate exactly the same malformed shapes, not merely the same
/// well-formed ones.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn oc_refs<G: ObjectGraph + ?Sized>(graph: &G, obj: Option<&Object>) -> Vec<ObjId> {
    match obj.map(|o| graph.resolve(o)) {
        Some(Object::Reference(r)) => vec![*r],
        Some(Object::Array(items)) => items.iter().filter_map(Object::as_reference).collect(),
        _ => obj.and_then(Object::as_reference).into_iter().collect(),
    }
}
