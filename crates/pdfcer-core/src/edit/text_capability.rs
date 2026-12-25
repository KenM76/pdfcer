//! Caret-time edit capability for a run in the page's content or inside a
//! form XObject the page paints.

use super::EditSession;
use crate::text_edit::edit::{EditPlanTarget, PlanMode, plan_edit_with_records, walk_records};
use crate::text_edit::{EditError, EditOptions, EditRequest, forms};

impl EditSession {
    /// A preview plan of `req` against form `object`'s own content.
    pub(in crate::edit) fn form_preview_plan(
        &self,
        req: &EditRequest,
        object: u32,
    ) -> Result<crate::text_edit::edit::EditPlan, EditError> {
        if crate::encryption_gate::forbids(
            &self.core.base,
            &[pdfcer_model::crypto::PermissionBit::ModifyContents],
        ) {
            return Err(EditError::Encrypted);
        }
        let pages = self.pages()?;
        let page = pages
            .get(req.page_index)
            .ok_or(EditError::PageIndex(req.page_index))?;
        let view = self.view();
        let form = forms::scan_page_forms(&view, page)
            .forms
            .into_iter()
            .find(|f| f.id.num == object)
            .ok_or_else(|| EditError::no_match(req.find.clone()))?;
        let stream = pdfcer_model::content::ContentStream::from_form(&view, form.id)
            .map_err(|_| EditError::no_match(req.find.clone()))?;
        let invocations = forms::invocation_map(&view)
            .remove(&object)
            .unwrap_or_default();
        let target = EditPlanTarget::form(form, invocations);
        let recs = walk_records(&view, &target.resources, &stream);
        let opts = EditOptions::default();
        plan_edit_with_records(
            &view,
            &target,
            &stream,
            &recs,
            req,
            &opts,
            PlanMode::Preview,
        )
    }
}
