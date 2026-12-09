//! Edits to ce dimension groups.

use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;

use super::DimensionEditError as E;
use super::edits::{check_storable, check_style};
use super::model::{check_document, check_sidecar, commit_model, open_model, read_model};
use crate::{
    DEFAULT_GROUP_ID, DecimalMarker, DimStandard, DimensionId, DimensionModel, FractionMode, Group,
    GroupId, GroupStyle, NumberFormat, ScaleState, Unit,
};

/// What becomes of a ce dimension group's members when the group is deleted.
///
/// A ce dimension without a group has no scale, number format or unit, so it
/// cannot be drawn: there is no quiet "leave them ungrouped" choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum GroupDeletion {
    /// Refuse if the group still has members, naming how many
    /// (`EditError::DimensionGroupNotEmpty`). **The default.**
    #[default]
    Refuse,
    /// Move the members to another group first.
    ///
    /// They are re-measured and redrawn at the destination's scale and
    /// format, exactly as [`set_dimension_group`] does.
    Reassign(GroupId),
}

/// Add a group whose values are written in `format`.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::add_dimension_group_with_format`.
pub fn add_dimension_group_with_format<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    format: NumberFormat,
) -> Result<GroupId, E> {
    add_group_set_up(host, name, format, |_| {})
}

/// Add a group already at `scale`.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::add_dimension_group_with_scale`.
pub fn add_dimension_group_with_scale<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    scale: ScaleState,
    format: NumberFormat,
) -> Result<GroupId, E> {
    add_group_set_up(host, name, format, |g| g.scale = scale)
}

/// Add a group with `template`'s scale, format, standard and style.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::add_dimension_group_like`.
pub fn add_dimension_group_like<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    template: GroupId,
) -> Result<GroupId, E> {
    let model = read_model(host.core());
    let like = model.group(template).ok_or(E::no_group(template))?.clone();
    add_group_set_up(host, name, like.format, |g| {
        g.scale = like.scale;
        g.standard = like.standard;
        g.style = like.style;
    })
}

/// Add a group, set it up, and commit both as one command.
fn add_group_set_up<H: SessionHost + ?Sized>(
    host: &mut H,
    name: &str,
    format: NumberFormat,
    set_up: impl FnOnce(&mut Group),
) -> Result<GroupId, E> {
    let mut model = open_model(host.core())?;
    let id = model.add_group_with_format(name, format)?;
    if let Some(group) = model.group_mut(id) {
        set_up(group);
    }
    commit_model(host, &model, &[], CommandKind::AddDimension)?;
    Ok(id)
}

/// Rename a group. Nothing it draws changes.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::rename_dimension_group`.
pub fn rename_dimension_group<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    name: &str,
) -> Result<(), E> {
    let mut model = open_model(host.core())?;
    model.group_mut(group).ok_or(E::no_group(group))?.name = name.to_owned();
    commit_model(host, &model, &[], CommandKind::RenameDimensionGroup)
}

/// Delete a group, treating its members as `policy` says; how many moved.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::delete_dimension_group_with`.
pub fn delete_dimension_group_with<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    policy: GroupDeletion,
) -> Result<usize, E> {
    let core = host.core();
    check_document(core)?;
    check_sidecar(core)?;
    if group == DEFAULT_GROUP_ID {
        return Err(E::DimensionGroupIsDefault { id: group.0 });
    }
    let mut model = read_model(core);
    if model.group(group).is_none() {
        return Err(E::no_group(group));
    }
    let wired = wired_members(&model, group);
    let all: Vec<DimensionId> = model.members(group).map(|d| d.id).collect();
    let members = all.len();

    match policy {
        GroupDeletion::Refuse if members > 0 => {
            return Err(E::DimensionGroupNotEmpty {
                id: group.0,
                members,
            });
        }
        GroupDeletion::Refuse => {}
        GroupDeletion::Reassign(dest) => {
            if dest == group {
                return Err(E::DimensionGroupSelfReassign { id: group.0 });
            }
            if model.group(dest).is_none() {
                return Err(E::no_group(dest));
            }
            for id in all {
                if let Some(d) = model.dimension_mut(id) {
                    d.group = dest;
                }
            }
        }
    }
    model.remove_group(group);
    let kind = CommandKind::DeleteDimensionGroup { members };
    commit_model(host, &model, &wired, kind)?;
    Ok(members)
}

/// Move a ce dimension to another group, redrawn at that group's scale.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_group`.
pub fn set_dimension_group<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    group: GroupId,
) -> Result<(), E> {
    let mut model = open_model(host.core())?;
    if model.group(group).is_none() {
        return Err(E::no_group(group));
    }
    model
        .dimension_mut(dimension)
        .ok_or(E::no_dimension(dimension))?
        .group = group;
    commit_model(host, &model, &[dimension], CommandKind::SetDimensionGroup)
}

/// Set a group's scale and number format; how many members were redrawn.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_group_scale`.
pub fn set_group_scale<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    scale: ScaleState,
    format: NumberFormat,
) -> Result<usize, E> {
    let mut model = open_model(host.core())?;
    check_storable(Some(format.fraction))?;
    if model.group(group).is_none() {
        return Err(E::no_group(group));
    }
    model.set_group_scale(group, scale, format);
    commit_group(host, &model, group, |members| CommandKind::SetGroupScale {
        members,
    })
}

/// Show a group's values in `unit`, the real size unchanged.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_group_unit`.
pub fn set_group_unit<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    unit: Unit,
) -> Result<usize, E> {
    let model = read_model(host.core());
    let g = model.group(group).ok_or(E::no_group(group))?;
    let scale = g.scale.in_unit(g.format.unit, unit);
    let fresh = unit.default_format();
    let fraction = match g.format.fraction {
        kept @ FractionMode::Fraction { .. } if matches!(unit, Unit::Inch | Unit::FeetInches) => {
            kept
        }
        _ => fresh.fraction,
    };
    let format = NumberFormat {
        fraction,
        decimal_marker: g.format.decimal_marker,
        ..fresh
    };
    set_group_scale(host, group, scale, format)
}

/// Show or hide a group's layer; the visibility now in force.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::toggle_dimension_layer`.
pub fn toggle_dimension_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    visible: bool,
) -> Result<bool, E> {
    let mut model = open_model(host.core())?;
    if model.group(group).is_none() {
        return Err(E::no_group(group));
    }
    if group == DEFAULT_GROUP_ID && !visible {
        return Err(E::DimensionGroupNotHideable { id: group.0 });
    }
    let visible = model.set_group_visible(group, visible);
    let kind = CommandKind::ToggleDimensionLayer { visible };
    commit_model(host, &model, &[], kind)?;
    Ok(visible)
}

/// Set a group's drafting standard, and the decimal marker that goes with
/// it; how many members were redrawn.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_group_standard`.
pub fn set_group_standard<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    standard: DimStandard,
) -> Result<usize, E> {
    let mut model = open_model(host.core())?;
    let g = model.group_mut(group).ok_or(E::no_group(group))?;
    g.standard = standard;
    g.format.decimal_marker = match standard {
        DimStandard::Ansi => DecimalMarker::Point,
        DimStandard::Iso => DecimalMarker::Comma,
    };
    commit_group(host, &model, group, |members| {
        CommandKind::SetGroupStandard { members }
    })
}

/// Replace a group's default style; how many members were redrawn.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_group_style`.
pub fn set_group_style<H: SessionHost + ?Sized>(
    host: &mut H,
    group: GroupId,
    style: GroupStyle,
) -> Result<usize, E> {
    let mut model = open_model(host.core())?;
    check_style(style.tolerance, style.opacity, style.line_type_scale)?;
    model.group_mut(group).ok_or(E::no_group(group))?.style = style;
    commit_group(host, &model, group, |members| CommandKind::SetGroupStyle {
        members,
    })
}

/// Commit `model` with every wired member of `group` redrawn; how many.
fn commit_group<H: SessionHost + ?Sized>(
    host: &mut H,
    model: &DimensionModel,
    group: GroupId,
    kind: impl FnOnce(usize) -> CommandKind,
) -> Result<usize, E> {
    let members = wired_members(model, group);
    commit_model(host, model, &members, kind(members.len()))?;
    Ok(members.len())
}

/// The members of `group` that are drawn on a page.
fn wired_members(model: &DimensionModel, group: GroupId) -> Vec<DimensionId> {
    model
        .members(group)
        .filter(|d| d.annot.is_some() && d.ap.is_some())
        .map(|d| d.id)
        .collect()
}
