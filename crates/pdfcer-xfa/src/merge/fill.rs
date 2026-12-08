//! Planning an XFA form fill: the XDP text a field's new value replaces.
//!
//! A field's value lives in the Data DOM node it is bound to (XFA 3.3 Ch.9
//! p.343: a value entered in a bound field is copied to its data node), so a
//! fill rewrites that node's text in the `datasets` packet and nothing else.
//! An unbound field gets a node created as re-normalization would
//! (pp.209-210), or where its unresolved data reference says (p.199),
//! unless [`DataCreation::Refuse`].

use std::ops::Range;

use super::super::packets::{XdpDocument, XfaError, parse_xml};
use super::super::template::Template;
use super::data::{DATA_NS, ValueSpan, content_span, node_at, read_data};
use super::{DataCreation, MergeOptions, Merger, Unbound, merge_planned, som};
use pdfcer_model::object::ObjId;

/// Why a value cannot be written into an XFA form.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum XfaFillError {
    /// The document has no `/AcroForm /XFA`, or its XDP has no template.
    #[error("the document has no XFA form")]
    NoXfa,
    /// The XDP could not be read.
    #[error(transparent)]
    Xfa(#[from] XfaError),
    /// No field or exclusion group at the template path took a data value,
    /// and none can be created for it: [`DataCreation::Refuse`], a
    /// container that does not bind by name, or a name that is not an XML
    /// element name.
    #[error("the container at that template path is not bound to a data value")]
    Unbound,
    /// The container binds by an explicit data reference that names no
    /// data value, and the reference does not say where to create one
    /// (XFA 3.3 p.199): it uses `..` or other SOM this cut does not
    /// resolve, a step's index skips siblings, it resolves to a data group,
    /// or a step meets a value where a group is needed.
    #[error("the field's data reference `{reference}` names no data value pdfcer can create")]
    DataRefAbsent {
        /// The `bind ref` text.
        reference: String,
    },
    /// Creating the data node needs a `datasets` packet, and the `/XFA`
    /// array has none to write into.
    #[error("the XFA packet array has no datasets packet to create data in")]
    NoDatasetsPacket,
    /// The XDP is UTF-16, whose text offsets are not stream bytes; pdfcer
    /// rewrites UTF-8 XDP only.
    #[error("the XDP is UTF-16, which pdfcer does not rewrite")]
    Utf16,
    /// The data value's text straddles two `/XFA` packet streams.
    #[error("the bound data value spans two packet streams")]
    SplitAcrossStreams,
    /// The packet stream holding the value is not an indirect object.
    #[error("the packet stream holding the value is not an indirect object")]
    DirectStream,
    /// The container is a page-background field that keeps a value per
    /// page ([`super::PageBackgroundData::PerPage`]): name the page
    /// instance ([`XfaFieldRef::page_instance`]).
    #[error("the field is on the page background and has a value per page: name the page instance")]
    PageInstanceRequired,
    /// A page instance was named for a container outside every `pageArea`.
    #[error("a page instance was named for a field that is not on a page background")]
    NotPageBackground,
    /// A container outside the page set binds by the `pageArea`'s name,
    /// so per-page data would be read as its data.
    #[error("the form has a container named `{name}`, the page area's per-page data name")]
    PageDataCollision {
        /// The `pageArea` name.
        name: String,
    },
}

/// Which XFA container a fill writes: a template path (as
/// [`crate::LayoutItem::path`]) and, for a page-background field that
/// keeps a value per page, which laid instance of its `pageArea`
/// ([`crate::LayoutPage::instance`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct XfaFieldRef {
    /// Child indices from the `template` element.
    pub template: Vec<usize>,
    /// The page instance, from 0; `None` for a field off the page
    /// background. A `global` or data-reference field on the page
    /// background accepts one and shares its value across pages.
    pub page_instance: Option<usize>,
}

impl XfaFieldRef {
    /// The container at template `path`, no page instance.
    #[must_use]
    pub fn new(path: Vec<usize>) -> Self {
        Self {
            template: path,
            page_instance: None,
        }
    }

    /// Set [`Self::page_instance`].
    #[must_use]
    pub fn with_page_instance(mut self, instance: usize) -> Self {
        self.page_instance = Some(instance);
        self
    }
}

/// What `pdfcer_core::edit::EditSession::fill_xfa_field` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct XfaFillOutcome {
    /// The packet stream rewritten.
    pub stream: ObjId,
    /// The data node's path, as in [`super::BoundValue::data`].
    pub data: Vec<usize>,
    /// Other bound containers that share the data node and so show the new
    /// value too (global binding, a shared `dataRef`).
    pub shared_with: Vec<Vec<usize>>,
    /// The data nodes created, outermost first (data groups, then the
    /// value); empty when the field was bound already. An inference to
    /// disclose: the file gains data the operator did not type.
    pub created: Vec<String>,
}

impl XfaFillOutcome {
    /// The outcome of one fill; the struct is `#[non_exhaustive]`, so
    /// pdfcer-core's fill verb builds it here.
    #[doc(hidden)] // workspace-internal: built by pdfcer-core's fill verb
    #[must_use]
    pub fn new(
        stream: ObjId,
        data: Vec<usize>,
        shared_with: Vec<Vec<usize>>,
        created: Vec<String>,
    ) -> Self {
        Self {
            stream,
            data,
            shared_with,
            created,
        }
    }
}

/// One replacement in the XDP text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub text: String,
}

/// The edit that makes the container at template `path` hold `value`.
pub struct FillPlan {
    pub edit: TextEdit,
    /// See [`XfaFillOutcome::created`].
    pub created: Vec<String>,
    /// The edit adds a `datasets` packet.
    pub new_packet: bool,
}

/// Plan writing `value` for the container `field` names.
pub fn plan_fill(
    xdp: &XdpDocument,
    template: &Template,
    field: &XfaFieldRef,
    value: &str,
    opts: &MergeOptions,
) -> Result<FillPlan, XfaFillError> {
    let path = field.template.as_slice();
    if let Some(plan) =
        super::page_bg::plan_page_fill(xdp, template, path, field.page_instance, value, opts)
    {
        return plan;
    }
    let (merged, unbound) = merge_planned(template, xdp, opts)?;
    let doc = parse_xml(xdp.text())?;
    let root = read_data(&doc, opts.data_attributes)?;
    let escaped = escape(value);
    if let Some(b) = merged.bound.iter().find(|b| b.path == path) {
        let node = root
            .as_ref()
            .and_then(|r| node_at(r, &b.data))
            .ok_or(XfaFillError::Unbound)?;
        let edit = match &node.span {
            ValueSpan::Attribute(r) | ValueSpan::Content(r) => TextEdit {
                range: r.clone(),
                text: escaped,
            },
            span => insert(xdp.text(), span, &escaped).ok_or(XfaFillError::Unbound)?,
        };
        let plan = FillPlan {
            edit,
            created: Vec::new(),
            new_packet: false,
        };
        return Ok(plan);
    }
    if opts.data_creation == DataCreation::Refuse {
        return Err(XfaFillError::Unbound);
    }
    let Some(u) = unbound.iter().find(|u| u.path == path) else {
        let by_ref = merged
            .warnings
            .iter()
            .find(|w| w.path == path && !w.by_name);
        return Err(match by_ref {
            Some(w) => XfaFillError::DataRefAbsent {
                reference: w.reference.clone(),
            },
            None => XfaFillError::Unbound,
        });
    };
    let names: Vec<&str> = u
        .groups
        .iter()
        .map(String::as_str)
        .chain([u.name.as_str()])
        .collect();
    if !names.iter().all(|n| is_xml_name(n)) {
        return Err(XfaFillError::Unbound);
    }
    let mut markup = escaped;
    for n in names.iter().rev() {
        markup = format!("<{n}>{markup}</{n}>");
    }
    let created = names.iter().map(|n| (*n).to_owned()).collect();
    create_markup(xdp.text(), &doc, root.as_ref(), &u.scope, markup, created)
}

/// The data root's empty element named `rec`, as Designer writes `<form1/>`.
/// An empty element loads as a data value (XFA 3.3 p.150), so it is not the
/// record; a fill that creates the record fills this element instead of
/// adding a second one of the same name beside it.
pub(super) fn record_placeholder<'a>(
    root: Option<&'a super::data::DataNode>,
    rec: &str,
) -> Option<&'a super::data::DataNode> {
    root?
        .children
        .iter()
        .find(|c| !c.group && c.children.is_empty() && c.name == rec && c.value.trim().is_empty())
}

/// The edit appending `markup` to the data group at `scope`, creating
/// `xfa:data` and the `datasets` packet first when there is no data.
pub(super) fn create_markup(
    text: &str,
    doc: &roxmltree::Document<'_>,
    root: Option<&super::data::DataNode>,
    scope: &[usize],
    mut markup: String,
    created: Vec<String>,
) -> Result<FillPlan, XfaFillError> {
    let mut new_packet = false;
    let body = if let Some(root) = root {
        node_at(root, scope).map(|n| n.body.clone())
    } else {
        let top = doc.root_element();
        let datasets = if top.tag_name().name() == "datasets" {
            Some(top)
        } else {
            top.children()
                .find(|n| n.is_element() && n.tag_name().name() == "datasets")
        };
        match datasets {
            Some(d) => {
                markup = format!("<xfa:data xmlns:xfa=\"{DATA_NS}\">{markup}</xfa:data>");
                Some(content_span(d))
            }
            None if top.tag_name().name() == "xdp" => {
                new_packet = true;
                markup = format!(
                    "<xfa:datasets xmlns:xfa=\"{DATA_NS}\"><xfa:data>{markup}</xfa:data></xfa:datasets>"
                );
                Some(content_span(top))
            }
            None => None,
        }
    };
    let edit = body
        .and_then(|b| insert(text, &b, &markup))
        .ok_or(XfaFillError::Unbound)?;
    Ok(FillPlan {
        edit,
        created,
        new_packet,
    })
}

/// The edit appending `markup` to an element's content: after its last
/// child, or by opening a self-closing element.
pub(super) fn insert(text: &str, body: &ValueSpan, markup: &str) -> Option<TextEdit> {
    match body {
        ValueSpan::Content(r) => Some(TextEdit {
            range: r.end..r.end,
            text: markup.to_owned(),
        }),
        ValueSpan::Empty { element, qname } => {
            let open = text.get(element.clone())?;
            let open = open.strip_suffix("/>").unwrap_or(open).trim_end();
            Some(TextEdit {
                range: element.clone(),
                text: format!("{open}>{markup}</{qname}>"),
            })
        }
        ValueSpan::Attribute(_) | ValueSpan::None => None,
    }
}

/// Whether `name` can be written as an unprefixed XML element name.
pub(super) fn is_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// XML-escape for both element content and a quoted attribute value.
pub(super) fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            _ => out.push(c),
        }
    }
    out
}

impl Merger<'_> {
    /// Record where a fill creates the node an unresolved data reference
    /// names ([`som::creation`]). With no record group yet, a reference
    /// from the scope or `$record` creates the record first.
    pub(super) fn plan_ref_creation(&mut self, path: &[usize], reference: &str, scope: &[usize]) {
        let Ok(r) = som::parse(reference) else {
            return;
        };
        let cx = som::Context {
            root: self.root,
            scope,
            record: self.record,
            bound: &self.bound_nodes,
            search: self.opts.scope_search,
        };
        let Some((at, mut groups, name)) = som::creation(&r, &cx) else {
            return;
        };
        if self.record.is_empty() && at.is_empty() && r.start != som::Start::Data {
            groups.splice(0..0, self.record_groups.iter().cloned());
        }
        self.unbound.push(Unbound {
            path: path.to_vec(),
            name,
            scope: at,
            groups,
        });
    }
}
