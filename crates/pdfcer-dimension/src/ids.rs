//! Id allocation for [`DimensionModel`], the high-water marks the record
//! stores, and the `/Private` keys this build does not own.
//!
//! An id is never given out twice in a document's life: a deleted record's id
//! stays retired across a save and reload (`/NextGroup`, `/NextDim`), and an
//! exhausted counter refuses instead of wrapping onto a live id.

use pdfcer_model::object::{Dict, Name, Object};

use crate::group::{
    DEFAULT_GROUP_ID, DimensionId, DimensionKind, DimensionModel, DimensionRecord, Group, GroupId,
};
use crate::units::{NumberFormat, Unit};

/// A [`DimensionModel`] edit refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModelError {
    /// Every group id up to `u32::MAX` has been given out in this document.
    #[error("no ce dimension group can be added: every group id has been used")]
    GroupIdsExhausted,
    /// Every ce dimension id up to `u32::MAX` has been given out in this
    /// document.
    #[error("no ce dimension can be added: every ce dimension id has been used")]
    DimensionIdsExhausted,
}

/// The `/Private` keys [`crate::sidecar`] writes; every other key is kept as
/// read.
pub(crate) const OWNED_KEYS: [&[u8]; 5] = [
    b"Version",
    b"Groups",
    b"Dimensions",
    NEXT_GROUP_KEY,
    NEXT_DIM_KEY,
];
const NEXT_GROUP_KEY: &[u8] = b"NextGroup";
const NEXT_DIM_KEY: &[u8] = b"NextDim";

impl DimensionModel {
    /// Create a new named group with `unit`'s default format, returning its
    /// fresh id. The group starts scale-never-set (ui-spec §4.3) and visible.
    ///
    /// # Errors
    ///
    /// [`ModelError::GroupIdsExhausted`] when no unused id is left; the model
    /// is unchanged.
    pub fn add_group(
        &mut self,
        name: impl Into<String>,
        unit: Unit,
    ) -> Result<GroupId, ModelError> {
        let id = GroupId(self.next_group);
        self.next_group = self
            .next_group
            .checked_add(1)
            .ok_or(ModelError::GroupIdsExhausted)?;
        self.groups.push(Group::new(id, name, unit));
        Ok(id)
    }

    /// [`Self::add_group`] with an explicit number format (its unit is the
    /// group's unit).
    ///
    /// # Errors
    ///
    /// As [`Self::add_group`].
    pub fn add_group_with_format(
        &mut self,
        name: impl Into<String>,
        format: NumberFormat,
    ) -> Result<GroupId, ModelError> {
        let id = self.add_group(name, format.unit)?;
        if let Some(g) = self.group_mut(id) {
            g.format = format;
        }
        Ok(id)
    }

    /// Insert a group with a caller-supplied id (the sidecar reader and the
    /// merge seed). Keeps the next new id above it; does nothing if the id
    /// already exists.
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
    pub fn insert_group(&mut self, group: Group) {
        if self.groups.iter().any(|g| g.id == group.id) {
            return;
        }
        // `u32::MAX` leaves the counter at MAX, so `add_group` refuses.
        self.reserve_group_ids(group.id.0.saturating_add(1));
        self.groups.push(group);
    }

    /// Add a dimension to `group` (falling back to the default group if the id
    /// is unknown), returning its fresh id. Wiring handles start `None`.
    ///
    /// # Errors
    ///
    /// [`ModelError::DimensionIdsExhausted`] when no unused id is left; the
    /// model is unchanged.
    pub fn add_dimension(
        &mut self,
        group: GroupId,
        kind: DimensionKind,
    ) -> Result<DimensionId, ModelError> {
        let group = if self.group(group).is_some() {
            group
        } else {
            DEFAULT_GROUP_ID
        };
        let id = DimensionId(self.next_dim);
        self.next_dim = self
            .next_dim
            .checked_add(1)
            .ok_or(ModelError::DimensionIdsExhausted)?;
        self.dimensions.push(DimensionRecord {
            id,
            group,
            kind,
            annot: None,
            ap: None,
            // A new ce dimension overrides nothing and prints its measurement
            // (decision 097): its appearance is its group's.
            style: crate::style::StyleOverrides::default(),
            label_override: None,
            anchors: Vec::new(),
        });
        Ok(id)
    }

    /// Insert a dimension with a caller-supplied record (sidecar reader).
    /// Keeps the next new id above it; does nothing if the id already exists.
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
    pub fn insert_dimension(&mut self, record: DimensionRecord) {
        if self.dimensions.iter().any(|d| d.id == record.id) {
            return;
        }
        self.reserve_dimension_ids(record.id.0.saturating_add(1));
        self.dimensions.push(record);
    }

    /// The id [`Self::add_dimension`] will hand out next.
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
    pub const fn next_dimension_id(&self) -> DimensionId {
        DimensionId(self.next_dim)
    }

    /// Raise the group counter to at least `next` (never lower it), so no id
    /// below `next` -- a loaded group's, or one retired before a save -- is
    /// handed out again.
    pub(crate) fn reserve_group_ids(&mut self, next: u32) {
        self.next_group = self.next_group.max(next);
    }

    /// Raise the ce dimension counter to at least `next` (`/NextDim`); see
    /// [`Self::reserve_group_ids`].
    pub(crate) fn reserve_dimension_ids(&mut self, next: u32) {
        self.next_dim = self.next_dim.max(next);
    }
}

/// Write `/NextGroup` and `/NextDim` when a deleted id would otherwise be
/// given out again after a reload.
pub(crate) fn write_marks(model: &DimensionModel, d: &mut Dict) {
    let live =
        |ids: &mut dyn Iterator<Item = u32>| ids.map(|id| id.saturating_add(1)).max().unwrap_or(0);
    let marks = [
        (
            NEXT_GROUP_KEY,
            model.next_group,
            live(&mut model.groups.iter().map(|g| g.id.0)),
        ),
        (
            NEXT_DIM_KEY,
            model.next_dim,
            live(&mut model.dimensions.iter().map(|r| r.id.0)),
        ),
    ];
    for (key, next, live) in marks {
        if next > live {
            d.insert(Name::from(key), Object::Integer(i64::from(next)));
        }
    }
}

/// Read back what [`write_marks`] saved and keep the unowned keys, after the
/// records are inserted. `skipped` holds the `/Id`s of records the reader
/// could not parse: their ids stay retired too.
pub(crate) fn read_marks(model: &mut DimensionModel, d: &Dict, skipped: Skipped) {
    let stored = |key: &[u8]| {
        d.get(key)
            .and_then(Object::as_int)
            .and_then(|n| u32::try_from(n).ok())
    };
    let past = |ids: &[u32]| ids.iter().map(|id| id.saturating_add(1)).max();
    for next in [stored(NEXT_GROUP_KEY), past(&skipped.groups)]
        .into_iter()
        .flatten()
    {
        model.reserve_group_ids(next);
    }
    for next in [stored(NEXT_DIM_KEY), past(&skipped.dimensions)]
        .into_iter()
        .flatten()
    {
        model.reserve_dimension_ids(next);
    }
    let mut unknown = d.clone();
    for key in OWNED_KEYS {
        unknown.remove(key);
    }
    model.unknown_keys = unknown;
}

/// The `/Id`s of stored records the reader could not parse.
#[derive(Default)]
pub(crate) struct Skipped {
    pub(crate) groups: Vec<u32>,
    pub(crate) dimensions: Vec<u32>,
}

/// A stored record's `/Id`, read without parsing the rest of it.
pub(crate) fn raw_id(obj: &Object) -> Option<u32> {
    obj.as_dict()?
        .get(b"Id")
        .and_then(Object::as_int)
        .and_then(|n| u32::try_from(n).ok())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod tests {
    use super::*;
    use crate::sidecar::{deserialize_model, serialize_model};
    use crate::units::Unit;
    use pdfcer_geom::geometry::Point;
    use pdfcer_vector::lines::AxisConstraint;

    fn linear() -> DimensionKind {
        DimensionKind::Linear {
            a: Point::new(0.0, 0.0),
            b: Point::new(10.0, 0.0),
            constraint: AxisConstraint::Aligned,
            offset: 0.0,
            text_along: 0.0,
            extension_gap: [None; 2],
        }
    }

    fn reopen(model: &DimensionModel) -> DimensionModel {
        deserialize_model(&serialize_model(model)).unwrap()
    }

    fn private(model: &DimensionModel) -> Dict {
        match serialize_model(model) {
            Object::Dict(d) => d,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_deleted_dimension_id_is_not_given_again_after_a_reload() {
        let mut m = DimensionModel::new();
        m.add_dimension(DEFAULT_GROUP_ID, linear()).unwrap();
        let newest = m.add_dimension(DEFAULT_GROUP_ID, linear()).unwrap();
        assert!(m.remove_dimension(newest));
        let mut back = reopen(&m);
        let fresh = back.add_dimension(DEFAULT_GROUP_ID, linear()).unwrap();
        assert!(fresh.0 > newest.0, "{fresh:?} reused {newest:?}");
    }

    #[test]
    fn a_record_holding_the_largest_id_reads_refuses_a_new_id_and_still_edits() {
        let mut m = DimensionModel::new();
        m.insert_group(Group::new(GroupId(u32::MAX), "Max", Unit::Millimeter));
        let mut dim = DimensionModel::new();
        let id = dim.add_dimension(DEFAULT_GROUP_ID, linear()).unwrap();
        let mut record = dim.dimension(id).unwrap().clone();
        record.id = DimensionId(u32::MAX);
        m.insert_dimension(record);
        let stored = private(&m);
        assert!(format!("{stored:?}").contains("4294967295"));

        let mut back = reopen(&m);
        assert_eq!(
            back.add_group("Next", Unit::Inch),
            Err(ModelError::GroupIdsExhausted)
        );
        assert_eq!(
            back.add_dimension(DEFAULT_GROUP_ID, linear()),
            Err(ModelError::DimensionIdsExhausted)
        );
        assert_eq!(back.groups().len(), 2, "a refused add changed the model");
        back.group_mut(GroupId(u32::MAX)).unwrap().name = "Renamed".into();
        let again = reopen(&back);
        assert_eq!(again.group(GroupId(u32::MAX)).unwrap().name, "Renamed");
    }

    #[test]
    fn a_key_this_build_does_not_own_survives_a_rename_and_save() {
        let mut d = private(&DimensionModel::new());
        d.insert(Name::from(b"VendorSetting"), Object::Integer(42));
        let mut m = deserialize_model(&Object::Dict(d)).unwrap();
        m.group_mut(DEFAULT_GROUP_ID).unwrap().name = "Plan".into();
        let saved = private(&m);
        assert_eq!(saved.get(b"VendorSetting"), Some(&Object::Integer(42)));
        assert_eq!(reopen(&m).group(DEFAULT_GROUP_ID).unwrap().name, "Plan");
    }

    #[test]
    fn an_unreadable_record_keeps_its_id_retired() {
        let mut m = DimensionModel::new();
        let id = m.add_dimension(DEFAULT_GROUP_ID, linear()).unwrap();
        let mut d = private(&m);
        let mut broken = Dict::new();
        broken.insert(Name::from(b"Id"), Object::Integer(i64::from(id.0) + 5));
        let mut dims = d.get(b"Dimensions").unwrap().as_array().unwrap().to_vec();
        dims.push(Object::Dict(broken));
        d.insert(Name::from(b"Dimensions"), Object::Array(dims));
        let mut back = deserialize_model(&Object::Dict(d)).unwrap();
        assert_eq!(back.dimensions().len(), 1);
        let fresh = back.add_dimension(DEFAULT_GROUP_ID, linear()).unwrap();
        assert!(fresh.0 > id.0 + 5, "{fresh:?}");
    }
}
