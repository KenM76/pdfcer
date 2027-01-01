//! The value types behind the layer edit verbs: what a layer edit asks for ([`LayerEdit`], the
//! content and hidden policies) and what each verb reports.
//!
//! The verbs themselves run in `pdfcer-core`'s edit session; `pdfcer_core::edit`
//! re-exports everything public here.

/// The fields `LayersMut::set_layer_properties` changes; `None` leaves a
/// field as it is. Build with [`LayerEdit::new`] and the setters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct LayerEdit {
    /// The new `/Name`. Must not be empty.
    pub name: Option<String>,
    /// Whether the layer is shown when the document opens.
    pub visible_by_default: Option<bool>,
    /// What a visibility edit does with a `/Usage /View /ViewState` a viewer
    /// applies over the `/D` state.
    pub view_state: LayerViewStatePolicy,
    /// Whether the layer panel refuses to toggle it (`/D /Locked`).
    pub locked: Option<bool>,
    /// Whether the layer prints.
    pub print: Option<LayerOutputState>,
    /// Whether the layer is kept when the document is exported.
    pub export: Option<LayerOutputState>,
    /// The layer's `/Intent`.
    pub intent: Option<LayerIntent>,
}

impl LayerEdit {
    /// An edit that changes nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rename the layer.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Show or hide the layer when the document opens.
    #[must_use]
    pub fn visible_by_default(mut self, visible: bool) -> Self {
        self.visible_by_default = Some(visible);
        self
    }

    /// Lock or unlock the layer's visibility in the layer panel.
    #[must_use]
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = Some(locked);
        self
    }

    /// Set whether the layer prints.
    #[must_use]
    pub fn print(mut self, state: LayerOutputState) -> Self {
        self.print = Some(state);
        self
    }

    /// Set whether the layer is kept on export.
    #[must_use]
    pub fn export(mut self, state: LayerOutputState) -> Self {
        self.export = Some(state);
        self
    }

    /// Set the layer's intent.
    #[must_use]
    pub fn intent(mut self, intent: LayerIntent) -> Self {
        self.intent = Some(intent);
        self
    }

    /// Set what a visibility edit does with an applied view state.
    #[must_use]
    pub fn view_state(mut self, policy: LayerViewStatePolicy) -> Self {
        self.view_state = policy;
        self
    }
}

/// What [`LayerEdit::visible_by_default`] does with the layer's
/// `/Usage /View /ViewState` (ISO 32000-1 §8.11.4.4 Table 102; ISO 32000-2
/// Table 100).
///
/// A viewer applies that view state over the `/D` state when a usage
/// application in `/D /AS` has `/Event /View`, lists the layer in `/OCGs`
/// and names `View` in `/Category` (§8.11.4.4 Table 103, §8.11.4.5).
/// Printing and aggregating applications use the `/D` state, which every
/// policy writes. A view state no application applies is never changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LayerViewStatePolicy {
    /// Set an applied view state to the requested visibility, so the
    /// document opens as asked.
    #[default]
    Follow,
    /// Leave the view state; [`LayerEditOutcome::view_differs`] reports when
    /// it still overrides the requested visibility.
    Keep,
}

pub use crate::layers::{LayerIntent, LayerOutputState};

/// What `LayersMut::delete_layer` does with the content drawn on the
/// layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerContentPolicy {
    /// Keep the content, always visible and on no layer (the default).
    #[default]
    KeepUnlayered,
    /// Remove what the layer draws, leaving the page as it looked with the
    /// layer hidden.
    ///
    /// Hidden content still applies its graphics state (§8.11.3.1: colour,
    /// transformation, clipping and text position), so only the painting
    /// goes: inside each section path-painting operators become `n` (the
    /// path still clips), `Tj`/`TJ` are removed, `'` and `"` keep their
    /// line move and spacing, and `Do`, `sh` and inline images are removed.
    /// A `Do` of an XObject whose own `/OC` is the layer is removed wherever
    /// it is. Annotations on the layer are removed from `/Annots`, with
    /// their pop-ups.
    RemoveContent,
}

/// What `LayersMut::delete_layer` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayerDeleteOutcome {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// Marked-content sections naming the layer that were unwrapped.
    pub sections: usize,
    /// Content streams rewritten.
    pub streams: usize,
    /// Annotations whose `/OC` was removed ([`LayerContentPolicy::KeepUnlayered`])
    /// or that were removed ([`LayerContentPolicy::RemoveContent`]), pop-ups
    /// not counted.
    pub annotations: usize,
    /// Form or image XObjects whose `/OC` was removed.
    pub xobjects: usize,
    /// Painting operators removed or turned into `n`: path paints, text
    /// runs, `Do`, `sh` and inline images inside the layer's sections.
    /// Always 0 for [`LayerContentPolicy::KeepUnlayered`].
    pub paints: usize,
    /// `Do` operators removed because the XObject they draw is itself on
    /// the layer. Always 0 for [`LayerContentPolicy::KeepUnlayered`].
    pub xobject_calls: usize,
}

/// What `LayersMut::flatten_layers` does with a layer hidden when the
/// document opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HiddenLayerPolicy {
    /// Refuse to flatten while any layer is hidden (the default): both other
    /// choices change what the document holds or shows.
    #[default]
    Refuse,
    /// Remove what hidden layers draw, as
    /// [`LayerContentPolicy::RemoveContent`] does. Destructive.
    Remove,
    /// Keep what hidden layers draw; it is always visible afterwards.
    Show,
}

/// What `LayersMut::flatten_layers` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayerFlattenOutcome {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// Layers removed from the layer list.
    pub layers: usize,
    /// Of those, layers hidden when the document opened.
    pub hidden_layers: usize,
    /// Marked-content sections unwrapped.
    pub sections: usize,
    /// Annotations whose `/OC` was removed, or that were removed with a
    /// hidden layer under [`HiddenLayerPolicy::Remove`].
    pub annotations: usize,
    /// Form or image XObjects whose `/OC` was removed.
    pub xobjects: usize,
    /// Painting operators and XObject calls removed with hidden layers.
    pub paints: usize,
    /// Groups not in `/OCProperties /OCGs`, left in place.
    pub unregistered: usize,
    /// What the operator is told (rule 4).
    pub disclosures: Vec<String>,
}

/// What `LayersMut::merge_layers` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayerMergeOutcome {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// Layers merged into the target and removed from the layer list.
    pub layers: usize,
    /// `/Properties` entries rebound to the target.
    pub bindings: usize,
    /// Annotations whose `/OC` now names the target.
    pub annotations: usize,
    /// Form or image XObjects whose `/OC` now names the target.
    pub xobjects: usize,
    /// Membership dictionaries whose `/OCGs` or `/VE` now name the target.
    pub memberships: usize,
    /// What the operator is told (rule 4): the merged layers took the
    /// target's properties.
    pub disclosures: Vec<String>,
}

/// What `LayersMut::set_layer_properties` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayerEditOutcome {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// Whether a viewer opening the saved file at 100% zoom still shows the
    /// layer opposite to the requested `visible_by_default`: an applied view
    /// state kept by [`LayerViewStatePolicy::Keep`], an applied zoom range,
    /// or the `/D /Intent`. `false` when no visibility was requested.
    pub view_differs: bool,
}

/// What a layer-panel arrangement edit did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayerOrderOutcome {
    /// Whether anything was written. `false` records no undo entry.
    pub changed: bool,
    /// Where the entry now is: child indices into
    /// [`crate::layers::Layers::order`], root level first. For a removed
    /// folder, where its first lifted entry now is.
    pub path: Vec<usize>,
    /// Ambiguity DA-A3: a folder was written directly after a layer in the
    /// same `/Order` array, a placement Table 101 does not define. pdfcer
    /// reads it as the layer's sibling; another reader may show it as the
    /// layer's sublayer folder.
    pub follows_layer: bool,
}

/// What `LayersMut::set_objects_layer` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectsLayerChange {
    /// Objects rewritten onto the requested layer (or off every layer).
    pub moved: usize,
    /// Objects already there, left alone. `moved == 0` records no undo
    /// entry.
    pub unchanged: usize,
    /// The `/Properties` name the content names the layer by; `None` when
    /// taking objects off every layer.
    pub property_name: Option<String>,
    /// Whether that name was newly added to the page's resources.
    pub binding_added: bool,
    /// Operator-facing notes on how the edit was expressed (a content
    /// stream shared with another page was copied first).
    pub disclosures: Vec<String>,
}
