//! Attachment verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::AttachmentsMut` is the public
//! surface, and each of its methods is a one-line delegator mapping
//! [`AttachEditError`] onto `pdfcer_core::edit::EditError` variant for
//! variant. A verb takes any [`SessionHost`](pdfcer_session::apply::SessionHost),
//! so the wrapper's commit hooks run exactly as when the body lived in core.

mod attach;
mod clip;
mod detach;
#[doc(hidden)]
pub mod metadata_stage;
pub mod layer_delete;
pub mod layer_folder;
pub mod layer_oc;
pub mod layer_order;
pub mod layer_plan;
pub mod layer_props;

pub use attach::attach_file_with;
pub use clip::{copy_attachment, cut_attachment, paste_attachment};
pub use detach::detach_file;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum AttachEditError {
    DocumentEncrypted,
    ObjectNumbersExhausted,
    PageTree(PageTreeError),
    NotADictionary { id: ObjId, key: &'static str },
    CertificationForbidsChange { permission: u8 },
    ObjectCreationWouldExposeHiddenObjects { count: usize },
    AttachmentTreeUnsupported,
    AttachmentNotFound,
    FieldObjectIsInPageTree { name: String, object: u32 },
    LayerInMembership { layer: ObjId, ocmd: ObjId },
    LayerHasWidget { layer: ObjId, annot: ObjId },
    LayerContentNotRewritable { stream: ObjId, reason: &'static str },
    LayerNotFound { id: ObjId },
    EmptyLayerName,
    LayerOrderPathNotFound { path: Vec<usize> },
    NotALayerFolder { path: Vec<usize> },
    LayerOrderInexpressible,
    LayerOrderNotEditable { reason: &'static str },
    HiddenLayersNeedPolicy { layers: Vec<ObjId> },
}

impl From<PageTreeError> for AttachEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

/// One `/Names` key and its value (§7.9.6).
type NameTreeEntry = (Vec<u8>, Object);

/// The catalog id and a clone of its dictionary.
fn catalog_dict(core: &SessionCore) -> Result<(ObjId, Dict), AttachEditError> {
    let not_a_dict = |id| AttachEditError::NotADictionary { id, key: "Root" };
    let catalog_id = core
        .catalog_id()
        .ok_or_else(|| not_a_dict(ObjId::new(0, 0)))?;
    match core.value(catalog_id) {
        Some(Object::Dict(d)) => Ok((catalog_id, d.clone())),
        _ => Err(not_a_dict(catalog_id)),
    }
}

/// Refuse when an encrypted document's permissions lack `bit`.
fn check_encryption(core: &SessionCore, bit: PermissionBit) -> Result<(), AttachEditError> {
    if encryption_forbids(&core.base, &[bit]) {
        return Err(AttachEditError::DocumentEncrypted);
    }
    Ok(())
}

/// Refuse when a certification signature's `/P` forbids annotation-tier
/// changes (§12.8.2.2 Table 254).
fn check_certification(core: &SessionCore) -> Result<(), AttachEditError> {
    match census(core).annotation_refusal() {
        Some(permission) => Err(AttachEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The guards every object-creating verb applies, in their order
/// (encryption, certification, a filtering `/Size`), then the catalog.
fn creation_catalog(core: &SessionCore) -> Result<(ObjId, Dict), AttachEditError> {
    check_encryption(core, PermissionBit::Annotate)?;
    check_certification(core)?;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AttachEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    catalog_dict(core)
}

/// The root node of the `/EmbeddedFiles` tree named by `tree_obj`, refusing
/// a multi-node tree (`/Kids`) or a root that is not a dictionary: inserting
/// into or removing from one means repairing every `/Limits` up the chain,
/// which is not built.
fn single_node(core: &SessionCore, tree_obj: &Object) -> Result<Dict, AttachEditError> {
    let node = core
        .deref_dict(Some(tree_obj))
        .ok_or(AttachEditError::AttachmentTreeUnsupported)?;
    if node.contains_key(b"Kids") {
        return Err(AttachEditError::AttachmentTreeUnsupported);
    }
    Ok(node)
}

/// The `[key value ...]` pairs of a single-node tree (§7.9.6).
fn node_pairs(core: &SessionCore, node: &Dict) -> Option<Vec<NameTreeEntry>> {
    let Some(Object::Array(arr)) = core.deref(node.get(b"Names")) else {
        return None;
    };
    Some(
        arr.as_chunks::<2>()
            .0
            .iter()
            .filter_map(|pair| match pair {
                [Object::String(k), value] => Some((k.clone(), value.clone())),
                _ => None,
            })
            .collect(),
    )
}

/// A single-node name-tree root holding `entries` with `key` set to `value`
/// (replacing any entry of that key), sorted as §7.9.6 requires: "lexically
/// in ascending order by key. Shorter keys shall appear before longer ones",
/// which a byte-slice sort gives, since a prefix compares less.
fn name_tree_root(mut entries: Vec<NameTreeEntry>, key: Vec<u8>, value: Object) -> Dict {
    entries.retain(|(k, _)| k != &key);
    entries.push((key, value));
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    names_node(entries, Dict::new())
}

/// `node` with its `/Names` set to the flat `[key value ...]` of `entries`.
fn names_node(entries: Vec<NameTreeEntry>, mut node: Dict) -> Dict {
    let mut flat = Vec::with_capacity(entries.len().saturating_mul(2));
    for (k, v) in entries {
        flat.push(Object::String(k));
        flat.push(v);
    }
    node.insert(Name::from(b"Names"), Object::Array(flat));
    node
}
