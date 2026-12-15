//! Placing a new field in the field tree and its page /Annots.

use super::author_kernel::*;
use super::author_spec::*;
use super::{FieldRefusal, FormEditError};
use crate::annot_author;
use crate::forms;
use crate::forms_author::{self};
use pdfcer_annot::style::{BorderSpec, Visibility};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Build everything a new terminal field needs to HANG somewhere: the
/// intermediate grouping nodes a dotted path requires, the `/Kids` links
/// down to the field, and the `/AcroForm /Fields` registration of
/// whichever node is the root (§3.1.4).
///
/// # Why this is one function and not "create parents, then register"
///
/// The first draft split it, and the split was wrong in a way worth
/// recording: the registration step read the parent back with
/// `value(core, parent_id)` to append to its `/Kids`, and a parent this
/// same call had just created is NOT there to read — its `ObjectWrite` is
/// still pending in the command being assembled, and `self.value` sees
/// committed state. Creating `Personal.Address.Zip` on a formless page
/// therefore failed with *"object 6 0 is not a dictionary, so /Kids
/// cannot be set on it"*.
///
/// So the chain is wired at BUILD time instead: each created node is
/// emitted with its `/Kids` already pointing at the next one down, and
/// the only dictionary read back is one that genuinely pre-existed.
///
/// # What comes back
///
/// The writes, the parent the terminal hangs from (`None` ⇒ it is itself
/// a `/Fields` root), and the terminal's OWN partial name — the LAST path
/// segment, never the dotted string. §12.7.3.2 composes the FQN from the
/// ancestors' `/T`s, so writing `Personal.Address.Zip` as a `/T` under
/// `Address` would yield `Personal.Address.Personal.Address.Zip`.
///
/// # The registration rule
///
/// §12.7.3.1 makes `/Fields` the ROOT list. A node that has a `/Parent`
/// must NOT also appear there: the walk would reach it twice and give it
/// two fully-qualified names. So exactly one node is registered — the
/// topmost one this call created — and nothing is registered at all when
/// the path hangs off an existing node, because that node's own root is
/// already listed.
pub fn place_new_field(
    core: &mut SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
    field_id: ObjId,
) -> Result<(Vec<ObjectWrite>, Option<ObjId>, String), FormEditError> {
    place_new_field_needing(core, deepest, remaining, field_id, None)
}

/// [`place_new_field`], also adding `needs` to `/AcroForm /DR
/// /Font` in the same single `/AcroForm` write, for a `/DA` naming it.
pub fn place_new_field_needing(
    core: &mut SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
    field_id: ObjId,
    needs: Option<pdfcer_fonts::fontdata::Std14>,
) -> Result<(Vec<ObjectWrite>, Option<ObjId>, String), FormEditError> {
    let (mut writes, parent, partial, register) =
        place_new_field_deferred(core, deepest, remaining, field_id)?;
    if let Some(root) = register {
        let also: Vec<_> = needs.into_iter().collect();
        let dr_fonts = dr_font_objects(core, &also)?;
        let (af, held) = acroform_register_write(core, root, &dr_fonts)?;
        writes.push(af);
        writes.extend(held);
    } else if let Some(face) = needs {
        writes.extend(acroform_ensure_font_write(core, face)?.unwrap_or_default());
    }
    Ok((writes, parent, partial))
}

/// [`place_new_field`] without the `/AcroForm` write.
///
/// # Why the split exists
///
/// The registration is a whole-dictionary write to the `/AcroForm` (or to
/// the catalog holding it inline), and **two whole-dictionary writes to
/// one object inside one command do not compose** -- each is computed from
/// the pre-command state, so the second silently discards the first.
///
/// Every `add_*_field` verb touches the `/AcroForm` exactly once, so the
/// wrapper above is right for them. `paste_field` touches it four
/// ways at once -- `/Fields`, the carried `/DR` font, `/CO` and
/// `/SigFlags` -- so it needs the root handed back and does its own single
/// patch.
///
/// The fourth return value is the node to register, or `None` when the
/// path hangs off something already rooted.
pub fn place_new_field_deferred(
    core: &mut SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
    field_id: ObjId,
) -> Result<FieldPlacement, FormEditError> {
    let Some((terminal, groups)) = remaining.split_last() else {
        return Err(FieldRefusal::FieldNameEmpty.into());
    };

    refuse_descent_through_terminal(core, deepest, remaining)?;

    let (mut writes, group_ids) = new_group_writes(core, groups, deepest, field_id)?;

    // The node the terminal hangs from: the last group created, or the
    // pre-existing `deepest` when the path needed no new groups.
    let field_parent = group_ids.last().copied().or(deepest);

    // The topmost node this call introduced — the one that needs a home.
    let root_of_new_chain = group_ids.first().copied().unwrap_or(field_id);

    match deepest {
        // Hanging off something that already exists: append to ITS
        // `/Kids`. That object is committed, so reading it back is safe.
        Some(existing) => {
            let Some(Object::Dict(pd)) = core.value(existing) else {
                return Err(FormEditError::NotADictionary {
                    id: existing,
                    key: "Kids",
                });
            };
            let mut updated = pd.clone();
            let mut kids: Vec<Object> = pd
                .get(b"Kids")
                .map(|o| core.resolve(o).clone())
                .and_then(|o| o.as_array().map(<[Object]>::to_vec))
                .unwrap_or_default();
            kids.push(Object::Reference(root_of_new_chain));
            updated.insert(Name::from(b"Kids"), Object::Array(kids));
            let before = core.state.get(&existing).cloned();
            writes.push(ObjectWrite {
                id: existing,
                before,
                after: Some(Object::Dict(updated)),
            });
        }
        // Nothing on the path existed: the chain's top is a new root,
        // which the CALLER registers -- see this function's doc comment.
        None => {
            return Ok((
                writes,
                field_parent,
                terminal.clone(),
                Some(root_of_new_chain),
            ));
        }
    }

    Ok((writes, field_parent, terminal.clone(), None))
}

/// Refuses a path that would hang new groups beneath an existing terminal field.
fn refuse_descent_through_terminal(
    core: &SessionCore,
    deepest: Option<ObjId>,
    remaining: &[String],
) -> Result<(), FormEditError> {
    // THE PATH MUST NOT DESCEND THROUGH AN EXISTING TERMINAL FIELD
    // (`Pass 174.8`).
    //
    // `resolve_field_path` returns `Vacant { deepest, remaining }` for
    // BOTH "nothing below this group exists yet" and "the path wants to
    // descend through a terminal", and its own comment says the caller
    // "can refuse or create beneath it as its own rules require".
    // **No caller refused**, so `add-text-field --name "Text.2"` against
    // an existing terminal `Text` appended a `/Kids` to it, which by
    // §12.7.3.1 makes `Text` non-terminal — and Table 220 gives a
    // non-terminal no type of its own, so its `/FT`, its `/V` and its
    // widget stopped belonging to any field. Measured on the shell's own
    // four-command reproduction: a filled-in field gone from the listing,
    // its box still drawn on the page and belonging to nothing
    // addressable, and the command reporting success with `changed=4`.
    //
    // NOT "the value is deleted" -- see `FieldPathCrossesTerminal`'s own
    // docs for the object graph. The `/V` survives in the bytes; what it
    // stops being is a FIELD's. The distinction matters to anyone
    // diagnosing it, because an orphaned-widget census reports nothing.
    //
    // The test is "has no field kids", not a heuristic about `/FT` or
    // `/V`, because that IS §12.7.3.1's definition of terminal: *"a field
    // that does not have kids that are fields"*. An empty grouping node
    // is a terminal by the standard's own words, so refusing there is
    // correct rather than conservative — and nothing in pdfcer authors one.
    //
    // Placed HERE, in the single deferred choke point, rather than in each
    // `add_*_field`: all three authoring verbs and `paste_field` reach it,
    // and the sibling guard this mirrors (`NameIsGroupingNode`) is spread
    // across five call sites and had to be written five times.
    //
    // `fqn` IS REBUILT FROM THE TERMINAL'S OWN NAME PLUS THE TAIL, NOT
    // TAKEN FROM `remaining`. `remaining` is only the UNMATCHED tail — for
    // `Text.2` over an existing `Text` it is just `["2"]`, and the first
    // draft of this guard duly told the operator *"cannot create `2`"*,
    // which is not a name they typed and not one they could search for.
    // A refusal that renames the request is a refusal the operator has to
    // decode before they can act on it.
    if let Some(existing) = deepest.filter(|id| forms_author::child_field_count(core, *id) == 0) {
        let terminal = forms_author::fully_qualified_name(core, existing)
            .unwrap_or_else(|| "<unnamed>".to_owned());
        let mut fqn = terminal.clone();
        fqn.push('.');
        fqn.push_str(&remaining.join("."));
        return Err(
            forms_author::FormAuthorError::FieldPathCrossesTerminal { fqn, terminal }.into(),
        );
    }
    Ok(())
}

/// Allocates and writes the grouping nodes a new field path needs, each naming the next.
fn new_group_writes(
    core: &mut SessionCore,
    groups: &[String],
    deepest: Option<ObjId>,
    field_id: ObjId,
) -> Result<(Vec<ObjectWrite>, Vec<ObjId>), FormEditError> {
    let mut writes = Vec::new();
    // Allocate every grouping node first, so each can name the next.
    let mut group_ids = Vec::with_capacity(groups.len());
    for _ in groups {
        group_ids.push(ObjId::new(
            core.alloc_number()
                .ok_or(FormEditError::ObjectNumbersExhausted)?,
            0,
        ));
    }

    for (i, segment) in groups.iter().enumerate() {
        let Some(id) = group_ids.get(i).copied() else {
            continue;
        };
        let mut d = Dict::new();
        d.insert(
            Name::from(b"T"),
            Object::String(encode_text_string(segment)),
        );
        // NO `/FT`: Table 220 — a non-terminal field has no type of its
        // own. Writing one would make every terminal beneath it inherit a
        // type the operator never asked these siblings to share.
        let child = group_ids.iter().skip(i).nth(1).copied().unwrap_or(field_id);
        d.insert(
            Name::from(b"Kids"),
            Object::Array(vec![Object::Reference(child)]),
        );
        // The first group's parent is whatever already existed; the rest
        // chain to the group above them.
        let parent = if i == 0 {
            deepest
        } else {
            group_ids.get(i.saturating_sub(1)).copied()
        };
        if let Some(p) = parent {
            d.insert(Name::from(b"Parent"), Object::Reference(p));
        }
        writes.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(d)),
        });
    }
    Ok((writes, group_ids))
}

/// The `/Rect`, `/P`, `/T`, `/F` and `/TU` entries every authored widget
/// carries, as a merged field+widget dictionary (§12.5.6.19).
///
/// `/F 4` is §12.5.3 Table 165 bit 3 (Print). Without it the field is on
/// screen and absent from paper, which is not what an operator placing a
/// form field means — and is a difference they would not see until
/// printing.
pub fn widget_base_dict(
    name: &str,
    rect: page_tree::Rect,
    page_id: ObjId,
    tooltip: &TooltipChoice,
    border: BorderSpec,
    dash: Option<&annot_author::BorderDash>,
    visibility: Visibility,
) -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    d.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
    d.insert(Name::from(b"T"), Object::String(encode_text_string(name)));
    d.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(rect.llx),
            Object::Real(rect.lly),
            Object::Real(rect.urx),
            Object::Real(rect.ury),
        ]),
    );
    d.insert(Name::from(b"P"), Object::Reference(page_id));
    // `/F` and `/BS` are parameters rather than the hard-coded defaults
    // they used to be.
    //
    // # Why they moved HERE rather than into each field type
    //
    // Border style and visibility are properties of a WIDGET
    // ANNOTATION (§12.5.3 Table 165, §12.5.4 Table 166), not of a field.
    // A check box has a border for exactly the same reason a text field
    // does. They landed on `NewTextField` alone first, which made a
    // capability arbitrary by field type — an operator could give a text
    // field a dashed border and not a check box, for no reason either
    // could see.
    //
    // Putting them in the shared base means the four field types cannot
    // drift apart on this, which is R171's shape: one rule, one place.
    // Password and comb correctly stay on `NewTextField` — those really
    // are text-only, being `/Ff` bits on a `/Tx` field.
    d.insert(Name::from(b"F"), Object::Integer(visibility.flags()));
    d.insert(Name::from(b"BS"), Object::Dict(border_dict(border, dash)));
    // `/TU` only when the operator SUPPLIED one. A declined tooltip
    // writes nothing and is reported instead (R105) — an empty `/TU`
    // would be worse than none, because a screen reader would announce
    // an empty accessibility name rather than falling back to `/T`.
    if let Some(tu) = tooltip.text() {
        d.insert(Name::from(b"TU"), Object::String(encode_text_string(tu)));
    }
    d
}

/// Read the facts about an existing radio group that a new member has to
/// be checked against.
///
/// Read through [`forms::parse_acroform`] rather than off the raw dict so
/// that inherited flags and `/Kids` widgets are resolved the same way
/// every other consumer resolves them — a second, private reading of the
/// same graph is how two parts of a program come to disagree about what a
/// document says.
pub fn radio_group_state(
    core: &SessionCore,
    field_id: ObjId,
    fqn: &str,
) -> Result<RadioGroupState, FormEditError> {
    let form = forms::parse_acroform(core).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let field = form
        .fields
        .iter()
        .find(|f| f.id == field_id)
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?;
    Ok(RadioGroupState {
        // `radios_in_unison()` is the TYPE-GATED predicate: `/Ff` bit 26
        // is `RichText` on a text field and only means unison on a radio,
        // so the raw bit is never tested directly.
        in_unison: field.radios_in_unison(),
        no_toggle_to_off: field.flags.has(forms::FieldFlags::NO_TOGGLE_TO_OFF),
        // A button field carrying `/Opt` is using Table 227's positional
        // form: its `/AP /N` keys are indices into that array.
        positional_opt: !field.options.is_empty(),
        on_states: field
            .widgets
            .iter()
            .flat_map(|w| w.on_states.iter().cloned())
            .collect(),
    })
}

/// Append one annotation reference to a page's `/Annots`
/// ([`pdfcer_annot::verbs::annots_append`]), refusing in this crate's terms.
pub fn annots_writes(
    core: &mut SessionCore,
    page_id: ObjId,
    annot_ref_id: ObjId,
    slots: &[PageSlot],
) -> Result<Vec<ObjectWrite>, FormEditError> {
    annots_append(core, page_id, &[annot_ref_id], slots)
}

/// [`annots_writes`] for several references added together.
pub fn annots_append(
    core: &mut SessionCore,
    page_id: ObjId,
    new_ids: &[ObjId],
    slots: &[PageSlot],
) -> Result<Vec<ObjectWrite>, FormEditError> {
    use pdfcer_annot::verbs::AnnotEditError as A;
    pdfcer_annot::verbs::annots_append(core, page_id, new_ids, slots).map_err(|e| match e {
        A::NotADictionary { id, key } => FormEditError::NotADictionary { id, key },
        A::AnnotsNotAnArray { page } => FieldRefusal::AnnotsNotAnArray { page }.into(),
        A::ObjectNumbersExhausted => FormEditError::ObjectNumbersExhausted,
        other => FieldRefusal::Annot(other).into(),
    })
}

/// `(writes, the terminal's parent, the terminal's own partial name, the node
/// to register)`.
pub type FieldPlacement = (Vec<ObjectWrite>, Option<ObjId>, String, Option<ObjId>);
