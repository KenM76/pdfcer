//! The action strip of PDF/A conversion: every action and action entry
//! PDF/A forbids is removed (spec RAG `pdfa__req__interactive.md` rows
//! IA-20 to IA-29).

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{Claims, write_of};
use crate::PdfaLevel;

/// One action, or entry holding actions, the conversion removed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RemovedAction {
    /// The object it was removed from (`12 0`).
    pub holder: String,
    /// The key it was under: `A`, `AA`, `OpenAction`, `Next` or
    /// `JavaScript`.
    pub key: String,
    /// Why: the action type, or the rule that forbids the entry.
    pub reason: String,
}

/// Nesting followed inside one object, as the validator's walk.
const MAX_DEPTH: usize = 24;

/// Action types every level allows (IA-20).
const ALLOWED: [&[u8]; 6] = [
    b"GoTo",
    b"GoToR",
    b"Thread",
    b"URI",
    b"Named",
    b"SubmitForm",
];

/// Named actions every level allows (IA-22).
const NAMED: [&[u8]; 4] = [b"NextPage", b"PrevPage", b"FirstPage", b"LastPage"];

/// The role of a dictionary, by its own entries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Catalog,
    Page,
    Widget,
    Field,
    Other,
}

/// One object's walk: the level, the object, and what was removed.
struct Walk<'s> {
    core: &'s SessionCore,
    level: PdfaLevel,
    holder: ObjId,
    removed: Vec<RemovedAction>,
}

/// Remove every action PDF/A `level` forbids from every live object, as
/// one commit; what was removed, in object order.
pub fn strip_pdfa_actions<H: SessionHost + ?Sized>(
    host: &mut H,
    level: PdfaLevel,
) -> Vec<RemovedAction> {
    let ids = pdfcer_prepress::live_ids(&host.core().view());
    let mut objects = Vec::new();
    let mut removed = Vec::new();
    for id in ids {
        let core = host.core();
        let Some(value) = core.value(id) else {
            continue;
        };
        let mut walk = Walk {
            core,
            level,
            holder: id,
            removed: Vec::new(),
        };
        if let Some(after) = walk.object(value, 0) {
            objects.push(write_of(core, id, after));
        }
        removed.extend(walk.removed);
    }
    Claims::new(host).commit_writes(CommandKind::ConvertToPdfa, objects);
    removed
}

impl Walk<'_> {
    /// `obj` with every forbidden action removed; `None` when unchanged.
    fn object(&mut self, obj: &Object, depth: usize) -> Option<Object> {
        if depth > MAX_DEPTH {
            return None;
        }
        match obj {
            Object::Dict(d) => self.dict(d, depth).map(Object::Dict),
            Object::Stream(s) => self.dict(&s.dict, depth).map(|dict| {
                let mut s = s.clone();
                s.dict = dict;
                Object::Stream(s)
            }),
            Object::Array(items) => {
                let mut changed = false;
                let out = items
                    .iter()
                    .map(|o| match self.object(o, depth.saturating_add(1)) {
                        Some(new) => {
                            changed = true;
                            new
                        }
                        None => o.clone(),
                    })
                    .collect();
                changed.then_some(Object::Array(out))
            }
            _ => None,
        }
    }

    /// `dict` with its own action entries settled and every nested value
    /// walked; `None` when unchanged.
    fn dict(&mut self, dict: &Dict, depth: usize) -> Option<Dict> {
        let role = self.role(dict, depth);
        let mut out = Dict::new();
        let mut changed = false;
        for (key, value) in dict.iter() {
            match self.entry(role, key.as_bytes(), value) {
                Entry::Keep => {}
                Entry::Drop => {
                    changed = true;
                    continue;
                }
                Entry::Replace(new) => {
                    changed = true;
                    out.insert(key.clone(), new);
                    continue;
                }
            }
            match self.object(value, depth.saturating_add(1)) {
                Some(new) => {
                    changed = true;
                    out.insert(key.clone(), new);
                }
                None => out.insert(key.clone(), value.clone()),
            }
        }
        changed.then_some(out)
    }

    /// What happens to one entry of a dictionary of `role`.
    fn entry(&mut self, role: Role, key: &[u8], value: &Object) -> Entry {
        match key {
            b"AA" if role != Role::Other => {
                let rule = match role {
                    Role::Catalog => "the catalog cannot carry additional actions (IA-26)",
                    Role::Page => "a page cannot carry additional actions (IA-27)",
                    Role::Widget => "a widget cannot carry additional actions (IA-24)",
                    _ => "a form field cannot carry additional actions (IA-25)",
                };
                self.remove(key, rule);
                Entry::Drop
            }
            b"AA" => self.additional(value),
            b"A" if role == Role::Widget => {
                self.remove(key, "a widget cannot carry an action (IA-23, IA-24)");
                Entry::Drop
            }
            b"A" | b"OpenAction" => match self.refusal(value) {
                Some(reason) => {
                    self.remove(key, &reason);
                    Entry::Drop
                }
                None => Entry::Keep,
            },
            b"Next" => self.next(value),
            b"Names" if role == Role::Catalog => self.names(value),
            _ => Entry::Keep,
        }
    }

    /// A non-widget `/AA`: the forbidden actions out, the entry gone when
    /// none is left. An indirect `/AA` becomes direct when it changes.
    fn additional(&mut self, value: &Object) -> Entry {
        let Some(aa) = self.resolve(value).and_then(Object::as_dict).cloned() else {
            return Entry::Keep;
        };
        let mut kept = Dict::new();
        let mut changed = false;
        for (trigger, action) in aa.iter() {
            match self.refusal(action) {
                Some(reason) => {
                    let key = format!("AA/{}", String::from_utf8_lossy(trigger.as_bytes()));
                    self.remove(key.as_bytes(), &reason);
                    changed = true;
                }
                None => kept.insert(trigger.clone(), action.clone()),
            }
        }
        match (changed, kept.is_empty()) {
            (false, _) => Entry::Keep,
            (true, true) => Entry::Drop,
            (true, false) => Entry::Replace(Object::Dict(kept)),
        }
    }

    /// `/Next`: one action or an array of them (ISO 32000-1 Table 193).
    fn next(&mut self, value: &Object) -> Entry {
        let Some(Object::Array(items)) = self.resolve(value) else {
            return match self.refusal(value) {
                Some(reason) => {
                    self.remove(b"Next", &reason);
                    Entry::Drop
                }
                None => Entry::Keep,
            };
        };
        let before = items.len();
        let kept: Vec<Object> = items
            .clone()
            .into_iter()
            .filter(|item| match self.refusal(item) {
                Some(reason) => {
                    self.remove(b"Next", &reason);
                    false
                }
                None => true,
            })
            .collect();
        match kept.len() {
            n if n == before => Entry::Keep,
            0 => Entry::Drop,
            _ => Entry::Replace(Object::Array(kept)),
        }
    }

    /// The catalog's `/Names` without its `/JavaScript` tree (IA-28). An
    /// indirect name dictionary is copied direct into the catalog.
    fn names(&mut self, value: &Object) -> Entry {
        let Some(names) = self.resolve(value).and_then(Object::as_dict) else {
            return Entry::Keep;
        };
        if !names.contains_key(b"JavaScript") {
            return Entry::Keep;
        }
        let mut names = names.clone();
        names.remove(b"JavaScript");
        self.remove(
            b"Names/JavaScript",
            "document-level JavaScript is a forbidden action type (IA-28)",
        );
        Entry::Replace(Object::Dict(names))
    }

    /// Why the action `value` resolves to is forbidden; `None` when it is
    /// allowed or is not an action dictionary (a destination, say).
    fn refusal(&self, value: &Object) -> Option<String> {
        let dict = self.resolve(value)?.as_dict()?;
        let kind = dict.get(b"S").and_then(Object::as_name)?.as_bytes();
        let extra = matches!(self.level, PdfaLevel::A2b | PdfaLevel::A3b) && kind == b"GoToE";
        if !ALLOWED.contains(&kind) && !extra {
            let rule = if self.level == PdfaLevel::A1b {
                "IA-20"
            } else {
                "IA-21"
            };
            return Some(format!(
                "a {} action is not allowed ({rule})",
                String::from_utf8_lossy(kind)
            ));
        }
        if kind == b"Named" {
            let n = dict.get(b"N").and_then(Object::as_name).map(Name::as_bytes);
            if !n.is_some_and(|n| NAMED.contains(&n)) {
                let shown = n.map_or("unnamed".into(), String::from_utf8_lossy);
                return Some(format!("the named action {shown} is not allowed (IA-22)"));
            }
        }
        None
    }

    /// `value`, following one reference.
    fn resolve<'v>(&'v self, value: &'v Object) -> Option<&'v Object> {
        match value {
            Object::Reference(id) => self.core.value(*id),
            other => Some(other),
        }
    }

    /// The role of `dict`; the catalog is recognised only at its top.
    fn role(&self, dict: &Dict, depth: usize) -> Role {
        let name = |key: &[u8]| dict.get(key).and_then(Object::as_name).map(Name::as_bytes);
        let is_root = depth == 0
            && self
                .core
                .trailer
                .get(b"Root")
                .and_then(Object::as_reference)
                == Some(self.holder);
        match (name(b"Type"), name(b"Subtype")) {
            (Some(b"Catalog"), _) => Role::Catalog,
            _ if is_root => Role::Catalog,
            (Some(b"Page"), _) => Role::Page,
            (_, Some(b"Widget")) => Role::Widget,
            (_, None) if dict.contains_key(b"FT") || dict.contains_key(b"T") => Role::Field,
            _ => Role::Other,
        }
    }

    fn remove(&mut self, key: &[u8], reason: &str) {
        self.removed.push(RemovedAction {
            holder: self.holder.to_string(),
            key: String::from_utf8_lossy(key).into_owned(),
            reason: reason.to_owned(),
        });
    }
}

/// What [`Walk::entry`] decided.
enum Entry {
    Keep,
    Drop,
    Replace(Object),
}
