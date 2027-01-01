//! The `/D /Order` arrangement as an editable tree, so the layer-panel verbs
//! can move, wrap and lift entries and write the array back whole
//! (ISO 32000-1 §8.11.4.3).

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};

use crate::layers::OrderNode;

/// A layer-panel position as the CLI prints it: `1.0.2`, or `root`.
pub fn dotted_path(path: &[usize]) -> String {
    if path.is_empty() {
        return "root".to_owned();
    }
    path.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// One `/D /Order` element, with arrays reached through references loaded
/// so the arrangement can be edited as a whole and written back. An array
/// keeps its object id, so moving it moves the reference.
#[derive(Debug, Clone)]
pub(crate) enum RawOrder {
    /// A group reference, a label string, or anything else, kept as is.
    Item(Object),
    /// A nested array.
    Array {
        /// The array's object, when it is indirect.
        id: Option<ObjId>,
        /// Its elements.
        items: Vec<RawOrder>,
    },
}

impl RawOrder {
    /// Load `obj`, refusing what the reader would not have read whole.
    pub fn load<G: ObjectGraph + ?Sized>(
        graph: &G,
        obj: &Object,
        depth: usize,
        seen: &mut BTreeSet<ObjId>,
        budget: &mut usize,
    ) -> Result<Self, &'static str> {
        let (id, value) = match obj.as_reference() {
            Some(id) => (Some(id), graph.value(id).cloned().unwrap_or(Object::Null)),
            None => (None, obj.clone()),
        };
        let Object::Array(items) = value else {
            return Ok(Self::Item(obj.clone()));
        };
        if depth >= crate::layers::MAX_ORDER_DEPTH {
            return Err("it nests deeper than pdfcer reads");
        }
        if let Some(id) = id
            && !seen.insert(id)
        {
            return Err("an array in it is shared or cyclic");
        }
        let mut out = Vec::with_capacity(items.len());
        for item in &items {
            if *budget == 0 {
                return Err("it has more entries than pdfcer reads");
            }
            *budget = budget.saturating_sub(1);
            out.push(Self::load(
                graph,
                item,
                depth.saturating_add(1),
                seen,
                budget,
            )?);
        }
        Ok(Self::Array { id, items: out })
    }

    /// The object to write, staging every indirect array.
    pub fn store(&self, staged: &mut BTreeMap<ObjId, Object>) -> Object {
        match self {
            Self::Item(o) => o.clone(),
            Self::Array { id, items } => {
                let array = Object::Array(items.iter().map(|i| i.store(staged)).collect());
                match id {
                    Some(id) => {
                        staged.insert(*id, array);
                        Object::Reference(*id)
                    }
                    None => array,
                }
            }
        }
    }

    /// The node reached by following `path` (child indices) from `self`, or
    /// `None` when an index is out of range.
    pub fn at(&self, path: &[usize]) -> Option<&Self> {
        match path.split_first() {
            None => Some(self),
            Some((i, rest)) => match self {
                Self::Array { items, .. } => items.get(*i)?.at(rest),
                Self::Item(_) => None,
            },
        }
    }

    /// The elements of the array at `path`.
    pub fn items_at_mut(&mut self, path: &[usize]) -> Option<&mut Vec<Self>> {
        let Self::Array { items, .. } = self else {
            return None;
        };
        match path.split_first() {
            None => Some(items),
            Some((i, rest)) => items.get_mut(*i)?.items_at_mut(rest),
        }
    }

    /// Whether this is a folder: an array whose first element is a label.
    pub fn is_folder(&self) -> bool {
        matches!(self, Self::Array { items, .. }
            if matches!(items.first(), Some(Self::Item(Object::String(_)))))
    }
}

/// Remove, from the innermost outwards, non-root arrays on `container`'s
/// path left empty. An empty sublayer array presents nothing.
pub(crate) fn prune_empty_order(root: &mut RawOrder, container: &[usize]) {
    let mut c = container.to_vec();
    while let Some((&last, parent)) = c.split_last() {
        let empty = matches!(root.at(&c), Some(RawOrder::Array { items, .. }) if items.is_empty());
        if !empty {
            break;
        }
        if let Some(items) = root.items_at_mut(parent)
            && last < items.len()
        {
            items.remove(last);
        }
        c.pop();
    }
}

/// The tree node at `path`.
pub(crate) fn order_node<'a>(tree: &'a [OrderNode], path: &[usize]) -> Option<&'a OrderNode> {
    let (first, rest) = path.split_first()?;
    let node = tree.get(*first)?;
    if rest.is_empty() {
        Some(node)
    } else {
        order_node(&node.children, rest)
    }
}

/// The children of the tree node at `path`; the root level for `[]`.
pub(crate) fn order_children_mut<'a>(
    tree: &'a mut Vec<OrderNode>,
    path: &[usize],
) -> Option<&'a mut Vec<OrderNode>> {
    match path.split_first() {
        None => Some(tree),
        Some((i, rest)) => order_children_mut(&mut tree.get_mut(*i)?.children, rest),
    }
}

/// The tree with raw positions cleared, for comparing shapes.
pub(crate) fn strip_order(nodes: &[OrderNode]) -> Vec<OrderNode> {
    nodes
        .iter()
        .map(|n| OrderNode::from_parts(n.label.clone(), n.group, strip_order(&n.children)))
        .collect()
}

/// After a removal under `path`, drop unlabelled groupings left empty, as
/// [`prune_empty_order`] does to their arrays.
pub(crate) fn drop_empty_groupings(tree: &mut Vec<OrderNode>, path: &[usize]) {
    let mut p = path.to_vec();
    while let Some((&last, parent)) = p.split_last() {
        let empty = order_node(tree, &p)
            .is_some_and(|n| n.label.is_none() && n.group.is_none() && n.children.is_empty());
        if !empty {
            break;
        }
        if let Some(kids) = order_children_mut(tree, parent)
            && last < kids.len()
        {
            kids.remove(last);
        }
        p.pop();
    }
}

/// The raw span a tree node occupies: its container array's path, and the
/// first and last indices of its own element and of the sublayer array that
/// follows it, if any.
pub(crate) fn order_extent(node: &OrderNode) -> Option<(Vec<usize>, usize, usize)> {
    let (&start, container) = node.position().split_last()?;
    let mut end = start;
    if let Some(child) = node.children.first()
        && child.position().starts_with(container)
        && let Some(&j) = child.position().get(container.len())
    {
        end = end.max(j);
    }
    Some((container.to_vec(), start, end))
}

/// Where a new child `index` of tree node `parent` goes in the raw arrays:
/// container path, element index, and whether the child must be wrapped in
/// a new sublayer array (a parent with no children yet that is not itself
/// an array).
pub(crate) fn order_insert_point(
    tree: &[OrderNode],
    root: &RawOrder,
    parent: &[usize],
    index: usize,
) -> Option<(Vec<usize>, usize, bool)> {
    let kids: &[OrderNode] = if parent.is_empty() {
        tree
    } else {
        &order_node(tree, parent)?.children
    };
    if let Some(k) = kids.get(index) {
        let (&at, c) = k.position().split_last()?;
        return Some((c.to_vec(), at, false));
    }
    if index > kids.len() {
        return None;
    }
    if let Some(last) = kids.last() {
        let (c, _, end) = order_extent(last)?;
        return Some((c, end.saturating_add(1), false));
    }
    if parent.is_empty() {
        let RawOrder::Array { items, .. } = root else {
            return None;
        };
        return Some((Vec::new(), items.len(), false));
    }
    let node = order_node(tree, parent)?;
    match root.at(node.position())? {
        RawOrder::Array { items, .. } => Some((node.position().to_vec(), items.len(), false)),
        RawOrder::Item(_) => {
            let (&at, c) = node.position().split_last()?;
            Some((c.to_vec(), at.saturating_add(1), true))
        }
    }
}

/// Edit a value that may be an indirect reference. A direct value is edited
/// in place. A reference chain shorter than `MAX_HOPS` is followed and the
/// object it ends at is edited in `staged`; the links are left as they are.
/// A chain ending at null, a missing object (ISO 32000-1 §7.3.10), a cycle
/// or past the limit is absent: `f` gets a null, and `slot` is replaced by
/// what `f` leaves there only if that is not null, so nothing is written
/// through it. The verbs refuse a too-long chain at an entry they write
/// before staging ([`super::layer_writable`]).
pub fn layer_node<T>(
    load: &dyn Fn(ObjId) -> Option<Object>,
    staged: &mut BTreeMap<ObjId, Object>,
    slot: &mut Object,
    f: impl FnOnce(&mut BTreeMap<ObjId, Object>, &mut Object) -> T,
) -> T {
    use super::layer_chain::{Chain, chain};
    match chain(load, staged, slot) {
        Chain::Direct => f(staged, slot),
        Chain::Indirect(ids) => {
            let Some(&r) = ids.last() else {
                return f(staged, &mut Object::Null);
            };
            let mut obj = staged
                .remove(&r)
                .or_else(|| load(r))
                .unwrap_or(Object::Null);
            let out = f(staged, &mut obj);
            staged.insert(r, obj);
            out
        }
        Chain::Absent | Chain::TooLong => {
            let mut obj = Object::Null;
            let out = f(staged, &mut obj);
            if !matches!(obj, Object::Null) {
                *slot = obj;
            }
            out
        }
    }
}

/// The dictionary of a dictionary or a stream.
pub fn dict_mut(o: &mut Object) -> Option<&mut Dict> {
    match o {
        Object::Dict(d) => Some(d),
        Object::Stream(s) => Some(&mut s.dict),
        _ => None,
    }
}
