//! Keeping a static-XFA hybrid's XFA data in step with an AcroForm fill
//! (ISO 32000-1 §12.7.8; XFA 3.3 Ch.9; pdfcer-gui request G343).

use super::{EditSession, ObjectWrite};
use crate::object::Object;
use crate::xfa::{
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
    /// AcroForm field's name ([`crate::xfa::template_path_for_field`]).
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

pub(super) use pdfcer_forms::verbs::XfaValue;

/// The XFA half of the form-field verbs of `pdfcer-forms`.
impl pdfcer_forms::verbs::FormHost for EditSession {
    type Xfa = XfaSync;

    fn rich_style_precedence(&self) -> crate::richtext::draw::RichStylePrecedence {
        self.rich_style_precedence
    }

    fn plan_xfa_sync(
        &mut self,
        fqn: &str,
        value: XfaValue<'_>,
    ) -> pdfcer_forms::verbs::XfaPlan<XfaSync> {
        let (sync, write) = EditSession::plan_xfa_sync(self, fqn, value);
        let written = matches!(sync, XfaSync::Written(_));
        pdfcer_forms::verbs::XfaPlan {
            sync,
            written,
            write,
        }
    }
}

impl EditSession {
    /// The XFA write matching an AcroForm fill of `fqn` with `value`, planned
    /// against the session before the fill commits, and what to report.
    pub(super) fn plan_xfa_sync(
        &mut self,
        fqn: &str,
        value: XfaValue<'_>,
    ) -> (XfaSync, Option<ObjectWrite>) {
        if form_kind(&self.view()) != XfaFormKind::Static {
            return (XfaSync::NotApplicable, None);
        }
        let path = match self.xfa_field_path(fqn) {
            Ok(Some(path)) => path,
            Ok(None) => return (XfaSync::NoTemplateField, None),
            Err(e) => return (XfaSync::Refused(e), None),
        };
        let text = match self.xfa_text(&path, value) {
            Ok(text) => text,
            Err(sync) => return (sync, None),
        };
        match self.plan_xfa_rewrite(&XfaFieldRef::new(path.clone()), &text, &MergeOptions::new()) {
            Ok(rewrite) => {
                let after = self.xfa_packet_stream(rewrite.dict, &rewrite.bytes);
                let write = ObjectWrite {
                    id: rewrite.id,
                    before: self.core.state.get(&rewrite.id).cloned(),
                    after: Some(Object::Stream(after)),
                };
                (XfaSync::Written(rewrite.outcome), Some(write))
            }
            Err(e) => (XfaSync::Refused(e), None),
        }
    }

    fn xfa_field_path(&self, fqn: &str) -> Result<Option<Vec<usize>>, XfaFillError> {
        let view = self.view();
        let xdp = read_xdp(&view)?.ok_or(XfaFillError::NoXfa)?;
        let template = read_template(&xdp)?.ok_or(XfaFillError::NoXfa)?;
        Ok(template_path_for_field(&template, fqn))
    }

    /// The XFA value for `value` at template `path`.
    fn xfa_text(&self, path: &[usize], value: XfaValue<'_>) -> Result<String, XfaSync> {
        match value {
            XfaValue::Text(text) => Ok(text.to_owned()),
            XfaValue::Withheld => Err(XfaSync::PasswordWithheld),
            XfaValue::Choice(values) => Ok(values.join("\n")),
            XfaValue::Button(state) => self.xfa_button_value(path, state),
        }
    }

    /// A check button takes its on or off value; an exclusion group the on
    /// value equal to the state, or empty for `Off` (XFA 3.3 pp.715, 759).
    fn xfa_button_value(&self, path: &[usize], state: &str) -> Result<String, XfaSync> {
        let view = self.view();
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
}
