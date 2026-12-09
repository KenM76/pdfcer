//! Push-button actions: authoring `/A` on a button widget (ISO 32000-1
//! §12.6.4, Tables 202–211, 236–239).

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::page_tree::pages_in;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;

use super::{FormEditError, check_certification, refuse_if_encrypted};
use crate::field_action::submit_flag_word;
use crate::field_action::{
    ButtonAction, ButtonActionChange, HideDisclosure, PageView, ResetScope, SubmitDisclosure,
    SubmitFormat, SubmitScope, SubmitSpec,
};

/// Refuse a destination pdfcer cannot state unambiguously.
///
/// Shared by `/SubmitForm`'s `/F` and `/URI`'s `/URI` because the failure
/// is the same in both: a relative or non-ASCII destination resolves
/// differently in different readers, and a disclosure whose subject is
/// undecidable is worse than none. See
/// [`FormEditError::ButtonActionDestination`] for each case's source.
///
/// **This is not a whitelist and must not grow into one by accident.** The
/// operator ruled destination policy open; every check here is about
/// *decidability*, never about who is on the other end.
fn check_destination(url: &str) -> Result<(), FormEditError> {
    if url.trim().is_empty() {
        return Err(FormEditError::ButtonActionDestination {
            url: url.to_owned(),
            why: "it is empty",
        });
    }
    if !url.is_ascii() {
        return Err(FormEditError::ButtonActionDestination {
            url: url.to_owned(),
            why: "it contains non-ASCII bytes, and 7.11.5 requires RFC 1738 encoding \
                  (percent-encode them first)",
        });
    }
    if url.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return Err(FormEditError::ButtonActionDestination {
            url: url.to_owned(),
            why: "it contains a space or a control character, which no URL grammar admits \
                  unescaped",
        });
    }
    // A scheme per RFC 3986: ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )
    // followed by ':'. Checked structurally rather than against a list of
    // known schemes -- `file:`, `mailto:` and anything else registered
    // later are all decidable destinations, and the ruling is open.
    let has_scheme = url.split_once(':').is_some_and(|(scheme, _)| {
        let mut bytes = scheme.bytes();
        bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
            && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    });
    if !has_scheme {
        return Err(FormEditError::ButtonActionDestination {
            url: url.to_owned(),
            why: "it is relative, and a relative destination resolves against the \
                  document's own location (7.11.2.2) or against /Base, which ISO issue \
                  #256 records readers disagreeing about -- so its target would depend \
                  on who opens the file",
        });
    }
    Ok(())
}

/// Compute [`SubmitDisclosure`] — what this submit would actually send.
///
/// # The order of operations is the specification, not an implementation
/// detail
///
/// 1. Resolve the include set from `/Fields` + `Include/Exclude`, expanding
///    descendants (a named grouping node carries its whole subtree).
/// 2. Drop push buttons **when `/Fields` was omitted** — §12.7.5.2 excludes
///    them by a `shall` in exactly that case, and pulls them back in, with
///    their `/AP` as the value, when the array is present.
/// 3. Drop valueless fields unless `IncludeNoValueFields`.
/// 4. **Apply `NoExport` last**, because Table 236 gives it explicit
///    precedence over both the array and the flag. Applying it earlier
///    exports a field the author marked non-exportable, and does it
///    silently.
///
/// Under [`SubmitFormat::WholeDocument`] none of this applies: bit 9
/// ignores `/Fields` entirely, so the field lists come back empty and
/// [`SubmitDisclosure::whole_document`] is the answer.
fn disclose_submit(form: &crate::forms::AcroForm, spec: &SubmitSpec) -> SubmitDisclosure {
    let scheme = spec
        .url
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let whole_document = matches!(spec.format, SubmitFormat::WholeDocument);
    let (format, method) = match &spec.format {
        SubmitFormat::Fdf(_) => ("FDF", "POST"),
        SubmitFormat::Html { get: true, .. } => ("HTML Form", "GET"),
        SubmitFormat::Html { get: false, .. } => ("HTML Form", "POST"),
        SubmitFormat::Xfdf => ("XFDF", "POST"),
        SubmitFormat::WholeDocument => ("the entire document (PDF)", "POST"),
    };
    let fdf = match &spec.format {
        SubmitFormat::Fdf(opts) => Some(*opts),
        _ => None,
    };

    let mut disclosure = SubmitDisclosure {
        url: spec.url.clone(),
        scheme: scheme.clone(),
        encrypted: scheme == "https",
        format,
        method,
        whole_document,
        fields: Vec::new(),
        hidden_fields: Vec::new(),
        password_fields: Vec::new(),
        file_select_fields: Vec::new(),
        valueless_fields: Vec::new(),
        excluded_by_no_export: Vec::new(),
        required_without_value: Vec::new(),
        includes_document_path: fdf.is_some_and(|o| !o.exclude_document_path),
        includes_incremental_updates: fdf.is_some_and(|o| o.include_incremental_updates),
        includes_annotations: fdf.is_some_and(|o| o.include_annotations),
        embeds_source_document: fdf.is_some_and(|o| o.embed_form),
        includes_click_coordinates: matches!(
            spec.format,
            SubmitFormat::Html {
                coordinates: true,
                ..
            }
        ),
    };
    if whole_document {
        return disclosure;
    }

    let names_present = !matches!(spec.scope, SubmitScope::All);
    for field in &form.fields {
        let fqn = &field.fully_qualified_name;
        // Step 1: selection, with descendant expansion. `A.B` is a
        // descendant of `A`; `AB` is not, which is why the dot is part of
        // the prefix rather than a bare `starts_with`.
        let listed = match &spec.scope {
            SubmitScope::All => false,
            SubmitScope::Only(v) | SubmitScope::Except(v) => v
                .iter()
                .any(|n| n == fqn || fqn.starts_with(&format!("{n}."))),
        };
        let selected = match &spec.scope {
            SubmitScope::All => true,
            SubmitScope::Only(_) => listed,
            SubmitScope::Except(_) => !listed,
        };
        if !selected {
            continue;
        }
        // Step 2: push buttons ride only when `/Fields` is present.
        let is_push = field.field_type == Some(crate::forms::FieldType::Button)
            && field.flags.has(crate::forms::FieldFlags::PUSHBUTTON);
        if is_push && !names_present {
            continue;
        }
        // Step 3: valueless fields.
        let has_value = field.value.is_present();
        if !has_value && !is_push && !spec.include_no_value_fields {
            continue;
        }
        // Step 4: `NoExport` LAST, with explicit precedence over both.
        if field.flags.no_export() {
            disclosure.excluded_by_no_export.push(fqn.clone());
            continue;
        }

        disclosure.fields.push(fqn.clone());
        if !has_value && !is_push {
            disclosure.valueless_fields.push(fqn.clone());
        }
        if field.flags.has(crate::forms::FieldFlags::PASSWORD) {
            disclosure.password_fields.push(fqn.clone());
        }
        if field.flags.has(crate::forms::FieldFlags::FILE_SELECT) {
            disclosure.file_select_fields.push(fqn.clone());
        }
        if field.flags.required() && !has_value {
            disclosure.required_without_value.push(fqn.clone());
        }
        // `Hidden` is an ANNOTATION flag on the widget, not a field flag --
        // which is exactly why a hidden field submits like any other, and
        // why an operator cannot see this one coming.
        if field.widgets.iter().any(|w| w.annot_flags.hidden()) {
            disclosure.hidden_fields.push(fqn.clone());
        }
    }
    disclosure
}

/// `/Fields` as text strings (§12.7.5.3 Table 238).
///
/// The entry permits indirect field references OR fully-qualified name
/// strings, mixed. pdfcer writes strings: a name survives the field being
/// rewritten, renumbered or copied into another document, and an indirect
/// reference does not — and this project's own clipboard work re-parents
/// fields between documents routinely.
fn fqn_array(names: &[String]) -> Object {
    Object::Array(
        names
            .iter()
            .map(|n| Object::String(encode_text_string(n)))
            .collect(),
    )
}
/// Workspace-internal body of `FormsMut::set_button_action`.
///
/// # Errors
///
/// As that verb.
pub fn set_button_action<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    action: Option<ButtonAction>,
) -> Result<ButtonActionChange, FormEditError> {
    let core = host.core();
    refuse_if_encrypted(core)?;
    check_certification(core)?;

    let form = crate::forms::parse_acroform(core).ok_or_else(|| FormEditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let field = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == fqn)
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?
        .clone();

    // A push button and nothing else. An action on a text field is legal
    // PDF and is not what this verb is for; refusing by name beats writing
    // something an operator cannot see and did not mean.
    if field.field_type != Some(crate::forms::FieldType::Button)
        || !field.flags.has(crate::forms::FieldFlags::PUSHBUTTON)
    {
        return Err(FormEditError::ButtonActionWrongFieldType {
            name: fqn.to_owned(),
        });
    }

    // Every named reset target must exist, checked BEFORE any write.
    if let Some(ButtonAction::ResetForm { scope }) = &action {
        let named: &[String] = match scope {
            ResetScope::All => &[],
            ResetScope::Only(v) | ResetScope::Except(v) => v,
        };
        for name in named {
            if !form.fields.iter().any(|f| &f.fully_qualified_name == name) {
                return Err(FormEditError::FieldNotFound { name: name.clone() });
            }
        }
    }

    // Submit: the destination, the flag gates and the named targets, all
    // before any write. Same discipline, three more ways to be wrong.
    if let Some(ButtonAction::SubmitForm(spec)) = &action {
        check_destination(&spec.url)?;
        if let SubmitFormat::Fdf(opts) = &spec.format
            && opts.only_current_user_annotations
            && !opts.include_annotations
        {
            return Err(FormEditError::ButtonActionSubmitFlags {
                why: "ExclNonUserAnnots (bit 11) narrows IncludeAnnotations (bit 8) and \
                      `shall be used only when` that flag is set; set include_annotations \
                      too, or clear only_current_user_annotations",
            });
        }
        let named: &[String] = match &spec.scope {
            SubmitScope::All => &[],
            SubmitScope::Only(v) | SubmitScope::Except(v) => v,
        };
        for name in named {
            if !form.fields.iter().any(|f| &f.fully_qualified_name == name) {
                return Err(FormEditError::FieldNotFound { name: name.clone() });
            }
        }
    }

    // A `/URI` pdfcer cannot state the target of is refused for exactly the
    // same reason a submit destination is -- see `ButtonActionDestination`.
    if let Some(ButtonAction::Uri { uri }) = &action {
        check_destination(uri)?;
    }

    // Hide: `/T` is Required, every name must exist, and every name must
    // be TERMINAL -- Table 210 states no descendant rule, so a grouping
    // node has no defined meaning here. All three before any write.
    if let Some(ButtonAction::SetHidden { targets, .. }) = &action {
        if targets.is_empty() {
            return Err(FormEditError::ButtonActionHideNoTargets);
        }
        for name in targets {
            match crate::forms_author::resolve_field_path(core, name)? {
                crate::forms_author::FieldPath::Terminal { .. } => {}
                crate::forms_author::FieldPath::Grouping { .. } => {
                    return Err(FormEditError::ButtonActionHideTargetNotTerminal {
                        name: name.clone(),
                    });
                }
                crate::forms_author::FieldPath::Vacant { .. } => {
                    return Err(FormEditError::FieldNotFound { name: name.clone() });
                }
            }
        }
    }

    let widget = field
        .widgets
        .first()
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?
        .clone();

    let Some(Object::Dict(dict)) = core.value(widget.id) else {
        return Err(FormEditError::NotADictionary {
            id: widget.id,
            key: "A",
        });
    };
    let mut updated = dict.clone();

    // What was there, named rather than modelled -- see
    // `ButtonActionChange::replaced`.
    let replaced = {
        let g = core;
        updated
            .get(b"A")
            .map(|a| g.resolve(a))
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"S").and_then(Object::as_name))
            .map(|n| String::from_utf8_lossy(n.as_bytes()).into_owned())
    };

    match &action {
        None => {
            updated.remove(b"A");
        }
        Some(ButtonAction::ResetForm { scope }) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"ResetForm")));
            match scope {
                // `/Fields` OMITTED, not an empty array. §12.7.5.3: "If
                // this entry is omitted, the Include/Exclude flag shall be
                // ignored; all fields ... are reset." An empty array would
                // mean "reset exactly these zero fields" -- a different
                // document, and the opposite of what was asked for.
                ResetScope::All => {}
                ResetScope::Only(names) => {
                    a.insert(Name::from(b"Fields"), fqn_array(names));
                }
                ResetScope::Except(names) => {
                    a.insert(Name::from(b"Fields"), fqn_array(names));
                    // Table 239 bit 1 = Include/Exclude. Set = exclude.
                    a.insert(Name::from(b"Flags"), Object::Integer(1));
                }
            }
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::SubmitForm(spec)) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"SubmitForm")));
            // §13.3's minimum conformant object: the Filespec DICTIONARY
            // with `/FS /URL`, never a bare string. A bare string is a
            // FILE-SYSTEM PATH by §7.11.2 and the standard states no reader
            // rule for one here (`SF-A1`).
            let mut f = Dict::new();
            f.insert(Name::from(b"Type"), Object::Name(Name::from(b"Filespec")));
            f.insert(Name::from(b"FS"), Object::Name(Name::from(b"URL")));
            f.insert(
                Name::from(b"F"),
                Object::String(spec.url.clone().into_bytes()),
            );
            a.insert(Name::from(b"F"), Object::Dict(f));
            match &spec.scope {
                SubmitScope::All => {}
                SubmitScope::Only(names) | SubmitScope::Except(names) => {
                    a.insert(Name::from(b"Fields"), fqn_array(names));
                }
            }
            // `/Flags` is written EXPLICITLY even when it is 0. Table 236
            // defaults it to 0, and 0 means FDF-by-POST -- a decision the
            // standard makes, not an absence of one. Writing it says which
            // payload was chosen instead of leaving a reader to infer it.
            a.insert(
                Name::from(b"Flags"),
                Object::Integer(i64::from(submit_flag_word(spec))),
            );
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::GoToPage { page_index, view }) => {
            // Resolved here rather than earlier so the failure path is a
            // plain `?`. Nothing has been written yet -- the single
            // `commit` is below the match -- so returning from inside it
            // still leaves the document untouched.
            let pages = pages_in(core)?;
            let count = pages.len();
            let page = pages
                .get(*page_index)
                .ok_or(FormEditError::PageOutOfRange {
                    index: *page_index,
                    count,
                })?;
            let (page_id, crop, view) = (page.id, page.crop_box, *view);
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"GoTo")));
            // Table 151: `page` is an INDIRECT REFERENCE to a page object.
            // That is what makes the destination survive a reorder without
            // anything having to rewrite it.
            let mut d = vec![Object::Reference(page_id)];
            match view {
                PageView::WholePage => d.push(Object::Name(Name::from(b"Fit"))),
                PageView::FullWidth => {
                    d.push(Object::Name(Name::from(b"FitH")));
                    d.push(Object::Real(crop.ury));
                }
                PageView::TopLeft => {
                    d.push(Object::Name(Name::from(b"XYZ")));
                    d.push(Object::Real(crop.llx));
                    d.push(Object::Real(crop.ury));
                    // `null` zoom = "retain unchanged" (Table 151). Note
                    // the 0-means-null equivalence is stated ONLY for zoom,
                    // never for left/top, so the two coordinates above are
                    // literal even when they are 0.
                    d.push(Object::Null);
                }
            }
            a.insert(Name::from(b"D"), Object::Array(d));
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::SetHidden { targets, hidden }) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"Hide")));
            // Table 210 permits a single reference, a single name string,
            // or an array of either. One target is written as a bare
            // string -- the form the clause states first and the form real
            // producers emit -- and several as an array. A one-element
            // array would be equally legal and needlessly unlike every
            // other file.
            let t = match targets.as_slice() {
                [one] => Object::String(encode_text_string(one)),
                many => fqn_array(many),
            };
            a.insert(Name::from(b"T"), t);
            // `/H` WRITTEN IN BOTH CASES. Its default is TRUE (hide),
            // so omitting it for the `false` case -- the "absent means
            // off" reflex -- would author a button that does the OPPOSITE
            // of its caption.
            a.insert(Name::from(b"H"), Object::Boolean(*hidden));
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::Named(named)) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"Named")));
            a.insert(
                Name::from(b"N"),
                Object::Name(Name::from(named.as_pdf_name())),
            );
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::Uri { uri }) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"URI")));
            // Table 206's `/URI` is a plain string, NOT a file
            // specification -- unlike a submit's `/F`, which is. Two
            // destinations, two encodings, in adjacent clauses.
            a.insert(Name::from(b"URI"), Object::String(uri.clone().into_bytes()));
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
    }

    // Computed BEFORE the commit, from the form as parsed above, so the
    // disclosure describes the same document the action was written into.
    let submit = match &action {
        Some(ButtonAction::SubmitForm(spec)) => Some(disclose_submit(&form, spec)),
        _ => None,
    };
    let hide = match &action {
        Some(ButtonAction::SetHidden { targets, hidden }) => {
            Some(disclose_hide(&form, targets, *hidden))
        }
        _ => None,
    };

    let objects = vec![ObjectWrite {
        id: widget.id,
        before: core.state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];
    apply::commit(
        host,
        Command {
            kind: CommandKind::SetButtonAction {
                removed: action.is_none(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );

    Ok(ButtonActionChange {
        name: fqn.to_owned(),
        replaced,
        applied: action,
        submit,
        hide,
    })
}

/// Compute [`HideDisclosure`] off the same parsed form the refusals used, so
/// it describes the document the action was written into rather than a
/// re-parse of it.
fn disclose_hide(
    form: &crate::forms::AcroForm,
    targets: &[String],
    hidden: bool,
) -> HideDisclosure {
    let mut widgets_affected = 0_usize;
    let mut targets_without_widgets = Vec::new();
    for name in targets {
        let count = form
            .fields
            .iter()
            .filter(|f| &f.fully_qualified_name == name)
            .map(|f| f.widgets.len())
            .sum::<usize>();
        if count == 0 {
            targets_without_widgets.push(name.clone());
        }
        widgets_affected = widgets_affected.saturating_add(count);
    }
    HideDisclosure {
        targets: targets.to_vec(),
        shows: !hidden,
        widgets_affected,
        targets_without_widgets,
    }
}
