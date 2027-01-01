//! `/DefaultGray`, `/DefaultRGB` and `/DefaultCMYK` for image colour spaces
//! (ISO 32000-2 §8.6.5.6): a device space an image, an inline image or an
//! `/Indexed` image's base names is remapped through the current resource
//! dictionary's default entry, as painted colour already is.

use pdfcer_color::color::CmykIntent;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::view::DocumentView;

use super::{IccContext, ImageError, Space, resolve_space};

const DEFAULT_KEYS: [&[u8]; 3] = [b"DefaultGray", b"DefaultRGB", b"DefaultCMYK"];

/// [`resolve_space`] with the §8.6.5.6 default applied when `obj` is a
/// device space (or an inline-image abbreviation of one). A default that
/// does not resolve, has the wrong component count, or is `Indexed` is
/// ignored and the device space is used.
pub(crate) fn resolve_image_space(
    doc: &DocumentView<'_>,
    obj: &Object,
    resources: &Dict,
    depth: usize,
    intent: CmykIntent,
    icc: IccContext<'_>,
) -> Result<Space, ImageError> {
    let device = resolve_space(doc, obj, resources, depth, intent, icc)?;
    let Some(key) = default_key(doc, obj) else {
        return Ok(device);
    };
    let Some(spaces) = resources
        .get(b"ColorSpace")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)
    else {
        return Ok(device);
    };
    let Some(entry) = spaces.get(key).map(|o| doc.resolve(o)) else {
        return Ok(device);
    };
    // Resolved without the default entries, so a default whose alternate
    // is the device space it replaces ends at that device space.
    let mut inner = spaces.clone();
    for k in DEFAULT_KEYS {
        inner.remove(k);
    }
    let mut scoped = resources.clone();
    scoped.insert(Name::from(b"ColorSpace"), Object::Dict(inner));
    match resolve_space(doc, entry, &scoped, depth + 1, intent, icc) {
        Ok(space)
            if space.components() == device.components()
                && !matches!(space, Space::Indexed { .. }) =>
        {
            Ok(space)
        }
        _ => Ok(device),
    }
}

/// The default entry that governs `obj`, when `obj` names a device space.
fn default_key(doc: &DocumentView<'_>, obj: &Object) -> Option<&'static [u8]> {
    let name = match obj {
        Object::Name(n) => n.as_bytes(),
        Object::Array(items) if items.len() == 1 => {
            doc.resolve(items.first()?).as_name()?.as_bytes()
        }
        _ => return None,
    };
    match name {
        b"DeviceGray" | b"G" => Some(DEFAULT_KEYS[0]),
        b"DeviceRGB" | b"RGB" => Some(DEFAULT_KEYS[1]),
        b"DeviceCMYK" | b"CMYK" => Some(DEFAULT_KEYS[2]),
        _ => None,
    }
}
