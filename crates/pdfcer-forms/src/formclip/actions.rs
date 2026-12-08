//! A clip's `/A` and `/AA` actions, made fit for another document before the
//! closure walker sees them.
//!
//! An action that names an object of the source by reference means nothing
//! once pasted, and interning it drags the object in: a go-to's page reference
//! (§12.6.4.2) pulls the whole page tree through `/Parent`. Such an action is
//! left out, with every action chained after it (§12.6.2 `/Next`), and
//! counted for the paste's disclosure. A submit, reset or hide action whose
//! field list names fields by reference (§12.7.5.2 Table 236, §12.7.5.3 Table
//! 238, §12.6.4.10 Table 210) names them by fully qualified name instead.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::BTreeMap;

use crate::forms::AcroForm;
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

/// How deep an action tree (`/Next` chains and arrays) is followed.
const MAX_ACTION_DEPTH: usize = 32;

/// Action types (§12.6.4 Table 198, and PDF 2.0's `GoToDp`) whose target is
/// an annotation, thread, optional-content group or document part of the
/// source, named by reference.
const BOUND_ACTIONS: [&[u8]; 7] = [
    b"Thread",
    b"GoTo3DView",
    b"Rendition",
    b"Movie",
    b"RichMediaExecute",
    b"SetOCGState",
    b"GoToDp",
];

/// Detaches actions read from `graph` (see the module docs).
pub(crate) struct Detacher<'g, G: ObjectGraph + ?Sized> {
    graph: &'g G,
    /// Every field, widget and grouping node of the form, to its full name.
    names: BTreeMap<ObjId, String>,
    /// The references on the current walk, so a `/Next` cycle ends.
    path: Vec<ObjId>,
    /// Action dictionaries left out so far: each bound one and those after
    /// it. A caller diffs it around each half.
    pub(crate) left_out: u32,
}

impl<'g, G: ObjectGraph + ?Sized> Detacher<'g, G> {
    /// A detacher naming fields by `form`'s full names.
    pub(crate) fn new(graph: &'g G, form: &AcroForm) -> Self {
        let mut names = BTreeMap::new();
        for field in &form.fields {
            for id in std::iter::once(field.id).chain(field.widgets.iter().map(|w| w.id)) {
                names.insert(id, field.fully_qualified_name.clone());
            }
        }
        for group in &form.groups {
            names.insert(group.id, group.fully_qualified_name.clone());
        }
        names.retain(|_, name| !name.is_empty());
        Self {
            graph,
            names,
            path: Vec::new(),
            left_out: 0,
        }
    }

    /// An `/A` value as it can travel; `None` when its first action is bound.
    pub(crate) fn action(&mut self, value: &Object) -> Option<Object> {
        self.path.clear();
        self.chain(value, 0)
    }

    /// An `/AA` value as it can travel, minus every trigger whose action is
    /// bound; `None` when no trigger is left.
    pub(crate) fn additional(&mut self, value: &Object) -> Option<Object> {
        let Object::Dict(held) = self.graph.resolve(value).clone() else {
            return None;
        };
        let mut out = Dict::new();
        for (trigger, action) in held.iter() {
            if let Some(kept) = self.action(action) {
                out.insert(trigger.clone(), kept);
            }
        }
        if out == held {
            Some(value.clone())
        } else {
            (!out.is_empty()).then_some(Object::Dict(out))
        }
    }

    /// Action (or array of actions) `a` as it can travel, by reference when
    /// nothing in it changed.
    fn chain(&mut self, a: &Object, depth: usize) -> Option<Object> {
        if depth > MAX_ACTION_DEPTH {
            self.left_out = self.left_out.saturating_add(1);
            return None;
        }
        let Object::Reference(id) = a else {
            return self.held(a, depth);
        };
        if self.path.contains(id) {
            // A back edge: §12.6.2 NOTE 1 runs an action once, so cutting the
            // edge keeps what the chain does.
            return None;
        }
        let held = self.graph.resolved(*id).clone();
        self.path.push(*id);
        let out = self.held(&held, depth);
        self.path.pop();
        match out {
            Some(out) if out == held => Some(a.clone()),
            other => other,
        }
    }

    fn held(&mut self, held: &Object, depth: usize) -> Option<Object> {
        match held {
            Object::Array(list) => self.sequence(list, depth),
            Object::Dict(action) => self.one(action, depth),
            _ => None,
        }
    }

    /// An array of actions, performed in order: those before the first bound
    /// one, which is counted with the rest.
    fn sequence(&mut self, list: &[Object], depth: usize) -> Option<Object> {
        let mut out = Vec::with_capacity(list.len());
        for (i, a) in list.iter().enumerate() {
            match self.chain(a, depth + 1) {
                Some(kept) => out.push(kept),
                None => {
                    for rest in list.iter().skip(i + 1) {
                        self.count(rest, depth + 1);
                    }
                    break;
                }
            }
        }
        (!out.is_empty()).then_some(Object::Array(out))
    }

    fn one(&mut self, action: &Dict, depth: usize) -> Option<Object> {
        let s = action
            .get(b"S")
            .and_then(Object::as_name)
            .map(Name::as_bytes);
        let bound = s.is_some_and(|s| BOUND_ACTIONS.contains(&s))
            || (s == Some(&b"GoTo"[..]) && self.goes_to_page(action))
            || !self.lists_by_name(action, s);
        if bound {
            self.left_out = self.left_out.saturating_add(1);
            if let Some(next) = action.get(b"Next") {
                self.count(next, depth + 1);
            }
            return None;
        }
        let mut out = action.clone();
        if s == Some(&b"GoTo"[..]) && starts_with_reference(self.graph, action.get(b"SD")) {
            // PDF 2.0 Table 202: `/SD` is a structure element of the source;
            // `/D`, still required, is the destination that travels.
            out.remove(b"SD");
        }
        if let Some((key, _)) = field_list(action, s)
            && let Some(list) = action.get(key)
            && let Some(named) = self.by_name(list)
        {
            out.insert(Name::from(key), named);
        }
        if let Some(next) = action.get(b"Next") {
            match self.chain(next, depth + 1) {
                Some(kept) => out.insert(Name::from(b"Next"), kept),
                None => {
                    out.remove(b"Next");
                }
            }
        }
        Some(Object::Dict(out))
    }

    /// §12.6.4.2: a go-to whose explicit destination starts with a page
    /// reference.
    fn goes_to_page(&self, action: &Dict) -> bool {
        starts_with_reference(self.graph, action.get(b"D"))
    }

    /// Whether `action`'s field list survives naming: `false` only for an
    /// include list (or a hide target) left naming nothing.
    fn lists_by_name(&self, action: &Dict, s: Option<&[u8]>) -> bool {
        let Some((key, excludes)) = field_list(action, s) else {
            return true;
        };
        let Some(list) = action.get(key) else {
            return true;
        };
        let entries = self.entries(list);
        excludes || entries.is_empty() || !self.named(&entries).is_empty()
    }

    /// `list`'s entries named, or `None` when none is a reference (the list
    /// travels as it is).
    fn by_name(&self, list: &Object) -> Option<Object> {
        let entries = self.entries(list);
        let by_reference = matches!(list, Object::Reference(_))
            || entries.iter().any(|e| matches!(e, Object::Reference(_)));
        by_reference.then(|| Object::Array(self.named(&entries)))
    }

    fn entries(&self, list: &Object) -> Vec<Object> {
        match self.graph.resolve(list) {
            Object::Array(items) => items.clone(),
            Object::Null => Vec::new(),
            _ => vec![list.clone()],
        }
    }

    /// Each entry as a text string: a reference by the full name of the
    /// field it names, a string as it is; anything else is dropped.
    fn named(&self, entries: &[Object]) -> Vec<Object> {
        entries
            .iter()
            .filter_map(|e| match e {
                Object::Reference(id) => self
                    .names
                    .get(id)
                    .map(|n| Object::String(encode_text_string(n))),
                Object::String(_) => Some(e.clone()),
                _ => None,
            })
            .collect()
    }

    /// Every action dictionary in `a`, counted as left out.
    fn count(&mut self, a: &Object, depth: usize) {
        if depth > MAX_ACTION_DEPTH {
            return;
        }
        if let Object::Reference(id) = a {
            if self.path.contains(id) {
                return;
            }
            self.path.push(*id);
            let held = self.graph.resolved(*id).clone();
            self.count(&held, depth);
            self.path.pop();
            return;
        }
        match a {
            Object::Array(list) => list.iter().for_each(|x| self.count(x, depth + 1)),
            Object::Dict(action) => {
                self.left_out = self.left_out.saturating_add(1);
                if let Some(next) = action.get(b"Next") {
                    self.count(next, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// The key holding `action`'s field list, and whether it excludes: submit
/// and reset (Tables 236/238, `/Flags` bit 1 Include/Exclude) and hide
/// (Table 210 `/T`, which only includes).
fn field_list(action: &Dict, s: Option<&[u8]>) -> Option<(&'static [u8], bool)> {
    match s? {
        b"SubmitForm" | b"ResetForm" => {
            let excludes = action
                .get(b"Flags")
                .and_then(Object::as_int)
                .is_some_and(|f| f & 1 != 0);
            Some((b"Fields", excludes))
        }
        b"Hide" => Some((b"T", false)),
        _ => None,
    }
}

/// Whether `value` (resolved) is an array whose first element is a reference.
fn starts_with_reference<G: ObjectGraph + ?Sized>(graph: &G, value: Option<&Object>) -> bool {
    value
        .map(|v| graph.resolve(v))
        .and_then(Object::as_array)
        .and_then(<[Object]>::first)
        .is_some_and(|first| matches!(first, Object::Reference(_)))
}
