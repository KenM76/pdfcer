//! Optional-content layer verbs.

use super::*;

impl EditSession {
    /// Edit one layer's properties: its name, whether it is visible when the
    /// document opens, whether its visibility is locked in the layer panel,
    /// whether it prints or exports, and its intent. Only the fields set in
    /// `edit` change. One undo entry, or none when nothing would change.
    ///
    /// | Field | Written to |
    /// |---|---|
    /// | `name` | the group's `/Name` (§8.11.2.1 Table 98) |
    /// | `visible_by_default` | `/OCProperties /D` `/ON` or `/OFF` (Table 101) |
    /// | `locked` | `/D /Locked` (Table 101, PDF 1.6) — a UI lock only |
    /// | `print`, `export` | the group's `/Usage /Print /PrintState` or `/Export /ExportState` (Table 102), and a `/D /AS` entry for that event (Table 103) |
    /// | `intent` | the group's `/Intent` (Table 98) |
    ///
    /// Visibility is written against `/D /BaseState`: with the default `ON`
    /// base a hidden layer is added to `/OFF` and a shown one is only removed
    /// from it; with an `OFF` base the same happens through `/ON`.
    ///
    /// A usage state takes effect only for groups listed in a `/D /AS` entry
    /// of the same event (§8.11.4.4), so [`LayerOutputState::Always`] and
    /// [`LayerOutputState::Never`] also list the group in an `/AS` entry with
    /// `/Event` and `/Category` of that name, creating one when there is
    /// none. [`LayerOutputState::WhenVisible`] removes the usage sub-dictionary
    /// and the group from those entries; an entry left with no groups is
    /// dropped.
    ///
    /// An indirect dictionary or array along the way is edited in place, so
    /// the file's structure is kept.
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not in `/OCProperties
    ///   /OCGs`, or is not a dictionary.
    /// - [`EditError::EmptyLayerName`] — `edit` renames to an empty string.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// All refusals happen before anything is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, LayerEdit, LayerOutputState};
    /// # fn run(session: &mut EditSession, layer: pdfcer_model::object::ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let edit = LayerEdit::new()
    ///     .name("Dimensions")
    ///     .locked(true)
    ///     .print(LayerOutputState::Never);
    /// let outcome = session.set_layer_properties(layer, &edit)?;
    /// assert!(outcome.changed);
    /// # Ok(()) }
    /// ```
    pub fn set_layer_properties(
        &mut self,
        layer: ObjId,
        edit: &LayerEdit,
    ) -> Result<LayerEditOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_props::set_layer_properties(
            self, layer, edit,
        )?)
    }

    /// Create a new, empty layer (an optional content group, ISO 32000-1
    /// §8.11.2) named `name`, and apply `edit`'s other fields to it.
    ///
    /// The group is appended to `/OCProperties /OCGs` and to the root of
    /// `/D /Order`, so it appears last in the layer panel. A document with
    /// no `/OCProperties` gains one; a `/D` with no `/Order` gains
    /// `/Order [new]`, because an absent `/Order` presents no groups at all
    /// (Table 101) and the operator asked for a layer they can see. Other
    /// groups keep their presentation. `edit.name` is ignored; `name` wins.
    /// The layer is visible by default unless `edit` says otherwise.
    ///
    /// One undo entry, [`CommandKind::AddLayer`]. Returns the new group's id.
    ///
    /// # Errors
    ///
    /// - [`EditError::EmptyLayerName`] — `name` is empty.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, LayerEdit};
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let id = session.add_layer("Welds", &LayerEdit::new().locked(true))?;
    /// # let _ = id;
    /// # Ok(()) }
    /// ```
    pub fn add_layer(&mut self, name: &str, edit: &LayerEdit) -> Result<ObjId, EditError> {
        Ok(pdfcer_attach::verbs::layer_props::add_layer(
            self, name, edit,
        )?)
    }

    /// Delete a layer (an optional content group, ISO 32000-1 §8.11.2),
    /// keeping everything drawn on it.
    ///
    /// The group is removed from `/OCProperties /OCGs` and, in the default
    /// configuration and every `/Configs` entry, from `/ON`, `/OFF`,
    /// `/Locked`, `/Order` (at any depth), `/RBGroups` and the `/AS` usage
    /// entries; an inner `/RBGroups` array or an `/AS` entry left with no
    /// groups is dropped.
    ///
    /// With [`LayerContentPolicy::KeepUnlayered`] the content stays, always
    /// visible: every `/OC /name BDC … EMC` section naming the group
    /// (§8.11.3.2) loses its `BDC` and matching `EMC` but keeps what is
    /// between them, the `/Properties` entry binding `name` is removed, and
    /// `/OC` is removed from any annotation, form or image XObject that names
    /// the group directly (§8.11.3.3). Page content, form XObjects, tiling
    /// patterns and annotation appearance streams are all rewritten. A
    /// rewritten stream is stored unfiltered, and keeps its other entries.
    ///
    /// The group object itself is left in the file, unreferenced. One undo
    /// entry, [`CommandKind::DeleteLayer`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not in `/OCProperties
    ///   /OCGs`.
    /// - [`EditError::LayerInMembership`] — an optional content membership
    ///   dictionary (§8.11.2.2) names the group; deleting it would change what
    ///   that dictionary shows.
    /// - [`EditError::LayerContentNotRewritable`] — a content stream naming
    ///   the group could not be decoded, closes a section in a different
    ///   stream, or is drawn by two pages that bind the same name
    ///   differently.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// All refusals happen before anything is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, LayerContentPolicy};
    /// # fn run(session: &mut EditSession, layer: pdfcer_model::object::ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.delete_layer(layer, LayerContentPolicy::KeepUnlayered)?;
    /// println!("{} sections unwrapped", outcome.sections);
    /// # Ok(()) }
    /// ```
    pub fn delete_layer(
        &mut self,
        layer: ObjId,
        policy: LayerContentPolicy,
    ) -> Result<LayerDeleteOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_delete::delete_layer(
            self, layer, policy,
        )?)
    }

    /// Flatten every layer into the page: afterwards the document has no
    /// layers, and each page shows what it showed when the document opened.
    ///
    /// Each layer in `/OCProperties /OCGs` is deleted as [`Self::delete_layer`]
    /// deletes it. A layer visible in the default configuration (§8.11.4.3
    /// `/D`) keeps what it draws, on no layer
    /// ([`LayerContentPolicy::KeepUnlayered`]). A hidden one is governed by
    /// `hidden`: [`HiddenLayerPolicy::Refuse`] (the default) refuses before
    /// any write, [`HiddenLayerPolicy::Remove`] removes what it draws
    /// ([`LayerContentPolicy::RemoveContent`]) and [`HiddenLayerPolicy::Show`]
    /// keeps it, now always visible. Under `Remove`, content nested in a
    /// hidden layer's section goes with it, whatever its own layer.
    ///
    /// Only the default configuration's on/off state decides; print and
    /// export usage (§8.11.4.4) do not. Content on a group missing from
    /// `/OCGs` is left on it and reported. Removal is not redaction: an
    /// incremental save keeps the previous revision's bytes.
    ///
    /// One undo entry, [`CommandKind::FlattenLayers`]. Nothing to flatten
    /// writes nothing. To preview, flatten and [`Self::undo`]: the outcome
    /// counts are the preview.
    ///
    /// # Errors
    ///
    /// - [`EditError::HiddenLayersNeedPolicy`] — a layer is hidden and
    ///   `hidden` is [`HiddenLayerPolicy::Refuse`].
    /// - Any refusal of [`Self::delete_layer`] for one of the layers, for
    ///   example [`EditError::LayerInMembership`]; the layers already
    ///   flattened are undone first, so nothing is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::{EditSession, HiddenLayerPolicy};
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.flatten_layers(HiddenLayerPolicy::Remove)?;
    /// for line in &outcome.disclosures {
    ///     println!("{line}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn flatten_layers(
        &mut self,
        hidden: HiddenLayerPolicy,
    ) -> Result<LayerFlattenOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_delete::flatten_layers(
            self, hidden,
        )?)
    }

    /// Merge the layers `merged` into `target`: everything drawn on them is
    /// drawn on `target` afterwards, and they leave the layer list.
    ///
    /// No content stream is rewritten. Every reference to a merged group
    /// becomes a reference to `target`: `/Resources /Properties` entries
    /// (so each `/OC /name BDC` section, §8.11.3.2, now names `target`),
    /// annotation and XObject `/OC` (§8.11.3.3), and the `/OCGs` and `/VE`
    /// of every membership dictionary reachable from them (§8.11.2.2). The
    /// merged groups are then removed from `/OCProperties /OCGs` and from
    /// the default and every `/Configs` configuration as
    /// [`Self::delete_layer`] removes them; the group objects stay in the
    /// file, unreferenced.
    ///
    /// Merged content takes `target`'s visibility, lock, print, export and
    /// intent; [`LayerMergeOutcome::disclosures`] says so. `target` itself,
    /// and any repeat, in `merged` is ignored; nothing left to merge writes
    /// nothing. One undo entry, [`CommandKind::MergeLayers`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `target` or a merged layer is not in
    ///   `/OCProperties /OCGs`.
    /// - [`EditError::LayerContentNotRewritable`] — more than 10000 resource
    ///   dictionaries.
    /// - [`EditError::DocumentEncrypted`] and the certification guard.
    ///
    /// All refusals happen before anything is written.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession, target: pdfcer_model::object::ObjId, other: pdfcer_model::object::ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let outcome = session.merge_layers(target, &[other])?;
    /// for line in &outcome.disclosures {
    ///     println!("{line}");
    /// }
    /// # Ok(()) }
    /// ```
    pub fn merge_layers(
        &mut self,
        target: ObjId,
        merged: &[ObjId],
    ) -> Result<LayerMergeOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_delete::merge_layers(
            self, target, merged,
        )?)
    }

    /// Add a folder to the layer panel, as child `index` of the entry at
    /// `parent` (`&[]` for the top level).
    ///
    /// A folder is a nested `/D /Order` array whose first element is its
    /// label (ISO 32000-1 §8.11.4.3 Table 101). It groups entries in the
    /// panel only: it has no visibility of its own and hides nothing. A
    /// position is a path of child indices into
    /// [`crate::layers::Layers::order`]; the returned
    /// [`LayerOrderOutcome::path`] is the new folder's. Only `/D /Order` is
    /// written; `/Order` is created if absent. One undo entry,
    /// [`CommandKind::EditLayerOrder`].
    ///
    /// # Errors
    ///
    /// - [`EditError::EmptyLayerName`] — `label` is empty.
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `parent`, or
    ///   `index` is past its last child.
    /// - [`EditError::LayerOrderInexpressible`] — `/Order` cannot hold a
    ///   folder there (a layer's first sublayer).
    /// - [`EditError::LayerOrderNotEditable`], [`EditError::NotADictionary`]
    ///   (no `/OCProperties`), [`EditError::DocumentEncrypted`] and the
    ///   certification guard.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let added = session.add_layer_folder(&[], 0, "Sheet metal")?;
    /// assert_eq!(added.path, vec![0]);
    /// # Ok(()) }
    /// ```
    pub fn add_layer_folder(
        &mut self,
        parent: &[usize],
        index: usize,
        label: &str,
    ) -> Result<LayerOrderOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_folder::add_layer_folder(
            self, parent, index, label,
        )?)
    }

    /// Rename the layer-panel folder or label at `at`.
    ///
    /// Writes the label string in `/D /Order` (Table 101) and nothing else.
    /// One undo entry, [`CommandKind::EditLayerOrder`], unless the label is
    /// unchanged.
    ///
    /// # Errors
    ///
    /// - [`EditError::EmptyLayerName`] — `label` is empty.
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `at`.
    /// - [`EditError::NotALayerFolder`] — the entry is a layer or an
    ///   unlabelled grouping.
    /// - As [`Self::add_layer_folder`] otherwise.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// session.rename_layer_folder(&[0], "Weldments")?;
    /// # Ok(()) }
    /// ```
    pub fn rename_layer_folder(
        &mut self,
        at: &[usize],
        label: &str,
    ) -> Result<LayerOrderOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_folder::rename_layer_folder(
            self, at, label,
        )?)
    }

    /// Remove the layer-panel folder or label at `at`, lifting what it held
    /// into its place.
    ///
    /// No layer is deleted and nothing on any page changes: the folder's
    /// entries take its position, in order. Only `/D /Order` (Table 101) is
    /// written. [`LayerOrderOutcome::path`] is where the first lifted entry
    /// now is. One undo entry, [`CommandKind::EditLayerOrder`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `at`.
    /// - [`EditError::NotALayerFolder`] — the entry is a layer or an
    ///   unlabelled grouping.
    /// - [`EditError::LayerOrderInexpressible`] — the lifted entries would
    ///   regroup with their new neighbours.
    /// - As [`Self::add_layer_folder`] otherwise.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// session.delete_layer_folder(&[0])?;
    /// # Ok(()) }
    /// ```
    pub fn delete_layer_folder(&mut self, at: &[usize]) -> Result<LayerOrderOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_folder::delete_layer_folder(
            self, at,
        )?)
    }

    /// Move the layer-panel entry at `from` — a layer with its sublayers, a
    /// folder with its contents, or a grouping — to child `index` of the
    /// entry at `parent`.
    ///
    /// `parent` and `index` are read **after** the entry is taken out, as
    /// with `Vec::remove` then `Vec::insert`. Moving a layer under another
    /// makes it a sublayer in the panel only (Table 101): visibility still
    /// follows each group's own state. Only `/D /Order` is written, and a
    /// moved indirect array keeps its object. One undo entry,
    /// [`CommandKind::EditLayerOrder`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerOrderPathNotFound`] — no entry at `from` or
    ///   `parent`, or `index` is past the last child.
    /// - [`EditError::LayerOrderInexpressible`] — `/Order` cannot hold the
    ///   result without regrouping other entries.
    /// - As [`Self::add_layer_folder`] otherwise.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use pdfcer_core::edit::EditSession;
    /// # fn run(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// // The second top-level entry into the first folder, as its first entry.
    /// session.move_layer_node(&[1], &[0], 0)?;
    /// # Ok(()) }
    /// ```
    pub fn move_layer_node(
        &mut self,
        from: &[usize],
        parent: &[usize],
        index: usize,
    ) -> Result<LayerOrderOutcome, EditError> {
        Ok(pdfcer_attach::verbs::layer_folder::move_layer_node(
            self, from, parent, index,
        )?)
    }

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
    /// let change = session.set_objects_layer(0, &[3, 4], Some(welds))?;
    /// assert_eq!(change.moved + change.unchanged, 2);
    /// session.set_objects_layer(0, &[3], None)?; // off every layer
    /// # Ok(()) }
    /// ```
    pub fn set_objects_layer(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        layer: Option<ObjId>,
    ) -> Result<ObjectsLayerChange, EditError> {
        let r = pdfcer_vector::verbs::layer::set_objects_layer(
            self,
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
