//! Colour spaces given by name (§8.6), and default colour spaces
//! (ISO 32000-2 §8.6.5.6): a resource dictionary's
//! `/ColorSpace` entries `DefaultGray`, `DefaultRGB` and `DefaultCMYK`
//! replace the device space they name wherever that device space is
//! selected by name — `cs`/`CS`, the `g`/`rg`/`k` operators, a shading's
//! `/ColorSpace`, an `Indexed` base and a `Separation`/`DeviceN` alternate.
//!
//! Colour values pass through unchanged, with no tint transformation. A
//! default with the wrong component count, one that is `Lab`, `Indexed` or
//! `Pattern` (which the clause bars), or one that does not resolve, is
//! ignored and the device space is used: the clause gives no reader rule
//! for that case.

use std::sync::Arc;

use pdfcer_color::color::CmykIntent;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::view::DocumentView;

use super::{
    ColorDiagnostics, ColorSpace, ColorState, DeviceSpace, MAX_COLOR_SPACE_DEPTH, resolve_object,
};
use crate::gstate::Rgb;

/// Resolve a colour space given as a **name** (the `cs`/`CS` operand form,
/// and the form a nested `base`/`alternateSpace` may take).
///
/// §8.6: "If the colour space is one that can be specified by a name and no
/// additional parameters … the name may be specified directly. Otherwise,
/// it shall be a name defined in the `ColorSpace` subdictionary of the
/// current resource dictionary."
///
/// The inline-image abbreviations (`/G`, `/RGB`, `/CMYK`, `/I` — Table 93)
/// are deliberately **not** accepted: §8.9.7 scopes them to inline images.
/// A content stream using one lands in the resource-lookup path and, if the
/// resource is absent, is counted as unresolved rather than silently
/// guessed at.
pub(super) fn resolve_named(
    doc: &DocumentView<'_>,
    name: &[u8],
    resources: &Dict,
    depth: usize,
    diag: &mut ColorDiagnostics,
) -> Option<Arc<ColorSpace>> {
    if depth > MAX_COLOR_SPACE_DEPTH {
        diag.note("colour space nested past the depth guard");
        return None;
    }
    match name {
        b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK" => device(doc, name, resources, depth, diag),
        b"Pattern" => Some(Arc::new(ColorSpace::Pattern { underlying: None })),
        other => {
            let entry = resources
                .get(b"ColorSpace")
                .map(|o| doc.resolve(o))
                .and_then(Object::as_dict)
                .and_then(|cs| cs.get(other))
                .map(|o| doc.resolve(o))?;
            resolve_object(doc, entry, resources, depth + 1, diag)
        }
    }
}

const DEFAULT_KEYS: [&[u8]; 3] = [b"DefaultGray", b"DefaultRGB", b"DefaultCMYK"];

/// The space a device-space `name` selects under `resources`: its default
/// space when one applies, else the device space itself.
pub(super) fn device(
    doc: &DocumentView<'_>,
    name: &[u8],
    resources: &Dict,
    depth: usize,
    diag: &mut ColorDiagnostics,
) -> Option<Arc<ColorSpace>> {
    let (space, key) = match name {
        b"DeviceGray" => (ColorSpace::DeviceGray, DEFAULT_KEYS[0]),
        b"DeviceRGB" => (ColorSpace::DeviceRgb, DEFAULT_KEYS[1]),
        b"DeviceCMYK" => (ColorSpace::DeviceCmyk, DEFAULT_KEYS[2]),
        _ => return None,
    };
    let remapped = remapped(doc, &space, key, resources, depth, diag);
    Some(remapped.unwrap_or_else(|| Arc::new(space)))
}

/// The usable default for `device`, resolved against `resources` with the
/// three default entries removed, so a default whose alternate names the
/// device space it replaces resolves to the device space, not to itself.
fn remapped(
    doc: &DocumentView<'_>,
    device: &ColorSpace,
    key: &[u8],
    resources: &Dict,
    depth: usize,
    diag: &mut ColorDiagnostics,
) -> Option<Arc<ColorSpace>> {
    let spaces = resources
        .get(b"ColorSpace")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)?;
    let entry = doc.resolve(spaces.get(key)?);
    let mut inner = spaces.clone();
    for k in DEFAULT_KEYS {
        inner.remove(k);
    }
    let mut scoped = resources.clone();
    scoped.insert(Name::from(b"ColorSpace"), Object::Dict(inner));
    let found = resolve_object(doc, entry, &scoped, depth + 1, diag);
    let usable = found.filter(|s| {
        s.components() == device.components()
            && !matches!(
                **s,
                ColorSpace::Lab { .. } | ColorSpace::Indexed { .. } | ColorSpace::Pattern { .. }
            )
    });
    if usable.is_none() {
        diag.note(&format!(
            "/{} unusable as a default colour space; the device space is used",
            String::from_utf8_lossy(key)
        ));
    }
    usable
}

impl ColorState {
    /// `g`/`rg`/`k` (and the stroking forms) under a default colour space
    /// (§8.6.5.6): `colour` is the device space and its components; installs
    /// the default for the space and sets the components in it,
    /// returning the colour to paint. `None` when no default applies, and
    /// the caller sets the device colour as usual.
    pub(crate) fn set_device_remapped(
        &mut self,
        doc: &DocumentView<'_>,
        resources: &Dict,
        (space, comps): (DeviceSpace, &[f32]),
        stroking: bool,
        intent: CmykIntent,
        diag: &mut ColorDiagnostics,
    ) -> Option<Rgb> {
        let name: &[u8] = match space {
            DeviceSpace::Gray => b"DeviceGray",
            DeviceSpace::Rgb => b"DeviceRGB",
            DeviceSpace::Cmyk => b"DeviceCMYK",
        };
        let resolved = self.lookup(doc, resources, name, diag)?;
        if matches!(
            *resolved,
            ColorSpace::DeviceGray | ColorSpace::DeviceRgb | ColorSpace::DeviceCmyk
        ) {
            return None;
        }
        self.select(doc, resources, Some(name), stroking, intent, diag);
        self.set(comps, None, stroking, intent, diag)
    }
}
