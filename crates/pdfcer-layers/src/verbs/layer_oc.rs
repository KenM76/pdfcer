//! The `/OCProperties` rewrites and the content-stream scrub of `/OC`
//! sections (ISO 32000-1 §8.11.3, §8.11.4).

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::content::ContentStream;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

use super::layer_chain::{Values, edit_entry, set_membership, value_node};
use super::layer_order::layer_node;
use crate::layer_edit::LayerEdit;

/// Replace every reference to a group in `set` by `to` inside a membership
/// dictionary's `/OCGs` or `/VE` value (§8.11.2.2 Table 99), following
/// indirect arrays but not referenced dictionaries.
pub(crate) fn retarget_group_refs(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &mut BTreeMap<ObjId, Object>,
    slot: &mut Object,
    set: &BTreeSet<ObjId>,
    to: &Object,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    match slot {
        Object::Reference(r) if set.contains(r) => *slot = to.clone(),
        Object::Reference(r) => {
            if matches!(
                staged.get(r).cloned().or_else(|| load(*r)),
                Some(Object::Array(_))
            ) {
                layer_node(load, staged, slot, |staged, a| {
                    retarget_group_refs(load, staged, a, set, to, depth.saturating_add(1));
                });
            }
        }
        Object::Array(a) => {
            for x in a.iter_mut() {
                retarget_group_refs(load, staged, x, set, to, depth.saturating_add(1));
            }
        }
        _ => {}
    }
}

/// The resource names a content stream uses for the layer being deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OcNames {
    /// `/Properties` names bound to the layer.
    pub props: BTreeSet<Vec<u8>>,
    /// `/XObject` names whose XObject's `/OC` is the layer.
    pub xobjects: BTreeSet<Vec<u8>>,
}

/// What [`rewrite_oc_sections`] changed.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OcRewrite {
    pub sections: usize,
    pub paints: usize,
    pub calls: usize,
}

/// Remove group `me` from an optional content configuration dictionary
/// (Table 101): `/ON`, `/OFF`, `/Locked`, `/Order` at any depth,
/// `/RBGroups` (dropping an inner array left empty) and `/AS` (dropping an
/// entry left with no groups).
pub(crate) fn forget_group_in_config(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &mut BTreeMap<ObjId, Object>,
    d: &mut Object,
    me: &Object,
) {
    let Object::Dict(d) = d else { return };
    for key in [b"ON".as_slice(), b"OFF", b"Locked"] {
        if let Some(mut a) = d.get(key).cloned() {
            layer_node(load, staged, &mut a, |_, a| {
                if let Object::Array(a) = a {
                    a.retain(|x| x != me);
                }
            });
            d.insert(Name::from(key), a);
        }
    }
    if let Some(mut order) = d.get(b"Order").cloned() {
        forget_in_order(load, staged, &mut order, me, 0);
        d.insert(Name::from(b"Order"), order);
    }
    if let Some(mut groups) = d.get(b"RBGroups").cloned() {
        layer_node(load, staged, &mut groups, |staged, a| {
            let Object::Array(a) = a else { return };
            a.retain_mut(|inner| {
                layer_node(load, staged, inner, |_, g| match g {
                    Object::Array(g) => {
                        g.retain(|x| x != me);
                        !g.is_empty()
                    }
                    _ => true,
                })
            });
        });
        d.insert(Name::from(b"RBGroups"), groups);
    }
    if let Some(mut entries) = d.get(b"AS").cloned() {
        layer_node(load, staged, &mut entries, |staged, a| {
            let Object::Array(a) = a else { return };
            a.retain_mut(|entry| {
                layer_node(load, staged, entry, |staged, e| {
                    let Object::Dict(e) = e else { return true };
                    let Some(mut ocgs) = e.get(b"OCGs").cloned() else {
                        return true;
                    };
                    let keep = layer_node(load, staged, &mut ocgs, |_, g| match g {
                        Object::Array(g) => {
                            g.retain(|x| x != me);
                            !g.is_empty()
                        }
                        _ => true,
                    });
                    e.insert(Name::from(b"OCGs"), ocgs);
                    keep
                })
            });
        });
        d.insert(Name::from(b"AS"), entries);
    }
}

/// Remove `me` from an `/Order` array and every array nested in it
/// (§8.11.4.3). Only references to arrays are followed.
pub(crate) fn forget_in_order(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &mut BTreeMap<ObjId, Object>,
    slot: &mut Object,
    me: &Object,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    if let Object::Reference(r) = slot
        && !matches!(
            staged.get(r).cloned().or_else(|| load(*r)),
            Some(Object::Array(_))
        )
    {
        return;
    }
    layer_node(load, staged, slot, |staged, a| {
        if let Object::Array(a) = a {
            a.retain(|x| x != me);
            for x in a.iter_mut() {
                if matches!(x, Object::Array(_) | Object::Reference(_)) {
                    forget_in_order(load, staged, x, me, depth.saturating_add(1));
                }
            }
        }
    });
}

/// `cs` without the `BDC` and matching `EMC` of every `/OC /name` section
/// whose `name` is in `names.props` (§8.11.3.2).
///
/// With `remove` false what is between them is kept. With `remove` true the
/// painting inside is removed as `LayerContentPolicy::RemoveContent`
/// describes, and a `Do` of a name in `names.xobjects` is removed anywhere.
/// Each removed span becomes one space, so neighbouring tokens cannot fuse.
/// `Ok(None)` when nothing changes.
///
/// # Errors
///
/// - a section naming the layer is not closed in this stream;
/// - a removed text run's advance positions visible text after it in the
///   same text object (§9.4.4) — removing the run would move that text;
/// - a removed text run is drawn in a clipping text render mode (`Tr` 4–7,
///   §9.3.6), so removing it would change the clip;
/// - a `"` operator without its three operands.
pub(crate) fn rewrite_oc_sections(
    cs: &ContentStream,
    names: &OcNames,
    remove: bool,
) -> Result<Option<(Vec<u8>, OcRewrite)>, &'static str> {
    use pdfcer_model::content::{ContentToken, ContentTokenKind};
    let buf = cs.buf.as_slice();
    let name_of = |t: &ContentToken| match &t.kind {
        ContentTokenKind::Operand(Object::Name(n)) => Some(n.as_bytes().to_vec()),
        _ => None,
    };
    let text = |t: &ContentToken| buf.get(t.span.start..t.span.end()).unwrap_or_default();
    let mut edits: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let mut open: Vec<bool> = Vec::new();
    let mut inside = 0_usize;
    let mut count = OcRewrite::default();
    // A removed text run's advance is still owed by this text object.
    let mut moved = false;
    let mut clipping_text = false;
    for op in cs.operations() {
        let name = op.operator_name(buf);
        let whole = (
            op.operands
                .first()
                .map_or(op.operator.span.start, |t| t.span.start),
            op.operator.span.end(),
        );
        let cut =
            |edits: &mut Vec<(usize, usize, Vec<u8>)>| edits.push((whole.0, whole.1, vec![b' ']));
        match name {
            Some(b"BDC") => {
                let target = matches!(
                    op.operands,
                    [tag, n] if name_of(tag).as_deref() == Some(b"OC")
                        && name_of(n).is_some_and(|n| names.props.contains(&n))
                );
                if target {
                    cut(&mut edits);
                    count.sections = count.sections.saturating_add(1);
                    inside = inside.saturating_add(1);
                }
                open.push(target);
                continue;
            }
            Some(b"BMC") => {
                open.push(false);
                continue;
            }
            Some(b"EMC") => {
                if open.pop() == Some(true) {
                    cut(&mut edits);
                    inside = inside.saturating_sub(1);
                }
                continue;
            }
            _ => {}
        }
        if !remove {
            continue;
        }
        match name {
            Some(b"BT" | b"ET" | b"Td" | b"TD" | b"Tm" | b"T*") => moved = false,
            Some(b"Tr") => {
                clipping_text = matches!(
                    op.operands,
                    [m] if matches!(m.kind, ContentTokenKind::Operand(Object::Integer(4..=7)))
                );
            }
            _ => {}
        }
        let layer_call = name == Some(b"Do")
            && op
                .operands
                .first()
                .and_then(name_of)
                .is_some_and(|n| names.xobjects.contains(&n));
        if inside == 0 {
            match name {
                _ if layer_call => {
                    cut(&mut edits);
                    count.calls = count.calls.saturating_add(1);
                }
                Some(b"Tj" | b"TJ") if moved => {
                    return Err("removing its text would move visible text that follows it");
                }
                Some(b"'" | b"\"") => moved = false,
                _ => {}
            }
            continue;
        }
        match name {
            Some(b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s") => {
                edits.push((
                    op.operator.span.start,
                    op.operator.span.end(),
                    b"n".to_vec(),
                ));
                count.paints = count.paints.saturating_add(1);
            }
            Some(b"Tj" | b"TJ" | b"'" | b"\"") => {
                if clipping_text {
                    return Err("its text on the layer is also a clipping path");
                }
                let keep = match name {
                    Some(b"'") => b" T*".to_vec(),
                    Some(b"\"") => {
                        let [aw, ac, _] = op.operands else {
                            return Err("a \" operator does not have three operands");
                        };
                        [b" ".as_slice(), text(aw), b" Tw ", text(ac), b" Tc T*"].concat()
                    }
                    _ => vec![b' '],
                };
                edits.push((whole.0, whole.1, keep));
                moved = true;
                count.paints = count.paints.saturating_add(1);
            }
            Some(b"Do" | b"sh") | None => {
                cut(&mut edits);
                if layer_call {
                    count.calls = count.calls.saturating_add(1);
                } else {
                    count.paints = count.paints.saturating_add(1);
                }
            }
            _ => {}
        }
    }
    if open.contains(&true) {
        return Err("a layer section is not closed in the same stream");
    }
    if edits.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(buf.len());
    let mut at = 0;
    for (start, end, with) in edits {
        out.extend_from_slice(buf.get(at..start).unwrap_or_default());
        out.extend_from_slice(&with);
        at = end;
    }
    out.extend_from_slice(buf.get(at..).unwrap_or_default());
    Ok(Some((out, count)))
}

/// Apply a [`LayerEdit`]'s `/D` fields for group `me` to the default
/// configuration dictionary `d` (Table 101). A field already as asked writes
/// nothing.
///
/// Visibility is read from the array opposite `/BaseState` — `/OFF` under
/// `ON`, `/ON` under `OFF` — because that array alone decides a group's
/// initial state (§8.11.4.5 b, decision 038), so a group listed in both is
/// read and written by the same rule. A change edits that array and takes
/// the group out of the other one where it contradicts the new state.
///
/// `print`/`export` list `me` in a `/AS` usage application (Table 103) whose
/// `/Event` is `Print`/`Export` and whose `/Category` names the same: only
/// such an application makes the group's `PrintState`/`ExportState` count
/// (§8.11.4.4).
pub(crate) fn edit_default_config(
    v: &Values<'_>,
    staged: &mut BTreeMap<ObjId, Object>,
    d: &mut Dict,
    me: &Object,
    edit: &LayerEdit,
) {
    if let Some(visible) = edit.visible_by_default {
        let base_off = d
            .get(b"BaseState")
            .and_then(|b| v.resolved(staged, b))
            .is_some_and(|b| matches!(b, Object::Name(n) if n.as_bytes() == b"OFF"));
        let listed = |key: &[u8]| {
            matches!(d.get(key).and_then(|a| v.resolved(staged, a)),
                Some(Object::Array(a)) if a.contains(me))
        };
        let (key, member, now) = if base_off {
            (&b"ON"[..], visible, listed(b"ON"))
        } else {
            (&b"OFF"[..], !visible, !listed(b"OFF"))
        };
        if now != visible {
            edit_entry(d, key, |slot| set_membership(v, staged, slot, me, member));
            // The other array no longer contradicts the new state, so a
            // reader that ignores `/BaseState` reads it the same way.
            let other = if visible { &b"OFF"[..] } else { &b"ON"[..] };
            edit_entry(d, other, |slot| set_membership(v, staged, slot, me, false));
        }
    }
    if let Some(locked) = edit.locked {
        edit_entry(d, b"Locked", |slot| {
            set_membership(v, staged, slot, me, locked);
        });
    }
    for (state, event) in [(edit.print, &b"Print"[..]), (edit.export, &b"Export"[..])] {
        let Some(state) = state else { continue };
        let listed = state.as_name().is_some();
        edit_entry(d, b"AS", |slot| {
            edit_usage_applications(v, staged, slot, me, event, listed);
        });
    }
}

/// Whether usage application `e` applies `event`'s state entry: its
/// `/Event` is `event` and its `/Category` array names it (Table 103).
fn applies_to(v: &Values<'_>, staged: &BTreeMap<ObjId, Object>, e: &Dict, event: &[u8]) -> bool {
    let is_event = |o: &Object| {
        v.resolved(staged, o)
            .is_some_and(|o| matches!(o, Object::Name(n) if n.as_bytes() == event))
    };
    e.get(b"Event").is_some_and(is_event)
        && matches!(
            e.get(b"Category").and_then(|c| v.resolved(staged, c)),
            Some(Object::Array(items)) if items.iter().any(is_event)
        )
}

/// Whether usage application `e` lists `me` in its `/OCGs`.
fn lists(v: &Values<'_>, staged: &BTreeMap<ObjId, Object>, e: &Dict, me: &Object) -> bool {
    matches!(
        e.get(b"OCGs").and_then(|o| v.resolved(staged, o)),
        Some(Object::Array(a)) if a.contains(me)
    )
}

/// List (`listed`) or unlist `me` in the `/AS` applications that apply
/// `event`. Listing adds `me` to the first such application, or appends a new
/// one, unless one already lists it. Unlisting removes it from every such
/// application and drops a direct application it left with no groups.
fn edit_usage_applications(
    v: &Values<'_>,
    staged: &mut BTreeMap<ObjId, Object>,
    slot: &mut Object,
    me: &Object,
    event: &[u8],
    listed: bool,
) {
    let mut entry = Dict::new();
    entry.insert(Name::from(b"Event"), Object::Name(Name(event.to_vec())));
    entry.insert(Name::from(b"OCGs"), Object::Array(vec![me.clone()]));
    entry.insert(
        Name::from(b"Category"),
        Object::Array(vec![Object::Name(Name(event.to_vec()))]),
    );
    let Some(Object::Array(apps)) = v.resolved(staged, slot) else {
        if listed {
            *slot = Object::Array(vec![Object::Dict(entry)]);
        }
        return;
    };
    let applying: Vec<(bool, bool)> = apps
        .iter()
        .map(|a| match v.resolved(staged, a) {
            Some(Object::Dict(e)) if applies_to(v, staged, &e, event) => {
                (true, lists(v, staged, &e, me))
            }
            _ => (false, false),
        })
        .collect();
    if listed == applying.iter().any(|&(_, has)| has) {
        return;
    }
    let first = applying.iter().position(|&(applies, _)| applies);
    let direct = !matches!(slot, Object::Reference(_));
    value_node(v, staged, slot, |staged, list| {
        let Object::Array(list) = list else { return };
        if listed && first.is_none() {
            list.push(Object::Dict(entry));
            return;
        }
        let mut kept = Vec::with_capacity(list.len());
        let apps = std::mem::take(list).into_iter().zip(applying);
        for (i, (mut app, (applies, has))) in apps.enumerate() {
            let edit = if listed { Some(i) == first } else { has };
            if !applies || !edit {
                kept.push(app);
                continue;
            }
            let emptied = value_node(v, staged, &mut app, |staged, e| {
                let Object::Dict(e) = e else { return false };
                edit_entry(e, b"OCGs", |o| set_membership(v, staged, o, me, listed));
                !listed
                    && matches!(
                        e.get(b"OCGs").and_then(|o| v.resolved(staged, o)),
                        Some(Object::Array(a)) if a.is_empty()
                    )
            });
            if !emptied || matches!(app, Object::Reference(_)) {
                kept.push(app);
            }
        }
        *list = kept;
    });
    if direct && matches!(slot, Object::Array(a) if a.is_empty()) {
        *slot = Object::Null;
    }
}
