//! Page-background fields that keep one value per page instance (decision
//! 229).
//!
//! XFA 3.3 binds page-set content only by an explicit data reference (p.271;
//! pp.194-195), and does not say whether each laid copy of a `pageArea` has
//! its own Form DOM copy (spec RAG
//! `adobe_ext__xfa_page_background_binding_and_form_state.md`, G-PB1..3).
//! Under [`PageBackgroundData::PerPage`] a named field or exclusion group in
//! a named `pageArea` that is not `global` and not a data reference keeps
//! its value at `<record>/<pageArea>[n]/<named subforms…>/<field>`, where
//! `n` counts that `pageArea`'s laid instances from 0. The merge proper is
//! unchanged; layout applies the values page by page.

use std::borrow::Cow;

use super::super::layout::LayoutPage;
use super::super::packets::{XdpDocument, parse_xml};
use super::super::template::{Template, XfaNode};
use super::data::{DataNode, ValueSpan, read_data};
use super::fill::{
    FillPlan, TextEdit, XfaFillError, create_markup, escape, insert, is_xml_name,
    record_placeholder,
};
use super::{BareRef, MergeOptions};

/// Whether a page-background field keeps a value per page (decision 229;
/// gaps G-PB1 and G-PB3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum PageBackgroundData {
    /// Each laid instance of the `pageArea` has its own value, under a
    /// data group named as the `pageArea`, one per instance in layout
    /// order.
    #[default]
    PerPage,
    /// Page-set content binds only by data reference or `global`, the
    /// literal reading of p.271; such a field takes no value and a fill is
    /// refused.
    Unbound,
}

/// One page-background field's value on one instance of its `pageArea`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageValue {
    /// Template path of the `pageArea` (as [`LayoutPage::page_area`]).
    pub page_area: Vec<usize>,
    /// Which laid instance of it, from 0 (as [`LayoutPage::instance`]).
    pub instance: usize,
    /// Template path of the field or exclusion group.
    pub path: Vec<usize>,
    /// The data value.
    pub value: String,
    /// The data node's path, as in [`super::BoundValue::data`].
    pub data: Vec<usize>,
}

/// A field that takes a per-page value: where it is and the names its data
/// node is found by.
pub(crate) struct BgField {
    pub(crate) page_area: Vec<usize>,
    pub(crate) area: String,
    pub(crate) path: Vec<usize>,
    /// Named subforms between the `pageArea` and the field, outermost first.
    pub(crate) chain: Vec<String>,
    pub(crate) name: String,
}

impl BgField {
    /// The data names below the record: the `pageArea` group excluded.
    fn steps(&self) -> Vec<&str> {
        self.chain
            .iter()
            .map(String::as_str)
            .chain([self.name.as_str()])
            .collect()
    }
}

/// Every field in a named `pageArea` that takes a per-page value.
pub(crate) fn background_fields(template: &Template, opts: &MergeOptions) -> Vec<BgField> {
    let mut out = Vec::new();
    find_areas(template.element(), &mut Vec::new(), opts, &mut out);
    out
}

fn find_areas(node: &XfaNode, path: &mut Vec<usize>, opts: &MergeOptions, out: &mut Vec<BgField>) {
    for (i, c) in node.children.iter().enumerate() {
        path.push(i);
        if c.tag == "pageArea" {
            if let Some(area) = c.name() {
                let mut chain = Vec::new();
                area_content(c, path, (path.clone(), area), &mut chain, opts, out);
            }
        } else if matches!(
            c.tag.as_str(),
            "subform" | "pageSet" | "subformSet" | "area"
        ) {
            find_areas(c, path, opts, out);
        }
        path.pop();
    }
}

fn area_content(
    node: &XfaNode,
    path: &mut Vec<usize>,
    area: (Vec<usize>, &str),
    chain: &mut Vec<String>,
    opts: &MergeOptions,
    out: &mut Vec<BgField>,
) {
    for (i, c) in node.children.iter().enumerate() {
        path.push(i);
        match c.tag.as_str() {
            "field" | "exclGroup" => {
                if let Some(name) = c.name().filter(|_| binds_by_name(c, opts)) {
                    out.push(BgField {
                        page_area: area.0.clone(),
                        area: area.1.to_owned(),
                        path: path.clone(),
                        chain: chain.clone(),
                        name: name.to_owned(),
                    });
                }
            }
            "subform" => {
                let named = c
                    .name()
                    .filter(|_| c.attr("scope") != Some("none") && binds_by_name(c, opts));
                chain.extend(named.map(str::to_owned));
                area_content(c, path, (area.0.clone(), area.1), chain, opts, out);
                if named.is_some() {
                    chain.pop();
                }
            }
            "area" | "subformSet" => {
                area_content(c, path, (area.0.clone(), area.1), chain, opts, out);
            }
            _ => {}
        }
        path.pop();
    }
}

/// `once` binding, or a bare `ref` read as `once` ([`BareRef`]).
fn binds_by_name(node: &XfaNode, opts: &MergeOptions) -> bool {
    let Some(bind) = node.child("bind") else {
        return true;
    };
    match bind.attr("match") {
        Some("once") => true,
        None => bind.attr("ref").is_none() || opts.bare_ref != BareRef::DataRef,
        Some(_) => false,
    }
}

/// The per-page values the data holds for `template`'s page-background
/// fields, and the data nodes that reading consumes: each value's node and
/// every `pageArea` group, an empty padding group included, so neither is
/// counted unbound. Both empty under [`PageBackgroundData::Unbound`] or with
/// no record.
pub(super) fn page_values(
    template: &Template,
    root: &DataNode,
    record: &[usize],
    opts: &MergeOptions,
) -> (Vec<PageValue>, Vec<Vec<usize>>) {
    let none = || (Vec::new(), Vec::new());
    let Some(&r) = record.first() else {
        return none();
    };
    if opts.page_background != PageBackgroundData::PerPage {
        return none();
    }
    let Some(rec) = root.children.get(r) else {
        return none();
    };
    let mut out = Vec::new();
    let mut consumed = Vec::new();
    for f in background_fields(template, opts) {
        let steps = f.steps();
        for (instance, (gi, group)) in area_groups(rec, &f.area).into_iter().enumerate() {
            consumed.push(vec![r, gi]);
            let mut at = vec![r, gi];
            let (node, matched) = descend(group, &mut at, &steps);
            if matched == steps.len() {
                out.push(PageValue {
                    page_area: f.page_area.clone(),
                    instance,
                    path: f.path.clone(),
                    value: node.value.clone(),
                    data: at.clone(),
                });
                consumed.push(at);
            }
        }
    }
    (out, consumed)
}

/// The data groups in `record` named `area`, with their indices, in order.
fn area_groups<'a>(record: &'a DataNode, area: &str) -> Vec<(usize, &'a DataNode)> {
    record
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| holds_group(c, area))
        .collect()
}

/// A group named `name`, or an empty element so named: the empty `<A/>` a
/// fill pads with reads as a data value (XFA 3.3 p.98) but stands for an
/// empty group here.
fn holds_group(node: &DataNode, name: &str) -> bool {
    node.name == name && (node.group || (node.children.is_empty() && node.value.is_empty()))
}

/// Follow `steps` down from `node` (groups, then a value last), pushing
/// each index onto `at`: the deepest node reached and how many steps
/// matched.
fn descend<'a>(node: &'a DataNode, at: &mut Vec<usize>, steps: &[&str]) -> (&'a DataNode, usize) {
    let mut node = node;
    for (s, step) in steps.iter().enumerate() {
        let want_group = s + 1 < steps.len();
        let Some((i, child)) = node.children.iter().enumerate().find(|(_, c)| {
            if want_group {
                holds_group(c, step)
            } else {
                !c.group && c.name == *step
            }
        }) else {
            return (node, s);
        };
        at.push(i);
        node = child;
    }
    (node, steps.len())
}

/// Set each page's [`LayoutPage::instance`] and its per-page values.
pub(in crate::xfa) fn number_instances(template: &Template, pages: &mut [LayoutPage]) {
    let mut seen: Vec<(Vec<usize>, usize)> = Vec::new();
    for p in pages {
        p.instance = match seen.iter_mut().find(|(a, _)| *a == p.page_area) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                seen.push((p.page_area.clone(), 0));
                0
            }
        };
        p.values = template
            .page_values()
            .iter()
            .filter(|v| v.page_area == p.page_area && v.instance == p.instance)
            .cloned()
            .collect();
    }
}

/// `template` with `page`'s per-page values set, or `template` itself when
/// the page has none.
pub(in crate::xfa) fn page_template<'a>(
    template: &'a Template,
    page: &LayoutPage,
) -> Cow<'a, Template> {
    if page.values.is_empty() {
        return Cow::Borrowed(template);
    }
    let mut out = template.clone();
    for v in &page.values {
        if let Some(node) = node_at_mut(out.element_mut(), &v.path) {
            set_value(node, &v.value);
        }
    }
    Cow::Owned(out)
}

fn node_at_mut<'a>(root: &'a mut XfaNode, path: &[usize]) -> Option<&'a mut XfaNode> {
    path.iter().try_fold(root, |n, &i| n.children.get_mut(i))
}

/// Set a field's value, or each member's of an exclusion group (whose
/// members are on when their value is their on-value, p.715).
pub(super) fn set_value(node: &mut XfaNode, value: &str) {
    if node.tag == "exclGroup" {
        for member in node.children.iter_mut().filter(|c| c.tag == "field") {
            set_value(member, value);
        }
        return;
    }
    if !node.children.iter().any(|c| c.tag == "value") {
        node.children.push(element("value"));
    }
    let Some(holder) = node.children.iter_mut().find(|c| c.tag == "value") else {
        return;
    };
    if holder.children.is_empty() {
        holder.children.push(element("text"));
    }
    if let Some(content) = holder.children.first_mut() {
        content.text = value.to_owned();
        content.children.clear();
    }
}

fn element(tag: &str) -> XfaNode {
    XfaNode {
        tag: tag.to_owned(),
        attributes: Vec::new(),
        text: String::new(),
        children: Vec::new(),
    }
}

/// How [`super::fill::plan_fill`] treats the container at `path` for page
/// instance `instance`: `None` when it is not a page-background field and
/// `instance` is `None`, so the ordinary fill applies.
pub(super) fn plan_page_fill(
    xdp: &XdpDocument,
    template: &Template,
    path: &[usize],
    instance: Option<usize>,
    value: &str,
    opts: &MergeOptions,
) -> Option<Result<FillPlan, XfaFillError>> {
    let fields = background_fields(template, opts);
    let Some(f) = fields.iter().find(|f| f.path == path) else {
        return instance
            .filter(|_| !in_page_area(template, path))
            .map(|_| Err(XfaFillError::NotPageBackground));
    };
    if opts.page_background != PageBackgroundData::PerPage {
        return Some(Err(XfaFillError::Unbound));
    }
    let Some(n) = instance else {
        return Some(Err(XfaFillError::PageInstanceRequired));
    };
    if collides(template, &f.area) {
        return Some(Err(XfaFillError::PageDataCollision {
            name: f.area.clone(),
        }));
    }
    Some(plan_instance(xdp, template, f, n, value, opts))
}

/// Whether a `pageArea` encloses the node at `path`.
fn in_page_area(template: &Template, path: &[usize]) -> bool {
    (1..path.len()).any(|k| {
        template
            .node_at(path.get(..k).unwrap_or_default())
            .is_some_and(|n| n.tag == "pageArea")
    })
}

/// Whether a container outside every page set is named `area`, so its data
/// would meet the per-page groups.
fn collides(template: &Template, area: &str) -> bool {
    fn walk(node: &XfaNode, area: &str) -> bool {
        node.children.iter().any(|c| {
            c.tag != "pageSet"
                && ((matches!(
                    c.tag.as_str(),
                    "subform" | "field" | "exclGroup" | "subformSet"
                ) && c.name() == Some(area))
                    || walk(c, area))
        })
    }
    template.root_subform().is_some_and(|r| walk(r, area))
}

fn plan_instance(
    xdp: &XdpDocument,
    template: &Template,
    f: &BgField,
    n: usize,
    value: &str,
    opts: &MergeOptions,
) -> Result<FillPlan, XfaFillError> {
    let steps = f.steps();
    if !is_xml_name(&f.area) || !steps.iter().all(|s| is_xml_name(s)) {
        return Err(XfaFillError::Unbound);
    }
    let text = xdp.text();
    let doc = parse_xml(text)?;
    let root = read_data(&doc, opts.data_attributes)?;
    let escaped = escape(value);
    let record = root
        .as_ref()
        .and_then(|r| r.children.iter().enumerate().find(|(_, c)| c.group));
    let Some((r, rec)) = record else {
        // No record: create it, named as the root subform (p.182).
        let rec = template
            .root_subform()
            .and_then(XfaNode::name)
            .filter(|n| is_xml_name(n))
            .ok_or(XfaFillError::Unbound)?;
        let (inner, mut created) = padded(&f.area, n, &steps, &escaped);
        created.insert(0, rec.to_owned());
        if let Some(p) = record_placeholder(root.as_ref(), rec) {
            let edit = insert(text, &p.body, &inner).ok_or(XfaFillError::Unbound)?;
            return Ok(plan(edit, created));
        }
        let markup = format!("<{rec}>{inner}</{rec}>");
        return create_markup(text, &doc, root.as_ref(), &[], markup, created);
    };
    let groups = area_groups(rec, &f.area);
    let Some(&(gi, group)) = groups.get(n) else {
        let (markup, created) = padded(&f.area, n - groups.len(), &steps, &escaped);
        let edit = insert(text, &rec.body, &markup).ok_or(XfaFillError::Unbound)?;
        return Ok(plan(edit, created));
    };
    let mut at = vec![r, gi];
    let (node, matched) = descend(group, &mut at, &steps);
    if matched == steps.len() {
        let edit = match &node.span {
            ValueSpan::Attribute(range) | ValueSpan::Content(range) => TextEdit {
                range: range.clone(),
                text: escaped,
            },
            span => insert(text, span, &escaped).ok_or(XfaFillError::Unbound)?,
        };
        return Ok(plan(edit, Vec::new()));
    }
    let rest = steps.get(matched..).unwrap_or_default();
    let markup = wrap(rest, &escaped);
    let edit = insert(text, &node.body, &markup).ok_or(XfaFillError::Unbound)?;
    Ok(plan(edit, rest.iter().map(|s| (*s).to_owned()).collect()))
}

/// `pad` empty `area` groups, then one holding the value: the markup and
/// the names created.
fn padded(area: &str, pad: usize, steps: &[&str], escaped: &str) -> (String, Vec<String>) {
    let mut markup = format!("<{area}/>").repeat(pad);
    markup.push_str(&format!("<{area}>{}</{area}>", wrap(steps, escaped)));
    let mut created = vec![area.to_owned(); pad + 1];
    created.extend(steps.iter().map(|s| (*s).to_owned()));
    (markup, created)
}

fn wrap(steps: &[&str], escaped: &str) -> String {
    steps
        .iter()
        .rev()
        .fold(escaped.to_owned(), |m, s| format!("<{s}>{m}</{s}>"))
}

fn plan(edit: TextEdit, created: Vec<String>) -> FillPlan {
    FillPlan {
        edit,
        created,
        new_packet: false,
    }
}
