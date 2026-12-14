//! Writing a placed model's lit opening view
//! (`ThreeDMut::set_3d_opening_view`).

use pdfcer_model::object::ObjId;
use pdfcer_session::apply::SessionHost;

use super::{ThreeDEditError, set_3d_views};
use crate::{ThreeDLighting, ThreeDOpeningView, ThreeDSpec, opening_lighting, opening_view};

/// Workspace-internal body of `ThreeDMut::set_3d_opening_view`.
///
/// # Errors
///
/// As [`set_3d_views`].
pub fn set_3d_opening_view<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    annot_id: ObjId,
    spec: &ThreeDSpec,
    lighting: Option<ThreeDLighting>,
    converted: bool,
) -> Result<Option<ThreeDOpeningView>, ThreeDEditError> {
    let Some(scheme) = opening_lighting(lighting, converted) else {
        return Ok(None);
    };
    let view = opening_view(spec).with_lighting(scheme);
    let framed = view.camera_to_world.is_some();
    let outcome = set_3d_views(
        host,
        page_index,
        annot_id,
        std::slice::from_ref(&view),
        Some(0),
    )?;
    Ok(Some(ThreeDOpeningView::new(
        scheme,
        lighting.is_none(),
        framed,
        view,
        outcome,
    )))
}
