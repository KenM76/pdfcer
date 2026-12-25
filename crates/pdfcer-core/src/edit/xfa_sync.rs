//! Keeping a static-XFA hybrid's XFA data in step with an AcroForm fill
//! (ISO 32000-1 §12.7.8; XFA 3.3 Ch.9; pdfcer-gui request G343).

use super::EditSession;
pub use pdfcer_xfa::XfaSync;

pub(super) use pdfcer_forms::verbs::XfaValue;

/// The XFA half of the form-field verbs of `pdfcer-forms`.
impl pdfcer_forms::verbs::FormHost for EditSession {
    type Xfa = XfaSync;

    fn rich_style_precedence(&self) -> pdfcer_forms::richtext::draw::RichStylePrecedence {
        self.rich_style_precedence
    }

    fn plan_xfa_sync(
        &mut self,
        fqn: &str,
        value: XfaValue<'_>,
    ) -> pdfcer_forms::verbs::XfaPlan<XfaSync> {
        let (sync, write) = pdfcer_xfa::verbs::sync::plan_xfa_sync(&mut self.core, fqn, value);
        let written = matches!(sync, XfaSync::Written(_));
        pdfcer_forms::verbs::XfaPlan {
            sync,
            written,
            write,
        }
    }
}
