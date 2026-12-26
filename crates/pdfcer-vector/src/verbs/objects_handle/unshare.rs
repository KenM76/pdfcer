//! Giving one page a private copy of a shared form XObject.

use super::*;
use pdfcer_model::object::ObjId;

/// What `unshare_form` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnshareFormReport {
    /// The form that was shared, and still is by every other invocation site.
    pub original: ObjId,
    /// The private copy this page now names.
    pub copy: ObjId,
    /// How many `/XObject` names on this page were re-pointed.
    ///
    /// Usually 1. Greater than 1 when the page invoked the same form under
    /// several names — all of them move, because the unit of this operation is
    /// the PAGE (see the verb's docs for why splitting them is not offered).
    pub references_moved: usize,
}

impl<H: ObjectsHost> ObjectsMut<'_, H> {
    /// **Give this page its own private copy of a shared form XObject**, so a
    /// later edit to it changes this page and no other.
    ///
    /// # The "option" half of decision 076
    ///
    /// Decision 076 ruled that editing content inside a shared form XObject is
    /// **edit-in-place, disclosed** — a form may legally be invoked from more
    /// than one page and more than once from one page (§8.10.1 names CAD
    /// output as its own illustration), so an edit inside one necessarily
    /// changes every sheet that invokes it. pdfcer cannot prevent that
    /// structurally: there is exactly one stream object to write.
    ///
    /// `R206` says two defensible behaviours ship as **two options** with a chosen
    /// default; this verb is the option.
    ///
    /// # What it does
    ///
    /// Clones the form stream to a new object and re-points **this page's**
    /// reference(s) at the copy. Every other invocation site keeps naming the
    /// original and is left byte-identical.
    ///
    /// Two things are privatised on the way, and skipping either would leak
    /// the change onto pages that did not ask for it:
    ///
    /// 1. **`/Resources`, if inherited** (§7.7.3.4). A page with no
    ///    `/Resources` of its own uses an ancestor's; re-pointing a name there
    ///    would re-point it for every page under that ancestor. The page's
    ///    **effective** resources are written onto the page dict, which is the
    ///    same inheritance-safe recipe [`text_mut().add_text`](crate::edit::EditSession::text_mut) and
    ///    `Self::add_ocr_layer` use.
    /// 2. **The `/XObject` subdictionary, if shared.** It is commonly an
    ///    indirect reference held by several pages. It is written back as a
    ///    **direct** dictionary on this page's own `/Resources`, so the
    ///    re-point lands on a dictionary nobody else reads.
    ///
    /// # Refusals, and why the nested one is not laziness
    ///
    /// - **`EditError::FormNestedInAnotherForm`** — the form is reached only
    ///   from *inside another form*, not from this page's own resources.
    ///   Re-binding there means editing the **parent** form, which may itself
    ///   be shared, so the operation's blast radius would depend on the
    ///   document's nesting structure. Decision 076's own decisive reason:
    ///   *"a default whose semantics silently depend on the document's nesting
    ///   structure is worse than one that always means the same thing."* The
    ///   same argument forbids doing it quietly here.
    /// - **`EditError::FormNotOnPage`** — nothing on this page names it.
    /// - The usual encryption / certification / `/Size`-suppression guards,
    ///   in the same order every structural verb uses.
    ///
    /// All refusals happen **before** anything is allocated or committed.
    ///
    /// # Granularity: one PAGE, not one invocation
    ///
    /// If this page invokes the form under several names, **all of them** are
    /// re-pointed at the one copy. The unit decision 076 speaks of is the
    /// page; splitting two invocations *on the same page* would need a
    /// per-invocation identity the object model does not carry, and would
    /// make "unshare" mean something different depending on how many times
    /// the page happened to draw it.
    ///
    /// # Errors
    ///
    /// `EditError` — see the refusals above, plus
    /// `EditError::ObjectNumbersExhausted`.
    ///
    /// # Returns
    ///
    /// `UnshareFormReport`, naming the copy and how many references moved,
    /// so a shell can say what happened rather than only that it worked.
    pub fn unshare_form(
        &mut self,
        page_index: usize,
        form: ObjId,
    ) -> Result<UnshareFormReport, H::Error> {
        let (copy, references_moved) =
            crate::verbs::unshare::unshare_form(&mut *self.session, page_index, form)?;
        Ok(UnshareFormReport {
            original: form,
            copy,
            references_moved,
        })
    }
}
