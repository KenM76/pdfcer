//! Filling an XFA form field ([`EditSession::fill_xfa_field`]); the
//! rewrite is `pdfcer_xfa::verbs::fill`.

use super::EditError;
#[cfg(doc)]
use super::EditSession;
use super::FormsMut;
#[cfg(doc)]
use pdfcer_xfa::XfaFillError;
use pdfcer_xfa::{MergeOptions, XfaFieldRef, XfaFillOutcome};

impl FormsMut<'_> {
    /// Write `value` into the XFA field (or exclusion group) at template
    /// `path` (child indices from the `template` element, as
    /// [`pdfcer_xfa::LayoutItem::path`]). One undo entry; committed at Save.
    ///
    /// The value goes into the data node the field is bound to under `opts`
    /// (XFA 3.3 Ch.9 p.343), so it reads back through
    /// [`pdfcer_xfa::merge_data`] and any other container sharing that node
    /// ([`XfaFillOutcome::shared_with`]) shows it too. Only the `datasets`
    /// text of that node changes; every other byte of the XDP is kept. The
    /// rewritten packet stream is FlateDecode when it had any filter, and
    /// unfiltered otherwise. `value` is XML-escaped; it is written as given,
    /// with no picture-clause formatting.
    ///
    /// A field bound to nothing gets a data node created, unless
    /// [`MergeOptions::data_creation`] is
    /// [`pdfcer_xfa::DataCreation::Refuse`]: a value named as the field,
    /// appended last to the data group of its nearest bound ancestor, with
    /// a data group inserted for each unmatched ancestor subform (XFA 3.3
    /// re-normalization, pp.209-210). A `global` field's value goes under
    /// the record and every copy shares it (gap G-B12). With no data at all
    /// the record group, `xfa:data` and if needed the `datasets` packet are
    /// created. A field bound by an explicit data reference that names no
    /// data gets the node the reference names, with any missing ancestor
    /// groups (XFA 3.3 p.199). [`XfaFillOutcome::created`] names what was
    /// created, for the caller to disclose.
    ///
    /// A `multiSelect` choice list ([`pdfcer_xfa::ChoiceOpen::MultiSelect`])
    /// takes its selections' save values one per line, joined by `'\n'`;
    /// the form preview and the fillable `/V` read the value the same way.
    ///
    /// # Errors
    ///
    /// [`EditError::XfaFill`] with:
    /// - [`XfaFillError::NoXfa`]: no XFA form;
    /// - [`XfaFillError::Unbound`]: nothing at `path` took a data value and
    ///   none could be created;
    /// - [`XfaFillError::DataRefAbsent`]: the field's data reference names
    ///   no data and does not say where to create it;
    /// - [`XfaFillError::NoDatasetsPacket`]: a node must be created and the
    ///   `/XFA` packet array has no `datasets` stream;
    /// - [`XfaFillError::Utf16`]: the XDP is UTF-16;
    /// - [`XfaFillError::SplitAcrossStreams`] or
    ///   [`XfaFillError::DirectStream`]: the value's packet stream cannot be
    ///   rewritten on its own;
    /// - [`XfaFillError::Xfa`]: the XDP does not read;
    /// - [`XfaFillError::PageInstanceRequired`]: the field keeps a value
    ///   per page; use [`Self::fill_xfa_field_at`].
    pub fn fill_xfa_field(
        &mut self,
        path: &[usize],
        value: &str,
        opts: &MergeOptions,
    ) -> Result<XfaFillOutcome, EditError> {
        self.fill_xfa_field_at(&XfaFieldRef::new(path.to_vec()), value, opts)
    }

    /// [`Self::fill_xfa_field`] for the container `field` names, which may
    /// be one page instance of a page-background field (decision 229).
    ///
    /// Under [`pdfcer_xfa::PageBackgroundData::PerPage`] a named field in a
    /// named `pageArea` that is neither `global` nor a data reference keeps
    /// instance `n`'s value at `<record>/<pageArea>[n]/<named
    /// subforms…>/<field>` (gaps G-PB1, G-PB3). Missing groups are created,
    /// appended last to the record, with an empty `<pageArea/>` group for
    /// each earlier instance that has none; [`XfaFillOutcome::created`]
    /// names them. A `global` or data-reference field on the page
    /// background accepts a page instance and shares one value.
    ///
    /// # Errors
    ///
    /// As [`Self::fill_xfa_field`], plus:
    /// - [`XfaFillError::PageInstanceRequired`]: no instance named for a
    ///   per-page field;
    /// - [`XfaFillError::NotPageBackground`]: an instance named for a field
    ///   outside every `pageArea`;
    /// - [`XfaFillError::PageDataCollision`]: a container outside the page
    ///   set has the `pageArea`'s name;
    /// - [`XfaFillError::Unbound`]: the field is a page-background field
    ///   under [`pdfcer_xfa::PageBackgroundData::Unbound`], or its
    ///   `pageArea` or a name on the way is not an XML name.
    pub fn fill_xfa_field_at(
        &mut self,
        field: &XfaFieldRef,
        value: &str,
        opts: &MergeOptions,
    ) -> Result<XfaFillOutcome, EditError> {
        Ok(pdfcer_xfa::verbs::fill::fill_xfa_field_at(
            &mut *self.session,
            field,
            value,
            opts,
        )?)
    }
}
