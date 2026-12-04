//! Filling an XFA form field ([`EditSession::fill_xfa_field`]).

use super::{Command, CommandKind, EditError, EditSession, ObjectWrite};
use super::FormsMut;
use crate::graph::ObjectGraph;
use crate::object::{Dict, Name, ObjId, Object, Stream};
use crate::xfa::{
    MergeOptions, XdpDocument, XfaFieldRef, XfaFillError, XfaFillOutcome, merge_data, parse_xdp,
    plan_fill, read_template, read_xdp_sources,
};

/// The UTF-8 byte-order mark a rewritten first packet stream keeps.
const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// A planned fill: the packet stream to rewrite, its new decoded bytes, and
/// what the outcome reports.
pub(super) struct Rewrite {
    pub(super) id: ObjId,
    pub(super) dict: Dict,
    pub(super) bytes: Vec<u8>,
    pub(super) outcome: XfaFillOutcome,
}

impl EditSession {
    /// The `datasets` rewrite that puts `value` in the node bound to
    /// `field`, planned without committing; shared by `fill_xfa_field_at`
    /// and the AcroForm fills that keep a static-XFA hybrid in step.
    pub(super) fn plan_xfa_rewrite(
        &self,
        field: &XfaFieldRef,
        value: &str,
        opts: &MergeOptions,
    ) -> Result<Rewrite, XfaFillError> {
        let view = self.view();
        let (xdp, sources) = read_xdp_sources(&view)?.ok_or(XfaFillError::NoXfa)?;
        if sources.is_empty() {
            return Err(XfaFillError::Utf16);
        }
        let template = read_template(&xdp)?.ok_or(XfaFillError::NoXfa)?;
        let plan = plan_fill(&xdp, &template, field, value, opts)?;
        if plan.new_packet && sources.len() > 1 {
            return Err(XfaFillError::NoDatasetsPacket);
        }
        let edit = &plan.edit;
        let source = sources
            .iter()
            .find(|s| s.text.start <= edit.range.start && edit.range.end <= s.text.end)
            .ok_or(XfaFillError::SplitAcrossStreams)?;
        let id = source.id.ok_or(XfaFillError::DirectStream)?;
        let reference = Object::Reference(id);
        let Object::Stream(stream) = view.resolve(&reference) else {
            return Err(XfaFillError::DirectStream);
        };
        let text = xdp.text();
        let slice = |r: std::ops::Range<usize>| text.get(r).unwrap_or("");
        let mut bytes = Vec::with_capacity(source.text.len() + edit.text.len() + 3);
        if source.bom {
            bytes.extend_from_slice(UTF8_BOM);
        }
        bytes.extend_from_slice(slice(source.text.start..edit.range.start).as_bytes());
        bytes.extend_from_slice(edit.text.as_bytes());
        bytes.extend_from_slice(slice(edit.range.end..source.text.end).as_bytes());
        // The outcome is read back from the edited XDP, which also proves
        // the field now binds to what was written.
        let edited = [
            slice(0..edit.range.start),
            &edit.text,
            slice(edit.range.end..text.len()),
        ];
        let edited = parse_xdp(edited.concat())?;
        let (data, shared_with) = read_back(&edited, field, opts)?;
        let outcome = XfaFillOutcome {
            stream: id,
            data,
            shared_with,
            created: plan.created,
        };
        Ok(Rewrite {
            id,
            dict: stream.dict.clone(),
            bytes,
            outcome,
        })
    }

    /// `dict`'s stream carrying `decoded`, FlateDecode if it had any filter.
    pub(super) fn xfa_packet_stream(&mut self, mut dict: Dict, decoded: &[u8]) -> Stream {
        let filtered = dict.get(b"Filter").is_some();
        for key in [&b"Filter"[..], b"DecodeParms", b"DL"] {
            dict.remove(key);
        }
        let encoded = filtered
            .then(|| super::flate_encode_for_save(decoded))
            .flatten();
        let data = match &encoded {
            Some(e) => {
                dict.insert(
                    Name::from(b"Filter"),
                    Object::Name(Name::from(b"FlateDecode")),
                );
                e.as_slice()
            }
            None => decoded,
        };
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(data.len()).unwrap_or(i64::MAX)),
        );
        Stream {
            dict,
            data_span: self.stage_bytes(data),
        }
    }
}

/// The data node `field` binds to in `edited`, and the other containers
/// sharing it.
fn read_back(
    edited: &XdpDocument,
    field: &XfaFieldRef,
    opts: &MergeOptions,
) -> Result<(Vec<usize>, Vec<Vec<usize>>), XfaFillError> {
    let template = read_template(edited)?.ok_or(XfaFillError::NoXfa)?;
    let merged = merge_data(&template, edited, opts)?;
    let path = field.template.as_slice();
    let per_page = field.page_instance.and_then(|n| {
        merged
            .template
            .page_values()
            .iter()
            .find(|v| v.path == path && v.instance == n)
    });
    let (data, shared_with) = match per_page {
        Some(v) => (v.data.clone(), Vec::new()),
        None => {
            let data = merged
                .bound
                .iter()
                .find(|b| b.path == path)
                .map(|b| b.data.clone())
                .ok_or(XfaFillError::Unbound)?;
            let shared = merged
                .bound
                .iter()
                .filter(|b| b.data == data && b.path != path)
                .map(|b| b.path.clone())
                .collect();
            (data, shared)
        }
    };
    Ok((data, shared_with))
}

impl FormsMut<'_> {
    /// Write `value` into the XFA field (or exclusion group) at template
    /// `path` (child indices from the `template` element, as
    /// [`crate::xfa::LayoutItem::path`]). One undo entry; committed at Save.
    ///
    /// The value goes into the data node the field is bound to under `opts`
    /// (XFA 3.3 Ch.9 p.343), so it reads back through
    /// [`crate::xfa::merge_data`] and any other container sharing that node
    /// ([`XfaFillOutcome::shared_with`]) shows it too. Only the `datasets`
    /// text of that node changes; every other byte of the XDP is kept. The
    /// rewritten packet stream is FlateDecode when it had any filter, and
    /// unfiltered otherwise. `value` is XML-escaped; it is written as given,
    /// with no picture-clause formatting.
    ///
    /// A field bound to nothing gets a data node created, unless
    /// [`MergeOptions::data_creation`] is
    /// [`crate::xfa::DataCreation::Refuse`]: a value named as the field,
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
    /// A `multiSelect` choice list ([`crate::xfa::ChoiceOpen::MultiSelect`])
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
    /// Under [`crate::xfa::PageBackgroundData::PerPage`] a named field in a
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
    ///   under [`crate::xfa::PageBackgroundData::Unbound`], or its
    ///   `pageArea` or a name on the way is not an XML name.
    pub fn fill_xfa_field_at(
        &mut self,
        field: &XfaFieldRef,
        value: &str,
        opts: &MergeOptions,
    ) -> Result<XfaFillOutcome, EditError> {
        let Rewrite {
            id,
            dict,
            bytes,
            outcome,
        } = self.session.plan_xfa_rewrite(field, value, opts)?;
        let after = self.session.xfa_packet_stream(dict, &bytes);
        let objects = vec![ObjectWrite {
            id,
            before: self.session.core.state.get(&id).cloned(),
            after: Some(Object::Stream(after)),
        }];
        self.session.commit(Command {
            kind: CommandKind::FillXfaField,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(outcome)
    }
}
