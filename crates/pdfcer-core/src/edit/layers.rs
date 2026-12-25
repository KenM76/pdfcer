//! The layer handles of an [`EditSession`]: `session.layers()` reads the
//! optional content, `session.layers_mut()` edits it.
//!
//! The generic handles live in `pdfcer-layers`. [`LayersMut`] is a newtype
//! over [`pdfcer_layers::LayersMut`] only because `set_objects_layer` needs
//! `pdfcer-vector`, which `pdfcer-layers` cannot depend on.

use super::*;
use pdfcer_layers::LayersHost;

/// Layer queries on an [`EditSession`]; a `Copy` borrow from
/// [`EditSession::layers`].
pub type LayersView<'a> = pdfcer_layers::LayersView<'a, EditSession>;

/// Layer edits on an [`EditSession`], each one undo entry; from
/// [`EditSession::layers_mut`]. Everything but `set_objects_layer` is
/// [`pdfcer_layers::LayersMut`]'s, reached through `Deref`.
#[derive(Debug)]
pub struct LayersMut<'a> {
    inner: pdfcer_layers::LayersMut<'a, EditSession>,
}

impl<'a> std::ops::Deref for LayersMut<'a> {
    type Target = pdfcer_layers::LayersMut<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::DerefMut for LayersMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl LayersHost for EditSession {
    type Error = EditError;
}

impl EditSession {
    /// The layer queries of this session.
    pub const fn layers(&self) -> LayersView<'_> {
        LayersView::new(self)
    }

    /// The layer edits of this session.
    pub const fn layers_mut(&mut self) -> LayersMut<'_> {
        LayersMut {
            inner: pdfcer_layers::LayersMut::new(self),
        }
    }
}

impl LayersMut<'_> {
    /// Put page objects on a layer, move them to another, or take them off
    /// every layer (`layer: None`).
    ///
    /// `object_indices` are paint-order indices into the page's
    /// decomposition ([`objects_mut().page_objects`](crate::edit::EditSession::objects_mut)), the numbering
    /// [`objects_mut().delete_objects`](crate::edit::EditSession::objects_mut) takes. Each object is wrapped in an
    /// `/OC /name BDC … EMC` section (ISO 32000-1 §8.11.3.2) naming `layer`,
    /// an optional content group registered in `/OCProperties /OCGs`; `name`
    /// is the page's existing `/Properties` binding for the group, or a new
    /// `OC<n>` binding added to the page's resources. An enclosing `/OC`
    /// section is closed around the object and reopened after it, so its
    /// neighbours keep their layer. Every other byte stays verbatim.
    ///
    /// Objects already on exactly `layer` are counted in
    /// [`ObjectsLayerChange::unchanged`]; when every object is, nothing is
    /// written and no undo entry is recorded. Otherwise one undo entry,
    /// [`CommandKind::SetObjectsLayer`], covers the content stream and the
    /// resource binding.
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not a registered group.
    /// - [`EditError::LayerContentNotRewritable`] — an image or form XObject
    ///   in the selection carries its own `/OC` (§8.11.3.3), which a
    ///   content-stream section can only intersect, not replace.
    /// - [`EditError::VectorEdit`] wrapping
    ///   [`ObjectOutOfRange`](crate::vector::VectorEditError::ObjectOutOfRange),
    ///   [`LayerSectionHoldsTaggedContent`](crate::vector::VectorEditError::LayerSectionHoldsTaggedContent),
    ///   [`LayerSectionCrossesNesting`](crate::vector::VectorEditError::LayerSectionCrossesNesting)
    ///   or [`LayerSpanUnbalanced`](crate::vector::VectorEditError::LayerSpanUnbalanced)
    ///   — see [`crate::vector::plan_set_layer`].
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   [`EditError::DocumentEncrypted`] and the certification gate.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_model::object::ObjId;
    /// # fn f(session: &mut EditSession, welds: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let change = session.layers_mut().set_objects_layer(0, &[3, 4], Some(welds))?;
    /// assert_eq!(change.moved + change.unchanged, 2);
    /// session.layers_mut().set_objects_layer(0, &[3], None)?; // off every layer
    /// # Ok(()) }
    /// ```
    pub fn set_objects_layer(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        layer: Option<ObjId>,
    ) -> Result<ObjectsLayerChange, EditError> {
        let r = pdfcer_vector::verbs::layer::set_objects_layer(
            &mut *self.inner.session,
            page_index,
            object_indices,
            layer,
        )?;
        Ok(ObjectsLayerChange {
            moved: r.moved,
            unchanged: r.unchanged,
            property_name: r.property_name,
            binding_added: r.binding_added,
            disclosures: r.disclosures,
        })
    }
}

impl EditSession {
    /// Deprecated: use `session.layers_mut().set_layer_properties(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().set_layer_properties(..); forwarder: gui"
    )]
    pub fn set_layer_properties(
        &mut self,
        layer: ObjId,
        edit: &LayerEdit,
    ) -> Result<LayerEditOutcome, EditError> {
        self.layers_mut().set_layer_properties(layer, edit)
    }

    /// Deprecated: use `session.layers_mut().add_layer(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().add_layer(..); forwarder: gui"
    )]
    pub fn add_layer(&mut self, name: &str, edit: &LayerEdit) -> Result<ObjId, EditError> {
        self.layers_mut().add_layer(name, edit)
    }

    /// Deprecated: use `session.layers_mut().delete_layer(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().delete_layer(..); forwarder: gui"
    )]
    pub fn delete_layer(
        &mut self,
        layer: ObjId,
        policy: LayerContentPolicy,
    ) -> Result<LayerDeleteOutcome, EditError> {
        self.layers_mut().delete_layer(layer, policy)
    }

    /// Deprecated: use `session.layers_mut().flatten_layers(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().flatten_layers(..); forwarder: gui"
    )]
    pub fn flatten_layers(
        &mut self,
        hidden: HiddenLayerPolicy,
    ) -> Result<LayerFlattenOutcome, EditError> {
        self.layers_mut().flatten_layers(hidden)
    }

    /// Deprecated: use `session.layers_mut().merge_layers(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().merge_layers(..); forwarder: gui"
    )]
    pub fn merge_layers(
        &mut self,
        target: ObjId,
        merged: &[ObjId],
    ) -> Result<LayerMergeOutcome, EditError> {
        self.layers_mut().merge_layers(target, merged)
    }

    /// Deprecated: use `session.layers_mut().add_layer_folder(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().add_layer_folder(..); forwarder: gui"
    )]
    pub fn add_layer_folder(
        &mut self,
        parent: &[usize],
        index: usize,
        label: &str,
    ) -> Result<LayerOrderOutcome, EditError> {
        self.layers_mut().add_layer_folder(parent, index, label)
    }

    /// Deprecated: use `session.layers_mut().rename_layer_folder(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().rename_layer_folder(..); forwarder: gui"
    )]
    pub fn rename_layer_folder(
        &mut self,
        at: &[usize],
        label: &str,
    ) -> Result<LayerOrderOutcome, EditError> {
        self.layers_mut().rename_layer_folder(at, label)
    }

    /// Deprecated: use `session.layers_mut().delete_layer_folder(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().delete_layer_folder(..); forwarder: gui"
    )]
    pub fn delete_layer_folder(&mut self, at: &[usize]) -> Result<LayerOrderOutcome, EditError> {
        self.layers_mut().delete_layer_folder(at)
    }

    /// Deprecated: use `session.layers_mut().move_layer_node(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().move_layer_node(..); forwarder: gui"
    )]
    pub fn move_layer_node(
        &mut self,
        from: &[usize],
        parent: &[usize],
        index: usize,
    ) -> Result<LayerOrderOutcome, EditError> {
        self.layers_mut().move_layer_node(from, parent, index)
    }

    /// Deprecated: use `session.layers_mut().set_objects_layer(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.layers_mut().set_objects_layer(..); forwarder: gui"
    )]
    pub fn set_objects_layer(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        layer: Option<ObjId>,
    ) -> Result<ObjectsLayerChange, EditError> {
        self.layers_mut()
            .set_objects_layer(page_index, object_indices, layer)
    }
}
