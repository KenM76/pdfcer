//! The pure half of grouping page objects into a form XObject and ungrouping
//! it: outcomes, the resource merge, form shapes, and the fit test.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::group::{MARKER_KEY, form_box, is_group_dict, marker, marker_date, paint_outset};
use crate::rename::ResourceUse;
use crate::{
    Bounds, FormLeaf, GroupError, ImageSource, Matrix, PageObjects, Point, VectorEditError,
    VectorObject,
};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};

/// The `/XObject` resource-name prefix a group is bound under.
pub const GROUP_PREFIX: &str = "pdfcerG";
/// The resource-name prefix an ungrouped form's clashing resource takes.
const RENAME_PREFIX: &str = "pdfcerU";

/// What `group_objects` made.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct GroupOutcome {
    /// The group's index in the page's next `page_objects`.
    pub index: usize,
    /// The new form XObject.
    pub form: ObjId,
    /// How many objects went into it.
    pub members: usize,
}

/// What `ungroup_form` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UngroupOutcome {
    /// The indices, in the page's next `page_objects`, of the objects that
    /// replaced the form.
    pub indices: Range<usize>,
    /// The form that was inlined. It is not deleted: another `Do`, on this
    /// page or another, may still paint it.
    pub form: ObjId,
    /// Whether the form's `/BBox` was kept as a clip around the objects.
    /// `false` only for a group pdfcer made whose contents lie inside it.
    pub clipped: bool,
    /// How many of the form's resources were bound on the page under a new
    /// name because the page already used theirs for something else.
    pub renamed: usize,
}

/// A form's resources merged into a page's as its content is inlined.
pub struct Merge<'a, G: ObjectGraph + ?Sized> {
    pub graph: &'a G,
    pub own: Option<Dict>,
    /// The resources of the stream the content is inlined into.
    pub page: &'a Dict,
    /// `(category, name)` to the value to bind on the page.
    pub bind: BTreeMap<(&'static [u8], Vec<u8>), Object>,
    /// `(category, the form's name)` to the name the page binds it under.
    pub renamed: BTreeMap<(&'static [u8], Vec<u8>), Vec<u8>>,
}

impl<G: ObjectGraph + ?Sized> Merge<'_, G> {
    fn entry(&self, resources: &Dict, category: &[u8], name: &[u8]) -> Option<Object> {
        self.graph
            .resolve(resources.get(category)?)
            .as_dict()?
            .get(name)
            .cloned()
    }

    /// The new name for a use, if the page's own would mean something else.
    pub fn rename(&mut self, u: &ResourceUse<'_>) -> Option<Vec<u8>> {
        let value = self.entry(self.own.as_ref()?, u.category, u.name)?;
        let key = (u.category, u.name.to_vec());
        if let Some(new) = self.renamed.get(&key) {
            return Some(new.clone());
        }
        let bound = self
            .bind
            .get(&key)
            .cloned()
            .or_else(|| self.entry(self.page, u.category, u.name));
        match bound {
            Some(existing) if existing == value => None,
            None => {
                self.bind.insert(key, value);
                None
            }
            Some(_) => {
                let new = (1u32..)
                    .map(|n| format!("{RENAME_PREFIX}{n}").into_bytes())
                    .find(|c| {
                        self.entry(self.page, u.category, c).is_none()
                            && !self.bind.contains_key(&(u.category, c.clone()))
                    })?;
                self.bind.insert((u.category, new.clone()), value);
                self.renamed.insert(key, new.clone());
                Some(new)
            }
        }
    }
}

/// What ungrouping needs of a form's dictionary, or why it cannot be
/// inlined.
pub fn form_shape<G: ObjectGraph + ?Sized>(
    graph: &G,
    form: ObjId,
) -> Result<FormShape, GroupError> {
    let unportable = |reason| GroupError::Unportable { reason };
    let Some(Object::Stream(stream)) = graph.value(form) else {
        return Err(unportable("it is not a stream"));
    };
    let dict = &stream.dict;
    if dict.get(b"Group").is_some() {
        return Err(GroupError::TransparencyGroup);
    }
    if dict.get(b"OC").is_some() {
        return Err(GroupError::OptionalContent);
    }
    if dict.get(b"Ref").is_some() {
        return Err(unportable("it is a reference XObject"));
    }
    let numbers = |key: &[u8]| -> Option<Vec<f64>> {
        graph
            .resolve(dict.get(key)?)
            .as_array()?
            .iter()
            .map(|o| graph.resolve(o).as_number())
            .collect()
    };
    let bbox: [f64; 4] = numbers(b"BBox")
        .and_then(|v| v.try_into().ok())
        .ok_or(unportable("it has no /BBox"))?;
    let matrix: [f64; 6] = numbers(b"Matrix")
        .and_then(|v| v.try_into().ok())
        .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    Ok(FormShape {
        bbox: [
            bbox[0].min(bbox[2]),
            bbox[1].min(bbox[3]),
            bbox[0].max(bbox[2]),
            bbox[1].max(bbox[3]),
        ],
        matrix,
        resources: dict
            .get(b"Resources")
            .and_then(|o| graph.resolve(o).as_dict().cloned()),
        group: is_group_dict(graph, dict),
    })
}

/// The dictionary of a new group form: its box, resources and the
/// `/PieceInfo` marker.
pub fn group_form_dict(bbox: [f64; 4], resources: Dict) -> Dict {
    let mut dict = Dict::new();
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
    dict.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Form")));
    dict.insert(
        Name::from(b"BBox"),
        Object::Array(bbox.iter().map(|v| Object::Real(*v)).collect()),
    );
    dict.insert(Name::from(b"Resources"), Object::Dict(resources));
    let mut piece = Dict::new();
    piece.insert(Name(MARKER_KEY.to_vec()), Object::Dict(marker()));
    dict.insert(Name::from(b"PieceInfo"), Object::Dict(piece));
    dict.insert(
        Name::from(b"LastModified"),
        Object::String(marker_date().to_vec()),
    );
    dict
}

pub struct FormShape {
    pub bbox: [f64; 4],
    pub matrix: [f64; 6],
    pub resources: Option<Dict>,
    /// Whether pdfcer made it as a group.
    pub group: bool,
}

/// The form drawn at `object_index`: its object, the matrix in force at
/// its `Do`, and the `Do`'s bytes.
pub fn form_at(
    model: &PageObjects,
    object_index: usize,
) -> Result<(ObjId, Matrix, pdfcer_model::span::ByteSpan), GroupError> {
    let not_a_form = GroupError::NotAForm {
        index: object_index,
    };
    match model.objects.get(object_index) {
        Some(VectorObject::Image(i)) if i.source == ImageSource::Form => {
            Ok((i.xobject.ok_or(not_a_form)?, i.ctm, i.bytes))
        }
        Some(_) => Err(not_a_form),
        None => Err(GroupError::Edit(VectorEditError::ObjectOutOfRange {
            index: object_index,
            count: model.objects.len(),
        })),
    }
}

/// Whether everything the form at `object_index` paints lies inside its
/// `bbox`, `placed` being its form-to-page matrix.
pub fn fits(model: &PageObjects, object_index: usize, placed: Matrix, bbox: [f64; 4]) -> bool {
    leaves_fit(
        model
            .leaves
            .iter()
            .filter(|l| l.paint_order == object_index),
        placed,
        bbox,
    )
}

/// Whether there is at least one leaf and every one paints inside `bbox`,
/// `placed` being the form-to-page matrix of the form they are in.
pub fn leaves_fit<'a>(
    leaves: impl Iterator<Item = &'a FormLeaf>,
    placed: Matrix,
    bbox: [f64; 4],
) -> bool {
    let Some(to_form) = placed.inverse() else {
        return false;
    };
    let limit = Bounds {
        min: Point::new(bbox[0], bbox[1]),
        max: Point::new(bbox[2], bbox[3]),
    }
    .inflate(1e-3);
    let seen: BTreeSet<bool> = leaves
        .map(|l| {
            let reach = l.object.page_bbox().inflate(paint_outset(&l.object));
            form_box(reach, to_form).is_some_and(|b| {
                b[0] >= limit.min.x
                    && b[1] >= limit.min.y
                    && b[2] <= limit.max.x
                    && b[3] <= limit.max.y
            })
        })
        .collect();
    seen.len() == 1 && seen.contains(&true)
}

/// Said when a binding went into a resource dictionary held as its own
/// object, which another form or page may also use.
pub const SHARED_RESOURCES_NOTE: &str = "the form's resources are held in an object of their own, \
     which other content may share; the new entry is visible there too and is unused by it";

/// What `group_objects_in_form` made.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormGroupOutcome {
    /// The new group's form XObject.
    pub group: ObjId,
    /// The form the group was made inside.
    pub container: ObjId,
    /// How many objects went into the group.
    pub members: usize,
    /// How many times the container is painted in the document: the number
    /// of places this one edit changed.
    pub invocations: usize,
    /// Across how many pages those fall.
    pub pages: usize,
    /// What pdfcer did that the page does not show.
    pub disclosures: Vec<String>,
}

/// What `ungroup_form_in_form` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormUngroupOutcome {
    /// The form that was inlined. It is not deleted.
    pub form: ObjId,
    /// The form its content went into; `None` when it went into the page.
    pub container: Option<ObjId>,
    /// Whether the form's `/BBox` was kept as a clip around the objects
    /// ([`UngroupOutcome::clipped`]).
    pub clipped: bool,
    /// How many of the form's resources were bound under a new name because
    /// the container already used theirs for something else.
    pub renamed: usize,
    /// How many times the container is painted in the document (`1` for
    /// the page).
    pub invocations: usize,
    /// Across how many pages those fall.
    pub pages: usize,
    /// What pdfcer did that the page does not show.
    pub disclosures: Vec<String>,
}

/// A form XObject's `/BBox` as bounds; `None` when it is missing or not
/// four numbers.
pub fn form_bbox<G: ObjectGraph + ?Sized>(graph: &G, form_dict: &Dict) -> Option<Bounds> {
    let numbers: Option<Vec<f64>> = graph
        .resolve(form_dict.get(b"BBox")?)
        .as_array()?
        .iter()
        .map(|o| graph.resolve(o).as_number())
        .collect();
    let b: [f64; 4] = numbers?.try_into().ok()?;
    Some(
        Bounds::EMPTY
            .union_point(Point::new(b[0], b[1]))
            .union_point(Point::new(b[2], b[3])),
    )
}

/// The disclosure to attach when the resources were shared.
pub fn shared_note(shared: bool) -> Vec<String> {
    if shared {
        vec![SHARED_RESOURCES_NOTE.to_owned()]
    } else {
        Vec::new()
    }
}

impl GroupOutcome {
    /// Built only by the grouping verb; the struct is `#[non_exhaustive]`.
    #[doc(hidden)] // workspace-internal: pdfcer-core's grouping verbs
    #[must_use]
    pub const fn new(index: usize, form: ObjId, members: usize) -> Self {
        Self {
            index,
            form,
            members,
        }
    }
}

impl UngroupOutcome {
    /// Built only by the ungrouping verb; the struct is `#[non_exhaustive]`.
    #[doc(hidden)] // workspace-internal: pdfcer-core's grouping verbs
    #[must_use]
    pub const fn new(indices: Range<usize>, form: ObjId, clipped: bool, renamed: usize) -> Self {
        Self {
            indices,
            form,
            clipped,
            renamed,
        }
    }
}

impl FormGroupOutcome {
    /// Built only by the form-group verbs; the struct is `#[non_exhaustive]`.
    #[doc(hidden)] // workspace-internal: pdfcer-core's grouping verbs
    #[must_use]
    pub const fn new(
        group: ObjId,
        container: ObjId,
        members: usize,
        invocations: usize,
        pages: usize,
        disclosures: Vec<String>,
    ) -> Self {
        Self {
            group,
            container,
            members,
            invocations,
            pages,
            disclosures,
        }
    }
}

impl FormUngroupOutcome {
    /// Built only by the form-group verbs; the struct is `#[non_exhaustive]`.
    #[doc(hidden)] // workspace-internal: pdfcer-core's grouping verbs
    #[must_use]
    pub const fn new(
        form: ObjId,
        container: Option<ObjId>,
        (clipped, renamed): (bool, usize),
        (invocations, pages): (usize, usize),
        disclosures: Vec<String>,
    ) -> Self {
        Self {
            form,
            container,
            clipped,
            renamed,
            invocations,
            pages,
            disclosures,
        }
    }
}
