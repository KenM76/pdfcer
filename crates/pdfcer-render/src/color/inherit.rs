//! The colour state a form XObject inherits from the stream that invokes it.
//!
//! §8.10.1: a form's content starts from the graphics state in force at its
//! `Do`, and Table 52 makes the colour space and the colour part of that
//! state. So a form whose own stream never runs `cs` fills in the caller's
//! space, and a form invoked under a pattern colour fills with the pattern.
//!
//! §8.7.3.1 anchors a pattern to the default coordinate space of the stream
//! whose resources NAMED it, so an inherited pattern keeps the caller's
//! resource entry and the caller's base matrix ([`PatternHome`]); the form's
//! own `/Matrix` does not move it.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use pdfcer_model::object::Object;

use super::{ColorSpace, ColorState, Half};
use crate::gstate::Mat64;

/// An inherited pattern colour: the `/Pattern` entry the caller's resources
/// gave for the name, and the caller's default-space-to-device matrix.
#[derive(Debug)]
pub(crate) struct PatternHome {
    pub(crate) entry: Object,
    pub(crate) base: Mat64,
}

/// What a form's rendering depends on in the inherited colour state, for
/// the form memo. Spaces compare by identity: each `Arc` is held, so its
/// address cannot be reused while the key lives.
#[derive(Debug, Clone)]
pub(crate) struct ColorKey {
    spaces: [Option<Arc<ColorSpace>>; 2],
    components: Vec<u32>,
}

impl PartialEq for ColorKey {
    fn eq(&self, other: &Self) -> bool {
        let same = |a: &Option<Arc<ColorSpace>>, b: &Option<Arc<ColorSpace>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same(&self.spaces[0], &other.spaces[0])
            && same(&self.spaces[1], &other.spaces[1])
            && self.components == other.components
    }
}

impl Eq for ColorKey {}

impl Hash for ColorKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for s in &self.spaces {
            s.as_ref().map(Arc::as_ptr).hash(state);
        }
        self.components.hash(state);
    }
}

impl ColorState {
    /// The state a form invoked under `self` starts from: both halves as
    /// they are, an empty `q` stack and an empty name cache (names are
    /// scoped to one stream's resources). A pattern this stream named is
    /// bound here, through `lookup` on THIS stream's resources, to `base`.
    pub(crate) fn for_form(&self, lookup: impl Fn(&[u8]) -> Option<Object>, base: Mat64) -> Self {
        let bind = |h: &Half| {
            let mut h = h.clone();
            if h.home.is_none()
                && let Some(name) = h.pattern.as_deref()
            {
                h.home = lookup(name).map(|entry| Arc::new(PatternHome { entry, base }));
            }
            h
        };
        Self {
            fill: bind(&self.fill),
            stroke: bind(&self.stroke),
            stack: Vec::new(),
            cache: std::collections::HashMap::new(),
        }
    }

    /// Where the current pattern of one half resolves, when it was inherited.
    pub(crate) fn pattern_home(&self, stroking: bool) -> Option<Arc<PatternHome>> {
        let half = if stroking { &self.stroke } else { &self.fill };
        half.home.clone()
    }

    /// The memo key for this state, or `None` when a pattern colour is set
    /// (its binding is made fresh at every `Do`, so it would never match).
    pub(crate) fn memo_key(&self) -> Option<ColorKey> {
        if self.fill.pattern.is_some() || self.stroke.pattern.is_some() {
            return None;
        }
        let bits = |h: &Half| h.components.iter().map(|c| c.to_bits()).collect::<Vec<_>>();
        let mut components = bits(&self.fill);
        components.push(u32::MAX);
        components.extend(bits(&self.stroke));
        Some(ColorKey {
            spaces: [self.fill.space.clone(), self.stroke.space.clone()],
            components,
        })
    }
}
