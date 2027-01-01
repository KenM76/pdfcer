//! A graphics state parameter dictionary with its values resolved.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

/// `ext` with each indirect value replaced by the object it names, so every
/// key of ISO 32000-2 §8.4.5 Table 57 reads one shape: §7.3.10 makes a value
/// and a reference to it equivalent. `/D`'s dash array and phase are
/// resolved one level further (`[[on off] phase]`, either part may be a
/// reference). A stream target keeps its reference, so a `/TR` or `/HT`
/// stream is not copied, and so do the members of a `/Font` array, whose
/// first element is read as the font's identity.
pub(super) fn resolved(doc: &DocumentView<'_>, ext: &Dict) -> Dict {
    let entries = ext.iter().map(|(key, value)| {
        let target = match doc.resolve(value) {
            Object::Stream(_) => value,
            t => t,
        };
        let out = match target {
            Object::Array(parts) if key.as_bytes() == b"D" => Object::Array(
                parts
                    .iter()
                    .map(|p| match doc.resolve(p) {
                        Object::Array(dashes) => {
                            Object::Array(dashes.iter().map(|d| doc.resolve(d).clone()).collect())
                        }
                        other => other.clone(),
                    })
                    .collect(),
            ),
            other => other.clone(),
        };
        (key.clone(), out)
    });
    Dict(entries.collect())
}
