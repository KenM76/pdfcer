//! Keeping a static-XFA hybrid's XFA data in step with an AcroForm fill
//! (ISO 32000-1 §12.7.8; XFA 3.3 Ch.9; pdfcer-gui request G343).

use pdfcer_forms::verbs::XfaValue;
use pdfcer_model::object::Object;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::fill::{plan_xfa_rewrite, xfa_packet_stream};
use crate::{
    FieldWidget, MergeOptions, XfaFieldRef, XfaFillError, XfaFillOutcome, XfaFormKind,
    field_widget, form_kind, read_template, read_xdp, template_path_for_field,
};

/// What an AcroForm fill did to the XFA half of the form.
///
/// On a static-XFA hybrid ([`XfaFormKind::Static`]) the file's pages are the
/// document and the XDP travels beside them, so an XFA-aware viewer reads
/// the `datasets` value while a plain one reads `/V`. A fill writes both
/// when it can, in the same undo step, and says here when it could not.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum XfaSync {
    /// No XFA form, or a dynamic one: there is no second copy to keep.
    NotApplicable,
    /// The bound data node now holds the value.
    Written(XfaFillOutcome),
    /// The template has no field or exclusion group whose SOM name is the
    /// AcroForm field's name ([`crate::template_path_for_field`]).
    NoTemplateField,
    /// A password field's value is withheld from `/V`, so it is not written
    /// to the XFA data either.
    PasswordWithheld,
    /// The button state names no on value of the template's check button or
    /// exclusion-group members.
    StateNotMapped {
        /// The AcroForm state that was set.
        state: String,
    },
    /// The XFA write was refused; the AcroForm fill still happened.
    Refused(XfaFillError),
}

/// The XFA write matching an AcroForm fill of `fqn` with `value`, planned
/// against the session before the fill commits, and what to report.
pub fn plan_xfa_sync(
    core: &mut SessionCore,
    fqn: &str,
    value: XfaValue<'_>,
) -> (XfaSync, Option<ObjectWrite>) {
    if form_kind(&core.view()) != XfaFormKind::Static {
        return (XfaSync::NotApplicable, None);
    }
    let path = match xfa_field_path(core, fqn) {
        Ok(Some(path)) => path,
        Ok(None) => return (XfaSync::NoTemplateField, None),
        Err(e) => return (XfaSync::Refused(e), None),
    };
    let text = match xfa_text(core, &path, value) {
        Ok(text) => text,
        Err(sync) => return (sync, None),
    };
    match plan_xfa_rewrite(
        core,
        &XfaFieldRef::new(path.clone()),
        &text,
        &MergeOptions::new(),
    ) {
        Ok(rewrite) => {
            let after = xfa_packet_stream(core, rewrite.dict, &rewrite.bytes);
            let write = ObjectWrite {
                id: rewrite.id,
                before: core.state.get(&rewrite.id).cloned(),
                after: Some(Object::Stream(after)),
            };
            (XfaSync::Written(rewrite.outcome), Some(write))
        }
        Err(e) => (XfaSync::Refused(e), None),
    }
}

fn xfa_field_path(core: &SessionCore, fqn: &str) -> Result<Option<Vec<usize>>, XfaFillError> {
    let view = core.view();
    let xdp = read_xdp(&view)?.ok_or(XfaFillError::NoXfa)?;
    let template = read_template(&xdp)?.ok_or(XfaFillError::NoXfa)?;
    Ok(template_path_for_field(&template, fqn))
}

/// The XFA value for `value` at template `path`.
fn xfa_text(core: &SessionCore, path: &[usize], value: XfaValue<'_>) -> Result<String, XfaSync> {
    match value {
        XfaValue::Text(text) => Ok(text.to_owned()),
        XfaValue::Withheld => Err(XfaSync::PasswordWithheld),
        XfaValue::Choice(values) => Ok(values.join("\n")),
        XfaValue::Button(state) => xfa_button_value(core, path, state),
    }
}

/// A check button takes its on or off value; an exclusion group the on
/// value equal to the state, or empty for `Off` (XFA 3.3 pp.715, 759).
fn xfa_button_value(core: &SessionCore, path: &[usize], state: &str) -> Result<String, XfaSync> {
    let view = core.view();
    let refused = |e: XfaFillError| XfaSync::Refused(e);
    let xdp = read_xdp(&view)
        .map_err(|e| refused(e.into()))?
        .ok_or(XfaSync::Refused(XfaFillError::NoXfa))?;
    let template = read_template(&xdp)
        .map_err(|e| refused(e.into()))?
        .ok_or(XfaSync::Refused(XfaFillError::NoXfa))?;
    let off = state.is_empty() || state == "Off";
    let unmapped = || XfaSync::StateNotMapped {
        state: state.to_owned(),
    };
    let node = template.node_at(path).ok_or_else(unmapped)?;
    if node.tag == "exclGroup" {
        if off {
            return Ok(String::new());
        }
        let member = (0..node.children.len()).any(|i| {
            let mut member = path.to_vec();
            member.push(i);
            matches!(
                field_widget(&template, &member),
                Some(FieldWidget::CheckButton { on, .. }) if on == state
            )
        });
        return member.then(|| state.to_owned()).ok_or_else(unmapped);
    }
    match field_widget(&template, path) {
        Some(FieldWidget::CheckButton {
            on, off: off_value, ..
        }) => Ok(if off { off_value } else { on }),
        _ => Err(unmapped()),
    }
}
