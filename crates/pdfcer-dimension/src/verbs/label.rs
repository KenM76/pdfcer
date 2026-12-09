//! A ce dimension's text override.

use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;

use super::DimensionEditError as E;
use super::model::{check_document, check_sidecar, commit_model, group_of, read_model, style_of};
use crate::caption_symbols::can_draw;
use crate::{DimensionId, author_dimension, author_dimension_with_label};

/// The longest text override a ce dimension takes, in characters.
pub const MAX_DIMENSION_LABEL: usize = 128;

/// What [`set_dimension_label`] did, and the two captions a shell needs to
/// disclose it.
///
/// Both captions come from [`author_dimension_with_label`], so they cannot
/// disagree with what the page draws.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DimensionLabelChange {
    /// The caption this ce dimension would print with no override: its
    /// measurement, with the kind's prefix and the resolved tolerance.
    /// Computed on every call, including one that clears the override.
    pub measured: String,
    /// The caption this ce dimension prints after the call.
    ///
    /// Equal to [`Self::measured`] when no override is in force, and also
    /// when the override is exactly `<DIM>`; use [`Self::applied`] to tell
    /// those apart.
    pub printed: String,
    /// The override in force before the call, or `None` if the ce dimension
    /// was printing its measurement. After a clear this is the only copy left.
    pub previous: Option<String>,
    /// The override in force after the call; `None` when there is none.
    pub applied: Option<String>,
    /// Whether anything was committed: `false` when the requested state
    /// already held, in which case no undo entry was pushed.
    pub changed: bool,
    /// How many characters of [`Self::printed`] the caption could not draw
    /// and printed as `?`. Zero for any override this verb admits; a shell
    /// discloses it when it is not.
    pub undrawable: usize,
}

/// Print `label` in place of a ce dimension's measurement; `None` restores
/// it. Commits nothing when that text is already in force.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_label`.
pub fn set_dimension_label<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    label: Option<&str>,
) -> Result<DimensionLabelChange, E> {
    let core = host.core();
    check_document(core)?;
    check_sidecar(core)?;
    if let Some(text) = label {
        check_label(text)?;
    }
    let mut model = read_model(core);
    let record = model
        .dimension(dimension)
        .ok_or(E::no_dimension(dimension))?;
    if record.kind.is_centre_geometry() {
        return Err(E::CentreGeometryHasNoLabel { id: dimension.0 });
    }
    // Both captions come from the baker, so what is reported is what prints.
    let style = style_of(core, group_of(&model, record)?, record);
    let baked = author_dimension_with_label(&record.kind, style, label);
    let previous = record.label_override.clone();
    let applied = label.map(str::to_owned);
    let change = DimensionLabelChange {
        measured: author_dimension(&record.kind, style).label,
        printed: baked.label,
        changed: previous != applied,
        previous,
        applied,
        undrawable: baked.undrawable,
    };
    // An empty command would be an undo press that does nothing.
    if !change.changed {
        return Ok(change);
    }
    if let Some(d) = model.dimension_mut(dimension) {
        d.label_override.clone_from(&change.applied);
    }
    let kind = CommandKind::SetDimensionLabel {
        overridden: change.applied.is_some(),
    };
    commit_model(host, &model, &[dimension], kind)?;
    Ok(change)
}

/// Refuse an override that is empty, too long, or holds a character the
/// caption cannot draw.
fn check_label(text: &str) -> Result<(), E> {
    if text.trim().is_empty() {
        return Err(E::DimensionLabelEmpty);
    }
    let found = text.chars().count();
    if found > MAX_DIMENSION_LABEL {
        return Err(E::DimensionLabelTooLong {
            found,
            max: MAX_DIMENSION_LABEL,
        });
    }
    let mut offenders: Vec<char> = Vec::new();
    for ch in text.chars().filter(|c| !matches!(c, '\n' | '\r')) {
        if !can_draw(ch) && !offenders.contains(&ch) {
            offenders.push(ch);
        }
    }
    if offenders.is_empty() {
        return Ok(());
    }
    let chars = offenders
        .iter()
        .map(|c| format!("{c:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    Err(E::DimensionLabelUnprintable { chars })
}
