//! The `layer-*` subcommands that edit, delete, merge, add and toggle layers.

use super::*;

/// `--layer NAME` / `--layer-id N` as a [`LayerPick`], or `None` for neither.
pub(crate) fn layer_pick(name: Option<String>, id: Option<u32>) -> Option<LayerPick> {
    (name.is_some() || id.is_some()).then_some(LayerPick { name, id })
}

/// The layer an add command's `--layer` / `--layer-id` names, or the refusal
/// exit code after saying why.
pub(crate) fn resolve_add_layer(
    input: &Path,
    session: &pdfcer_core::edit::EditSession,
    pick: Option<&LayerPick>,
) -> Result<Option<pdfcer_model::object::ObjId>, u8> {
    pick.map(|p| pick_layer(input, session, p)).transpose()
}

/// Which layer `layer-edit` names.
pub(crate) struct LayerPick {
    pub(crate) name: Option<String>,
    pub(crate) id: Option<u32>,
}

/// The property options `layer-edit` and `layer-add` share.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct LayerEditArgs {
    /// `layer-edit --rename`; not an option of its own here.
    #[arg(skip)]
    pub(crate) rename: Option<String>,
    /// Whether the layer is shown when the document opens (layer-add: default on).
    #[arg(long, value_enum)]
    pub(crate) visible: Option<OnOffArg>,
    /// Whether the layer panel locks the layer's visibility.
    #[arg(long, value_enum)]
    pub(crate) locked: Option<OnOffArg>,
    /// When the layer prints.
    #[arg(long, value_enum)]
    pub(crate) print: Option<LayerOutputArg>,
    /// When the layer is kept on export.
    #[arg(long, value_enum)]
    pub(crate) export: Option<LayerOutputArg>,
    /// Whether the layer is for viewing, for design tools, or both.
    #[arg(long, value_enum)]
    pub(crate) intent: Option<LayerIntentArg>,
    /// What --visible does when the layer carries its own view setting that a
    /// viewer uses instead of the document's default state. follow changes
    /// that setting too, so the file opens as asked; keep leaves it, and the
    /// layer may still open the other way.
    #[arg(long, value_enum, default_value_t = ViewStateArg::Follow)]
    pub(crate) view_state: ViewStateArg,
}

/// `--view-state`: what `--visible` does with a layer's own view setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ViewStateArg {
    /// Change the layer's view setting too, so the file opens as asked.
    Follow,
    /// Leave the view setting; only the document's default state changes.
    Keep,
}

/// `layer-edit` — edit one layer's properties.
pub(crate) fn cmd_layer_edit(
    input: &Path,
    pick: &LayerPick,
    args: &LayerEditArgs,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let layer = match pick_layer(input, &session, pick) {
        Ok(layer) => layer,
        Err(code) => return code,
    };
    let edited = match session
        .layers_mut()
        .set_layer_properties(layer, &layer_edit(args))
    {
        Ok(edited) => edited,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    if edited.view_differs {
        eprintln!(
            "pdfcer: {}: a viewer still opens layer {} the other way at 100% zoom \
             (its view setting, zoom range or the document's intent decides)",
            input.display(),
            layer.num
        );
    }
    let r = &outcome.report;
    println!(
        "layer-edit {} id={} mode={} -> {}; changed={} view_differs={} objects={} appended={} \
         out_bytes={}",
        input.display(),
        layer.num,
        mode.name(),
        output.display(),
        edited.changed,
        edited.view_differs,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    finish_edit(input, &outcome)
}

/// An `/OC` as the `oc=` column: the object number of a referenced one,
/// `in-place:G,G` naming the groups of a membership dictionary written in
/// place (each once, first use first; `in-place:` when it names none), else
/// `none`.
pub(crate) fn oc_text(
    oc: Option<pdfcer_model::object::ObjId>,
    in_place: Option<&[pdfcer_model::object::ObjId]>,
) -> String {
    match (oc, in_place) {
        (Some(id), _) => id.num.to_string(),
        (None, Some(groups)) => {
            let mut nums: Vec<String> = Vec::new();
            for g in groups {
                let n = g.num.to_string();
                if !nums.contains(&n) {
                    nums.push(n);
                }
            }
            format!("in-place:{}", nums.join(","))
        }
        (None, None) => "none".to_owned(),
    }
}

/// [`oc_text`] for an annotation's `/OC`.
pub(crate) fn annot_oc_text<G: pdfcer_model::graph::ObjectGraph + ?Sized>(
    graph: &G,
    annot: &pdfcer_annot::annot::Annotation,
) -> String {
    let groups = annot.oc_in_place.as_ref().map(|d| {
        pdfcer_model::optional_content::oc_value_groups(
            graph,
            &pdfcer_model::object::Object::Dict(d.clone()),
        )
    });
    oc_text(annot.oc, groups.as_deref())
}

/// `set-annotation-layer` — put an annotation on a layer, or on none
/// (`pick: None`).
pub(crate) fn cmd_set_annotation_layer(
    input: &Path,
    (page, index): (usize, usize),
    pick: Option<LayerPick>,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let annot = match crate::annot_edit::resolve_annotation(&session, input, page, index) {
        Ok(id) => id,
        Err(code) => return code,
    };
    let layer = match pick.map(|p| pick_layer(input, &session, &p)).transpose() {
        Ok(layer) => layer,
        Err(code) => return code,
    };
    let change = match session.annotations_mut().set_annotation_layer(annot, layer) {
        Ok(change) => change,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "set-annotation-layer {} page={page} index={index} mode={} -> {}; subtype={} oc={}->{} popup={} changed={} objects={} appended={} out_bytes={}",
        input.display(),
        mode.name(),
        output.display(),
        change.subtype,
        oc_text(change.before, change.before_in_place.as_deref()),
        oc_text(change.after, None),
        u8::from(change.popup_written),
        change.changed,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    finish_edit(input, &outcome)
}

/// `set-object-layer` — put page objects on a layer or take them off.
pub(crate) fn cmd_set_object_layer(
    input: &Path,
    (page, objects): (u32, &[usize]),
    pick: Option<LayerPick>,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let layer = match pick.map(|p| pick_layer(input, &session, &p)).transpose() {
        Ok(layer) => layer,
        Err(code) => return code,
    };
    let page_index = (page.max(1) - 1) as usize;
    let change = match session
        .layers_mut()
        .set_objects_layer(page_index, objects, layer)
    {
        Ok(change) => change,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    for note in &change.disclosures {
        eprintln!("pdfcer: {}: {note}", input.display());
    }
    let list = objects
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let r = &outcome.report;
    println!(
        "set-object-layer {} page={page} objects={list} mode={} -> {}; moved={} unchanged={} name={} binding_added={} changed={} objects_written={} appended={} out_bytes={}",
        input.display(),
        mode.name(),
        output.display(),
        change.moved,
        change.unchanged,
        change.property_name.as_deref().unwrap_or("none"),
        u8::from(change.binding_added),
        change.moved > 0,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    finish_edit(input, &outcome)
}

/// `layer-delete` — delete a layer, keeping or removing its content.
pub(crate) fn cmd_layer_delete(
    input: &Path,
    pick: &LayerPick,
    content: LayerContentArg,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let layer = match pick_layer(input, &session, pick) {
        Ok(layer) => layer,
        Err(code) => return code,
    };
    let deleted = match session.layers_mut().delete_layer(layer, content.to_core()) {
        Ok(deleted) => deleted,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "layer-delete {} id={} content={} mode={} -> {}; sections={} streams={} annotations={} xobjects={} paints={} xobject_calls={} objects={} appended={} out_bytes={}",
        input.display(),
        layer.num,
        content.name(),
        mode.name(),
        output.display(),
        deleted.sections,
        deleted.streams,
        deleted.annotations,
        deleted.xobjects,
        deleted.paints,
        deleted.xobject_calls,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    finish_edit(input, &outcome)
}

/// `layer-flatten`: flatten every layer; `output` `None` is `--dry-run`.
pub(crate) fn cmd_layer_flatten(
    input: &Path,
    hidden: HiddenLayerArg,
    output: Option<&Path>,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let flat = match session.layers_mut().flatten_layers(hidden.to_core()) {
        Ok(flat) => flat,
        Err(err) => {
            let code = report_edit_error(input, &err);
            if let pdfcer_core::edit::EditError::HiddenLayersNeedPolicy { layers } = &err {
                let ids: Vec<String> = layers.iter().map(|id| id.num.to_string()).collect();
                eprintln!(
                    "pdfcer: hidden layer ids {}; pass --hidden remove or --hidden show",
                    ids.join(",")
                );
            }
            return code;
        }
    };
    let counts = format!(
        "layers={} hidden_layers={} sections={} annotations={} xobjects={} paints={} unregistered={}",
        flat.layers,
        flat.hidden_layers,
        flat.sections,
        flat.annotations,
        flat.xobjects,
        flat.paints,
        flat.unregistered,
    );
    let Some(output) = output else {
        println!(
            "layer-flatten {} hidden={} dry-run; {counts}",
            input.display(),
            hidden.name()
        );
        for d in &flat.disclosures {
            println!("  disclosure: {d}");
        }
        return exit::SUCCESS;
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "layer-flatten {} hidden={} mode={} -> {}; {counts} objects={} appended={} out_bytes={}",
        input.display(),
        hidden.name(),
        mode.name(),
        output.display(),
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    for d in &flat.disclosures {
        println!("  disclosure: {d}");
    }
    finish_edit(input, &outcome)
}

/// `layer-merge`: rebind every layer in `merged` onto `into`.
pub(crate) fn cmd_layer_merge(
    input: &Path,
    into: &LayerPick,
    merged: &[LayerPick],
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let target = match pick_layer(input, &session, into) {
        Ok(layer) => layer,
        Err(code) => return code,
    };
    let mut layers = Vec::with_capacity(merged.len());
    for pick in merged {
        match pick_layer(input, &session, pick) {
            Ok(layer) => layers.push(layer),
            Err(code) => return code,
        }
    }
    let merge = match session.layers_mut().merge_layers(target, &layers) {
        Ok(merge) => merge,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "layer-merge {} into={} mode={} -> {}; layers={} bindings={} annotations={} xobjects={} memberships={} objects={} appended={} out_bytes={}",
        input.display(),
        target.num,
        mode.name(),
        output.display(),
        merge.layers,
        merge.bindings,
        merge.annotations,
        merge.xobjects,
        merge.memberships,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    for d in &merge.disclosures {
        println!("  disclosure: {d}");
    }
    finish_edit(input, &outcome)
}

/// The one layer `pick` names, or the refusal exit code after saying why.
fn pick_layer(
    input: &Path,
    session: &pdfcer_core::edit::EditSession,
    pick: &LayerPick,
) -> Result<pdfcer_model::object::ObjId, u8> {
    let read = pdfcer_core::layers::read_layers(&session.graph());
    let matches: Vec<pdfcer_model::object::ObjId> = read
        .layers
        .iter()
        .filter(|l| match (&pick.name, pick.id) {
            (Some(name), _) => l.name_declared && &l.name == name,
            (None, Some(id)) => l.id.num == id,
            (None, None) => false,
        })
        .map(|l| l.id)
        .collect();
    match matches.as_slice() {
        [one] => Ok(*one),
        [] => {
            eprintln!(
                "pdfcer: {}: no such layer; `pdfcer list-layers` shows the names and ids",
                input.display()
            );
            Err(exit::EDIT_REFUSED)
        }
        many => {
            let ids: Vec<String> = many.iter().map(|id| id.num.to_string()).collect();
            eprintln!(
                "pdfcer: {}: {} layers have that name (ids {}); pick one with --id",
                input.display(),
                many.len(),
                ids.join(", ")
            );
            Err(exit::EDIT_REFUSED)
        }
    }
}

/// `layer-add` — create a new, empty layer.
pub(crate) fn cmd_layer_add(
    input: &Path,
    name: &str,
    args: &LayerEditArgs,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let layer = match session.layers_mut().add_layer(name, &layer_edit(args)) {
        Ok(layer) => layer,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "layer-add {} id={} mode={} -> {}; objects={} appended={} out_bytes={}",
        input.display(),
        layer.num,
        mode.name(),
        output.display(),
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    finish_edit(input, &outcome)
}

/// The core `LayerEdit` for the shared layer options.
fn layer_edit(args: &LayerEditArgs) -> pdfcer_attach::layer_edit::LayerEdit {
    use pdfcer_attach::layer_edit::{LayerEdit, LayerViewStatePolicy};
    use pdfcer_attach::layers::{LayerIntent, LayerOutputState};

    let output_state = |a: LayerOutputArg| match a {
        LayerOutputArg::WhenVisible => LayerOutputState::WhenVisible,
        LayerOutputArg::Always => LayerOutputState::Always,
        LayerOutputArg::Never => LayerOutputState::Never,
    };
    let mut edit = LayerEdit::new();
    if let Some(name) = &args.rename {
        edit = edit.name(name.clone());
    }
    if let Some(v) = args.visible {
        edit = edit.visible_by_default(v == OnOffArg::On);
    }
    if let Some(v) = args.locked {
        edit = edit.locked(v == OnOffArg::On);
    }
    if let Some(v) = args.print {
        edit = edit.print(output_state(v));
    }
    if let Some(v) = args.export {
        edit = edit.export(output_state(v));
    }
    edit = edit.view_state(match args.view_state {
        ViewStateArg::Follow => LayerViewStatePolicy::Follow,
        ViewStateArg::Keep => LayerViewStatePolicy::Keep,
    });
    if let Some(v) = args.intent {
        edit = edit.intent(match v {
            LayerIntentArg::View => LayerIntent::View,
            LayerIntentArg::Design => LayerIntent::Design,
            LayerIntentArg::Both => LayerIntent::Both,
        });
    }
    edit
}

/// `layer-toggle` — show/hide a dimension group's optional-content layer.
pub(crate) fn cmd_layer_toggle(
    input: &Path,
    group: u32,
    hide: bool,
    output: &Path,
    mode: SaveMode,
    verify_undo: bool,
) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let visible = match session
        .dimensions_mut()
        .toggle_dimension_layer(pdfcer_dimension::GroupId(group), !hide)
    {
        Ok(v) => v,
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        output,
        mode,
        ProducerArg::Preserve,
        verify_undo,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    let r = &outcome.report;
    println!(
        "layer-toggle {} group={group} mode={} -> {}; visible={visible} changed={} \
objects={} appended={} out_bytes={}",
        input.display(),
        mode.name(),
        output.display(),
        outcome.changed,
        r.objects_written,
        r.bytes_appended,
        r.bytes_written,
    );
    finish_edit(input, &outcome)
}
