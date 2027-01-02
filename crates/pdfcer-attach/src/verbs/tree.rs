//! The `/EmbeddedFiles` name tree as the attachment verbs rewrite it.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::AttachEditError;

/// One `/Names` pair (ISO 32000-1 §7.9.6).
pub(super) struct TreeEntry {
    /// The key's bytes; `None` for a key that is neither a string nor a
    /// name, which no lookup matches.
    pub(super) key: Option<Vec<u8>>,
    /// The key as the array spells it, written back unchanged.
    spelled: Object,
    /// The file specification, or a reference to it.
    pub(super) value: Object,
}

impl TreeEntry {
    /// An entry filing `value` under `key`.
    pub(super) fn new(key: Vec<u8>, value: Object) -> Self {
        Self {
            spelled: Object::String(key.clone()),
            key: Some(key),
            value,
        }
    }

    /// Whether `list_attachments` gives this entry a row: its key reads and
    /// its value is a dictionary.
    pub(super) fn is_listed(&self, core: &SessionCore) -> bool {
        self.key.is_some() && ObjectGraph::resolve(core, &self.value).as_dict().is_some()
    }
}

/// Where the tree is, and the entries its one node holds.
pub(super) struct AttachmentTree {
    names_dict: Dict,
    /// The `/EmbeddedFiles` value, `None` in a document without the tree.
    found: Option<Object>,
    node: Dict,
    /// The pairs, in array order.
    pub(super) entries: Vec<TreeEntry>,
}

impl AttachmentTree {
    /// Read the tree `catalog` names, refusing one this crate cannot rewrite.
    pub(super) fn read(core: &SessionCore, catalog: &Dict) -> Result<Self, AttachEditError> {
        let names_dict = catalog
            .get(b"Names")
            .and_then(|names| ObjectGraph::resolve(core, names).as_dict())
            .cloned()
            .unwrap_or_default();
        let found = names_dict.get(b"EmbeddedFiles").cloned();
        let node = match &found {
            Some(object) => single_node(core, object)?,
            None => Dict::new(),
        };
        let entries = pairs(core, &node);
        Ok(Self {
            names_dict,
            found,
            node,
            entries,
        })
    }

    /// Add `entry` and order the keys as §7.9.6 requires: "lexically in
    /// ascending order by key. Shorter keys shall appear before longer
    /// ones", which a byte sort gives, since a prefix compares less.
    pub(super) fn insert(&mut self, entry: TreeEntry) {
        self.entries.push(entry);
        self.entries.sort_by(|a, b| a.key.cmp(&b.key));
    }

    /// Whether an entry is filed under `key`.
    pub(super) fn has_key(&self, key: &[u8]) -> bool {
        self.entries.iter().any(|e| e.key.as_deref() == Some(key))
    }

    /// Put the entries back where the tree was found: into the node's own
    /// object, returned as a write, or inline in `catalog`.
    pub(super) fn write(self, core: &SessionCore, catalog: &mut Dict) -> Option<ObjectWrite> {
        let mut flat = Vec::with_capacity(self.entries.len().saturating_mul(2));
        for entry in self.entries {
            flat.push(entry.spelled);
            flat.push(entry.value);
        }
        let mut node = self.node;
        node.insert(Name::from(b"Names"), Object::Array(flat));
        if let Some(Object::Reference(id)) = self.found {
            return Some(core.dict_write(id, node));
        }
        let mut names = self.names_dict;
        names.insert(Name::from(b"EmbeddedFiles"), Object::Dict(node));
        catalog.insert(Name::from(b"Names"), Object::Dict(names));
        None
    }
}

/// The tree's root, refusing one with `/Kids` or that is not a dictionary:
/// inserting into or removing from a multi-node tree means repairing every
/// `/Limits` up the chain, which is not built.
fn single_node(core: &SessionCore, tree: &Object) -> Result<Dict, AttachEditError> {
    let node = core
        .deref_dict(Some(tree))
        .ok_or(AttachEditError::AttachmentTreeUnsupported)?;
    if node.contains_key(b"Kids") {
        return Err(AttachEditError::AttachmentTreeUnsupported);
    }
    Ok(node)
}

/// The `[key value ...]` pairs of a node; none when it has no `/Names`.
fn pairs(core: &SessionCore, node: &Dict) -> Vec<TreeEntry> {
    let Some(Object::Array(flat)) = node.get(b"Names").map(|n| ObjectGraph::resolve(core, n))
    else {
        return Vec::new();
    };
    flat.as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| TreeEntry {
            key: match ObjectGraph::resolve(core, key) {
                Object::String(bytes) => Some(bytes.clone()),
                Object::Name(name) => Some(name.as_bytes().to_vec()),
                _ => None,
            },
            spelled: key.clone(),
            value: value.clone(),
        })
        .collect()
}
