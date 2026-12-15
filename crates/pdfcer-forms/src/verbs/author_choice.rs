//! `add_choice_field` (ISO 32000-2 §12.7.4.4).

use super::appearance::bind_dr_fonts;
use super::author_kernel::*;
use super::author_spec::*;
use super::{FieldRefusal, FormEditError, FormHost};
use crate::forms_author::{FieldPath, FormAuthorError};
use crate::{annot_author, forms};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::apply;
use pdfcer_session::history::Command;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

/// Authors a combo or list box field (ISO 32000-1 12.7.4.4).
pub fn add_choice_field<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewChoiceField,
) -> Result<FieldAuthorOutcome, FormEditError> {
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
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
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
    let (da, resources) = (style.da, style.resources);
    // THE SAME builder a fill and a text field use (R92).
    let appearance = annot_author::build_field_text_appearance(
        w,
        h,
        "",
        &da,
        pdfcer_fonts::vartext::Quadding::Left,
        false,
        None,
        &resources,
        // `Pass 308.1`: the same chrome the `/MK` below is written from.
        spec.chrome.clone().with_border(spec.border),
    )?;

    let ap_id = ObjId::new(
        host.core_mut()
            .alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?,
        0,
    );
    let ap_span = host.core_mut().stage_bytes(&appearance.content);
    let mut ap_dict = appearance.ap_dict;
    if style.bind {
        bind_dr_fonts(host.core(), &mut ap_dict);
    }
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(appearance.content.len()).unwrap_or(i64::MAX)),
    );
    let ap_stream = Object::Stream(Stream {
        dict: ap_dict,
        data_span: ap_span,
    });

    let mut d = widget_base_dict(
        &spec.name,
        spec.rect,
        page_id,
        &spec.tooltip,
        spec.border,
        spec.chrome.border_dash.as_ref(),
        spec.visibility,
    );
    d.insert(Name::from(b"DA"), Object::String(da.clone()));
    // §12.7.4.4: an element is `(Display)` when export and display
    // coincide, or `[(export) (display)]` when they differ. Writing the
    // short form where it applies keeps the file the shape a hand-written
    // one would be, rather than uniformly verbose.
    d.insert(Name::from(b"Opt"), choice_opt_array(&options));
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

    let mut objects = vec![ObjectWrite {
        id: ap_id,
        before: None,
        after: Some(ap_stream),
    }];

    // THE MERGE BRANCH. The second widget carries the LOOK; `/Opt` and
    // `/Ff` stay on the field, because the option list and the combo/
    // list-box mode belong to the field, not to a view of it. A second
    // add with a DIFFERENT `--option` set therefore does not silently
    // rewrite the first one's options — it adds a place to show them.
    if let FieldPath::Terminal { id, shape, .. } = path {
        let (merge_writes, _widget) =
            merge_widget_into_field(host.core_mut(), id, shape, d, page_id, &slots)?;
        objects.extend(merge_writes);
        apply::commit(
            host,
            Command {
                kind: CommandKind::AddFormField,
                objects,
                removals: Vec::new(),
                trailer: None,
            },
        );
        // A merge adds a WIDGET, never options — `/Opt` stays on the
        // field — so the empty-options disclosure reports the field's
        // existing state, not this call's argument list.
        let has_no_options = host
            .core()
            .value(id)
            .and_then(Object::as_dict)
            .and_then(|fd| fd.get(b"Opt").map(|o| host.core().resolve(o).clone()))
            .and_then(|o| o.as_array().map(<[Object]>::len))
            .is_none_or(|n| n == 0);
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures: FieldAuthorDisclosures {
                has_no_options,
                ..disclosures
            },
        });
    }

    let FieldPath::Vacant { deepest, remaining } = path else {
        return Err(FormAuthorError::NameIsGroupingNode {
            fqn: spec.name.clone(),
        }
        .into());
    };
    let field_id = ObjId::new(
        host.core_mut()
            .alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?,
        0,
    );
    let (parent_writes, parent, partial) =
        place_new_field_needing(host.core_mut(), deepest, &remaining, field_id, style.needs)?;

    d.insert(Name::from(b"FT"), Object::Name(Name::from(b"Ch")));
    d.insert(Name::from(b"Ff"), Object::Integer(spec.field_flags()));
    d.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(&partial)),
    );
    if let Some(p) = parent {
        d.insert(Name::from(b"Parent"), Object::Reference(p));
    }

    objects.push(ObjectWrite {
        id: field_id,
        before: None,
        after: Some(Object::Dict(d)),
    });
    objects.extend(parent_writes);
    objects.extend(annots_writes(host.core_mut(), page_id, field_id, &slots)?);

    apply::commit(
        host,
        Command {
            kind: CommandKind::AddFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(FieldAuthorOutcome {
        field_id,
        merged: false,
        disclosures: FieldAuthorDisclosures {
            has_no_options: options.is_empty(),
            ..disclosures
        },
    })
}
