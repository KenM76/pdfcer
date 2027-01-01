//! The layer edit verbs: the bodies of `EditSession`'s layer methods, generic
//! over [`SessionHost`](pdfcer_session::apply::SessionHost).
//!
//! Each verb refuses with a [`LayerEditError`]; the public surface in
//! `pdfcer-core` reports the same refusal as the `EditError` twin.

pub(crate) mod layer_chain;
pub mod layer_delete;
pub mod layer_folder;
mod layer_oc;
pub mod layer_order;
mod layer_plan;
pub mod layer_props;
mod layer_view_state;
mod layer_writable;
mod layers_handle;

pub use layers_handle::{LayersHost, LayersMut, LayersView};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_session::session::{SessionCore, encryption_forbids};

/// Why a layer verb refused. Nothing was written.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LayerEditError {
    /// The document is encrypted and its permissions forbid the edit.
    #[error("{}", pdfcer_session::session::ENCRYPTED_EDIT_REFUSED)]
    DocumentEncrypted,
    /// Every object number has been given out.
    #[error("the document has no unused object number left")]
    ObjectNumbersExhausted,
    /// The page tree could not be walked.
    #[error("the page tree could not be resolved: {0}")]
    PageTree(#[from] PageTreeError),
    /// An object a verb must modify is not a dictionary.
    #[error("object {id} is not a dictionary, so /{key} cannot be set on it")]
    NotADictionary {
        /// The object that was not a dictionary.
        id: ObjId,
        /// The key the verb meant to set.
        key: &'static str,
    },
    /// A certification signature does not permit the change.
    #[error(
        "this document carries a certification signature whose permissions are enforced (ISO \
         32000-1 §12.8.4, /Perms /DocMDP, P={permission}); structural page changes are not \
         among the changes it permits, so pdfcer refuses rather than silently breaking it"
    )]
    CertificationForbidsChange {
        /// The `/DocMDP` permission value.
        permission: u8,
    },
    /// The object is not a group listed in `/OCProperties /OCGs`.
    #[error("object {id} is not a layer listed in /OCProperties /OCGs")]
    LayerNotFound {
        /// The object that was passed.
        id: ObjId,
    },
    /// A layer or folder name was empty.
    #[error("a layer or folder name cannot be empty")]
    EmptyLayerName,
    /// A layer-panel position names no entry.
    #[error("the layer panel has no entry at {}", layer_order::dotted_path(.path))]
    LayerOrderPathNotFound {
        /// The position that was passed.
        path: Vec<usize>,
    },
    /// A folder verb named a layer or an unlabelled grouping.
    #[error("the layer-panel entry at {} is not a folder", layer_order::dotted_path(.path))]
    NotALayerFolder {
        /// The position that was passed.
        path: Vec<usize>,
    },
    /// The arrangement cannot be written as `/Order` without regrouping
    /// other entries.
    #[error("the layer panel cannot hold that arrangement; it would regroup other entries")]
    LayerOrderInexpressible,
    /// The document's `/D /Order` cannot be edited safely.
    #[error("this document's layer-panel arrangement cannot be edited: {reason}")]
    LayerOrderNotEditable {
        /// Why, in words.
        reason: &'static str,
    },
    /// An entry the edit must write holds layer data it cannot write over:
    /// a stream where a dictionary belongs, whose dictionary the reader
    /// takes the data from, or a reference chain too long to follow, whose
    /// end may hold a value (ISO 32000-1 §7.3.10, §8.11.4).
    #[error("the layer data at {entry} cannot be edited without losing what it holds: {reason}")]
    LayerDataNotEditable {
        /// The entry, as a key path such as `/OCProperties /D`.
        entry: &'static str,
        /// Why, in words.
        reason: &'static str,
    },
    /// A membership dictionary names the layer.
    #[error("layer {layer} is named by the membership dictionary {ocmd}; it cannot be deleted")]
    LayerInMembership {
        /// The layer that was to be deleted.
        layer: ObjId,
        /// The membership dictionary naming it.
        ocmd: ObjId,
    },
    /// A form field's widget is on the layer.
    #[error("widget annotation {annot} is on layer {layer}; delete its form field first")]
    LayerHasWidget {
        /// The layer that was to be deleted.
        layer: ObjId,
        /// The widget annotation.
        annot: ObjId,
    },
    /// A content stream that draws on the layer cannot be rewritten.
    #[error("content stream {stream} cannot be rewritten: {reason}")]
    LayerContentNotRewritable {
        /// The stream.
        stream: ObjId,
        /// Why, in words.
        reason: &'static str,
    },
    /// Flattening met layers hidden by default and no policy for them.
    #[error(
        "{} layer(s) are hidden when the document opens; flattening must be told to remove or show what they draw",
        layers.len()
    )]
    HiddenLayersNeedPolicy {
        /// The layers hidden by the default configuration, in `/OCGs` order.
        layers: Vec<ObjId>,
    },
}

/// Refuse when the document's encryption forbids `bit`.
pub(crate) fn check_encryption(
    core: &SessionCore,
    bit: PermissionBit,
) -> Result<(), LayerEditError> {
    if encryption_forbids(&core.base, &[bit]) {
        return Err(LayerEditError::DocumentEncrypted);
    }
    Ok(())
}
