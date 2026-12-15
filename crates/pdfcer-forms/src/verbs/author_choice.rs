//! `add_choice_field` (ISO 32000-2 §12.7.4.4).

use super::author_finish::*;
use super::author_kernel::*;
use super::author_spec::*;
use super::{FieldRefusal, FormEditError, FormHost};
use crate::forms;
use crate::forms_author::FieldPath;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::session::SessionCore;

/// Authors a combo or list box field (ISO 32000-1 12.7.4.4).
pub fn add_choice_field<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewChoiceField,
) -> Result<FieldAuthorOutcome, FormEditError> {
    choice_preconditions(spec)?;
    let (page_id, slots, path, disclosures) = field_authoring_preflight(
        host.core_mut(),
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Choice,
        None,
        &spec.tooltip,
    )?;

    // SORT THE ARRAY, do not merely flag it. §12.7.4.4: a reader "shall
    // display the options in the order in which they occur in the Opt
    // array", so the flag alone changes nothing an operator can see.
    let mut options = spec.options.clone();
    if spec.sort {
        sort_choice_options(&mut options);
    }

    if spec.appearance.is_some() && matches!(path, FieldPath::Terminal { .. }) {
        return Err(FormEditError::Authoring(
            FieldRefusal::FieldAppearanceOnMerge {
                name: spec.name.clone(),
            },
        ));
    }
    let style = creation_da(host.core(), spec.appearance.as_ref())?;
    // THE SAME builder a fill and a text field use (R92).
    // `Pass 308.1`: the same chrome the `/MK` below is written from.
    let look = TextLook {
        shown: String::new(),
        multiline: false,
        comb_len: None,
    };
    let ap_write = stage_text_appearance(
        host.core_mut(),
        &style,
        spec.rect,
        &look,
        spec.chrome.clone().with_border(spec.border),
    )?;
    let ap_id = ap_write.id;

    let d = choice_widget(spec, (page_id, ap_id), &style.da, &options);

    let objects = vec![ap_write];
    let at = Landing {
        page_id,
        slots: &slots,
    };

    // THE MERGE BRANCH. The second widget carries the LOOK; `/Opt` and
    // `/Ff` stay on the field, because the option list and the combo/
    // list-box mode belong to the field, not to a view of it. A second
    // add with a DIFFERENT `--option` set therefore does not silently
    // rewrite the first one's options — it adds a place to show them.
    if let FieldPath::Terminal { id, shape, .. } = path {
        commit_merged(host, objects, (id, shape), d, &at)?;
        // A merge adds a WIDGET, never options — `/Opt` stays on the
        // field — so the empty-options disclosure reports the field's
        // existing state, not this call's argument list.
        let has_no_options = field_has_no_options(host.core(), id);
        return Ok(outcome_with(id, true, disclosures, has_no_options));
    }

    let keys = FieldKeys {
        name: &spec.name,
        ft: b"Ch",
        flags: spec.field_flags(),
        needs: style.needs,
    };
    let field_id = commit_new_field(host, &keys, path, (d, objects), &at)?;
    Ok(outcome_with(
        field_id,
        false,
        disclosures,
        options.is_empty(),
    ))
}

/// The widget dictionary of a new choice field, carrying `/Opt` and the look.
fn choice_widget(
    spec: &NewChoiceField,
    (page_id, ap_id): (ObjId, ObjId),
    da: &[u8],
    options: &[ChoiceOption],
) -> Dict {
    let mut d = widget_base_dict(
        &spec.name,
        spec.rect,
        page_id,
        &spec.tooltip,
        spec.border,
        spec.chrome.border_dash.as_ref(),
        spec.visibility,
    );
    d.insert(Name::from(b"DA"), Object::String(da.to_vec()));
    // §12.7.4.4: an element is `(Display)` when export and display
    // coincide, or `[(export) (display)]` when they differ. Writing the
    // short form where it applies keeps the file the shape a hand-written
    // one would be, rather than uniformly verbose.
    d.insert(Name::from(b"Opt"), choice_opt_array(options));
    // NO `/V`: §12.7.4.4 defaults it to null (nothing selected).
    // `/MK` from the chrome the appearance above was painted with, and
    // omitted entirely when the operator stated no colour — the same
    // retirement of the phantom `/BC [0 0 0]` `add_text_field` makes.
    let mut mk = Dict::new();
    insert_mk_chrome(&mut mk, &spec.chrome);
    if !mk.is_empty() {
        d.insert(Name::from(b"MK"), Object::Dict(mk));
    }
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    d.insert(Name::from(b"AP"), Object::Dict(ap));
    d
}

/// Whether the existing field `id` has an empty or absent `/Opt`.
fn field_has_no_options(core: &SessionCore, id: ObjId) -> bool {
    core.value(id)
        .and_then(Object::as_dict)
        .and_then(|fd| fd.get(b"Opt").map(|o| core.resolve(o).clone()))
        .and_then(|o| o.as_array().map(<[Object]>::len))
        .is_none_or(|n| n == 0)
}

/// Refuses a spec that cannot be authored, before anything is staged.
fn choice_preconditions(spec: &NewChoiceField) -> Result<(), FormEditError> {
    if spec.editable && !spec.combo {
        return Err(FormEditError::Authoring(
            FieldRefusal::ChoiceEditRequiresCombo,
        ));
    }
    // A duplicate export is unselectable, because the fill verb resolves
    // to the first match. Checked before any write so the refusal is
    // total rather than partial.
    //
    // `Pass 308.7` moved the check itself to `refuse_duplicate_exports`,
    // which `edit_field` now shares: the reason above is a property of the
    // written file, so a guard on one of the two doors was never enough.
    if let Some(value) = duplicate_choice_export(&spec.options) {
        return Err(FormEditError::Authoring(
            FieldRefusal::ChoiceOptionDuplicate {
                value: value.to_owned(),
            },
        ));
    }
    Ok(())
}

/// The outcome with the empty-options disclosure set.
fn outcome_with(
    field_id: ObjId,
    merged: bool,
    disclosures: FieldAuthorDisclosures,
    has_no_options: bool,
) -> FieldAuthorOutcome {
    FieldAuthorOutcome {
        field_id,
        merged,
        disclosures: FieldAuthorDisclosures {
            has_no_options,
            ..disclosures
        },
    }
}
