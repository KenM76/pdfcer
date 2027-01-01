//! The production [`XObjectResolver`]: `Do` classification and `/OC`
//! lookups against a [`DocumentView`].

use super::*;
use pdfcer_model::optional_content::is_ocmd;

impl DocumentXObjects<'_> {
    /// The current `/Properties` entry for `key` as written (§14.6.2).
    fn property(&self, key: &[u8]) -> Option<&Object> {
        self.resources
            .get(b"Properties")
            .map(|o| self.view.resolve(o))
            .and_then(Object::as_dict)?
            .get(key)
    }

    /// The `/OC` entry, as written, of the XObject named `name`.
    fn xobject_oc_value(&self, name: &[u8]) -> Option<&Object> {
        let xobjects = self
            .resources
            .get(b"XObject")
            .map(|o| self.view.resolve(o))
            .and_then(Object::as_dict)?;
        let Object::Stream(stream) = self.view.resolve(xobjects.get(name)?) else {
            return None;
        };
        stream.dict.get(b"OC")
    }

    /// `value` when it is a membership dictionary written in place. A group
    /// written in place is not returned: §8.11.2.1 requires a group to be
    /// indirect, and the renderer treats any other direct value as visible.
    fn in_place(&self, value: &Object) -> Option<Dict> {
        match value {
            Object::Dict(d) if is_ocmd(self.view, d) => Some(d.clone()),
            _ => None,
        }
    }
}

impl XObjectResolver for DocumentXObjects<'_> {
    fn oc_group(&self, key: &[u8]) -> Option<ObjId> {
        self.property(key)?.as_reference()
    }

    fn oc_in_place(&self, key: &[u8]) -> Option<Dict> {
        self.in_place(self.property(key)?)
    }

    fn xobject_oc(&self, name: &[u8]) -> Option<ObjId> {
        self.xobject_oc_value(name)?.as_reference()
    }

    fn xobject_oc_in_place(&self, name: &[u8]) -> Option<Dict> {
        self.in_place(self.xobject_oc_value(name)?)
    }

    fn classify(&self, name: &[u8]) -> Option<XObjectShape> {
        let entry = self
            .resources
            .get(b"XObject")
            .map(|o| self.view.resolve(o))
            .and_then(Object::as_dict)?
            .get(name)?;
        // Captured BEFORE the resolve, because resolving is exactly what
        // discards it: one line later `entry` has become the stream it names.
        let object = entry.as_reference();
        let Object::Stream(stream) = self.view.resolve(entry) else {
            return None;
        };
        let subtype = stream
            .dict
            .get(b"Subtype")
            .map(|o| self.view.resolve(o))
            .and_then(Object::as_name)
            .map(|n| n.as_bytes());
        match subtype {
            Some(b"Image") => Some(XObjectShape::Image {
                pixel_size: dict_pixel_size(self.view, &stream.dict),
                object,
            }),
            Some(b"Form") => Some(XObjectShape::Form {
                bbox: dict_rect(self.view, &stream.dict, b"BBox").unwrap_or(Bounds::EMPTY),
                matrix: dict_matrix(self.view, &stream.dict).unwrap_or(Matrix::IDENTITY),
                object,
            }),
            // Structural inference for a malformed missing /Subtype, matching
            // the renderer's Width+Height ⇒ image, BBox ⇒ form heuristic.
            _ => {
                if stream.dict.contains_key(b"Width") && stream.dict.contains_key(b"Height") {
                    Some(XObjectShape::Image {
                        pixel_size: dict_pixel_size(self.view, &stream.dict),
                        object,
                    })
                } else if stream.dict.contains_key(b"BBox") {
                    Some(XObjectShape::Form {
                        bbox: dict_rect(self.view, &stream.dict, b"BBox").unwrap_or(Bounds::EMPTY),
                        matrix: dict_matrix(self.view, &stream.dict).unwrap_or(Matrix::IDENTITY),
                        object,
                    })
                } else {
                    None
                }
            }
        }
    }
}
