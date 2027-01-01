//! Modelling one annotation dictionary, including its appearance selection.

use super::*;

/// Model one annotation dictionary into an [`Annotation`] (Table 164 +
/// §12.5.5 appearance selection).
pub(super) fn model_annotation<G: ObjectGraph + ?Sized>(
    graph: &G,
    id: Option<ObjId>,
    dict: &Dict,
    missing_as: MissingAppearanceState,
) -> Annotation {
    let subtype = graph
        .resolve(dict.get(b"Subtype").unwrap_or(&Object::Null))
        .as_name()
        .map(|n| n.as_bytes().to_vec())
        .unwrap_or_default();
    let is_popup = subtype == b"Popup";

    let rect = dict.get(b"Rect").and_then(|o| read_rect(graph, o));

    // §12.5.3: /F is an integer bitfield; default 0. A non-integer /F is
    // malformed — treated as 0 (no flags) rather than rejected.
    let flags = AnnotFlags(
        dict.get(b"F")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_int)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0),
    );

    let appearance = select_normal_appearance(graph, dict, missing_as);
    // `Pass 155.2`: the /Matrix of the SELECTED appearance, so the field
    // always describes the stream that will actually be painted rather than
    // whichever one `/AP` `/N` happens to name first.
    let appearance_matrix = match appearance {
        Appearance::Normal {
            stream_id: Some(id),
        } => graph
            .value(id)
            .and_then(|o| match graph.resolve(o) {
                Object::Stream(s) => s.dict.get(b"Matrix").map(|m| graph.resolve(m).clone()),
                _ => None,
            })
            .and_then(|m| {
                let arr = m.as_array()?;
                let n: Vec<f64> = arr
                    .iter()
                    .filter_map(|o| graph.resolve(o).as_number())
                    .collect();
                match n.as_slice() {
                    &[a, b, c, d, e, f] => Some([a, b, c, d, e, f]),
                    _ => None,
                }
            }),
        _ => None,
    };

    // `Pass 255.0` point geometry. Each is read whenever its key is present
    // and array-shaped, regardless of `/Subtype` — see the struct docs.
    // `/L` is the one with a fixed arity: four numbers or nothing. A
    // six-number `/L` is malformed and reads as `None` rather than as
    // "the first two points", which would be the model repairing the file.
    let vertices = dict
        .get(b"Vertices")
        .map(|o| graph.resolve(o))
        .filter(|o| o.as_array().is_some())
        .map(|o| crate::style::pairs_of(o, graph));
    let line = dict.get(b"L").and_then(|o| {
        let o = graph.resolve(o);
        let arity_ok = o.as_array().is_some_and(|items| items.len() == 4);
        match (arity_ok, crate::style::pairs_of(o, graph).as_slice()) {
            (true, &[a, b]) => Some([a, b]),
            _ => None,
        }
    });
    let ink_list = dict
        .get(b"InkList")
        .and_then(|o| crate::style::ink_strokes(graph.resolve(o), graph));

    // §8.11.3.3 /OC: a reference, or a membership dictionary in place.
    let (oc, oc_in_place) = oc_entry(graph, dict.get(b"OC"));

    // §7.9.2 text strings: `/Contents` and `/T` are text strings and may be
    // UTF-16BE with a BOM, so they go through the same decoder every other
    // text-string consumer in this crate uses rather than a second, private
    // lossy conversion that would disagree with it on non-Latin input.
    //
    // `/M` deliberately does NOT: it is "date or text string" and the
    // standard requires accepting any format, so it is surfaced verbatim.
    let text_of = |key: &[u8]| -> Option<String> {
        match graph.resolve(dict.get(key)?) {
            Object::String(bytes) => Some(pdfcer_fonts::textstring::decode_text_string(bytes).text),
            _ => None,
        }
    };
    // §12.5.2 Table 164: a number, 0.0-1.0. Out-of-range values are CLAMPED
    // rather than refused -- a producer writing 1.5 means "opaque", and
    // refusing to place the annotation over it would lose content to defend a
    // range check. Non-numeric is treated as absent.
    let constant_alpha = dict
        .get(b"CA")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_number)
        .map(|v| v.clamp(0.0, 1.0));
    // `/C` as raw components (Table 164). The LENGTH is the colour space, so
    // nothing is normalised, clamped or refused here -- see the field. A
    // non-numeric element is dropped, which shortens the array and is
    // therefore visible as the malformation it is rather than being silently
    // substituted with a zero.
    let color = match dict.get(b"C").map(|o| graph.resolve(o)) {
        Some(Object::Array(items)) => Some(
            items
                .iter()
                .filter_map(|o| graph.resolve(o).as_number())
                .collect(),
        ),
        _ => None,
    };
    // `/Name`, raw. §12.5.6.4's icon set is open ("Additional names may be
    // supported as well"), so a producer's own name reaches the caller
    // unmangled.
    let icon = match dict.get(b"Name").map(|o| graph.resolve(o)) {
        Some(Object::Name(n)) => Some(n.as_bytes().to_vec()),
        _ => None,
    };
    // §12.5.6.3. BOTH ARE TEXT STRINGS, not names -- so they decode through
    // §7.9.2 like any other text string, which matters because a producer
    // may emit UTF-16BE and a byte comparison against "Accepted" would then
    // silently miss. `text_of` is the same decoder `/Contents` uses.
    let state = text_of(b"State");
    let state_model = text_of(b"StateModel");
    let contents = text_of(b"Contents");
    let title = text_of(b"T");
    let mod_date = text_of(b"M");

    // §12.5.6.2 Table 170 reply/grouping structure. Read for EVERY subtype,
    // not only markup ones, for the same reason `/T` is: an absent key is
    // `None`, which is exactly the truth, and a type-gated reader would make
    // the model silently disagree with a file that carries the key anyway.
    //
    // All three are taken as REFERENCES rather than resolved dictionaries.
    // Deletion needs identity (is THIS the object my `/IRT` names?), and a
    // resolved copy cannot answer that; a `/Popup` written as a direct
    // dictionary — illegal, since Table 164 dictionaries are indirect
    // objects — yields `None` and is therefore reported as "no companion"
    // rather than as a companion nothing can address.
    let popup = dict.get(b"Popup").and_then(Object::as_reference);
    let in_reply_to = dict.get(b"IRT").and_then(Object::as_reference);
    let reply_type = graph
        .resolve(dict.get(b"RT").unwrap_or(&Object::Null))
        .as_name()
        .map(|n| match n.as_bytes() {
            b"R" => ReplyType::Reply,
            b"Group" => ReplyType::Group,
            other => ReplyType::Other(other.to_vec()),
        });

    // `/RC` (Table 170) may be a text string or a text stream (§7.9.3); a
    // stream is always indirect, so its id is kept and decoded on request by
    // `rich_text_in`, which has the byte source this reader does not.
    let rich_contents = match dict.get(b"RC") {
        Some(o) => match graph.resolve(o) {
            Object::String(bytes) => Some(RichText::Inline(
                pdfcer_fonts::textstring::decode_text_string(bytes).text,
            )),
            Object::Stream(_) => o.as_reference().map(RichText::Stream),
            _ => None,
        },
        None => None,
    };
    let default_style = text_of(b"DS");

    // `/Open` (Table 172 / Table 183). A non-boolean value reads as absent
    // rather than as `false`: the key is malformed, and reporting a
    // definite "the file said closed" from bytes that said no such thing
    // would be an invention — the same posture `/RT` takes one block up.
    let open = match dict.get(b"Open").map(|o| graph.resolve(o)) {
        Some(Object::Boolean(v)) => Some(*v),
        _ => None,
    };

    // `/A`'s `/S` type name (§12.5.2 Table 164). Resolved through the graph
    // because an action dictionary is routinely indirect, and taken as the
    // NAME only — see the field's documentation for why the parameters stay
    // out of the model.
    let action = dict
        .get(b"A")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict);
    let action_type = action
        .and_then(|a| a.get(b"S"))
        .and_then(Object::as_name)
        .map(|n| n.as_bytes().to_vec());
    // Presence only — the chain is walked document-wide by
    // `forms::scan_javascript`, never here. `/Next` may be one action or an
    // array of them; both spellings mean the same thing to this bool.
    let action_chains = action.is_some_and(|a| a.get(b"Next").is_some());

    Annotation {
        id,
        subtype,
        rect,
        flags,
        vertices,
        line,
        ink_list,
        constant_alpha,
        color,
        icon,
        state,
        state_model,
        appearance,
        appearance_matrix,
        is_popup,
        oc,
        oc_in_place,
        border_dash: crate::style::read_border_dash(graph, dict),
        contents,
        title,
        mod_date,
        popup,
        in_reply_to,
        reply_type,
        rich_contents,
        default_style,
        open,
        action_type,
        action_chains,
    }
}

/// Select the normal (`/N`) appearance per ISO 32000-1 §12.5.5 (Table 168
/// + the `/AS` state-selection rule).
///
/// Returns the full negative-result taxonomy ([`Appearance`]); it never
/// guesses and never synthesises (R43).
pub(super) fn select_normal_appearance<G: ObjectGraph + ?Sized>(
    graph: &G,
    annot: &Dict,
    missing_as: MissingAppearanceState,
) -> Appearance {
    select_ap_entry(graph, annot, b"N", missing_as)
}

/// Select the appearance under `/AP` entry `key` (`N`, `R` or `D`, Table
/// 168), by the same stream-or-`/AS`-subdictionary rule for all three.
pub(super) fn select_ap_entry<G: ObjectGraph + ?Sized>(
    graph: &G,
    annot: &Dict,
    key: &[u8],
    missing_as: MissingAppearanceState,
) -> Appearance {
    // /AP (Table 164) — a dictionary. Absent or non-dictionary ⇒ nothing
    // to paint.
    let Some(ap) = annot
        .get(b"AP")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
    else {
        return Appearance::None;
    };
    // /N (Table 168, Required). Absent ⇒ no normal appearance (R43
    // named-not-painted).
    let Some(n) = ap.get(key) else {
        return Appearance::None;
    };

    match graph.resolve(n) {
        // Form 1 — /N is a stream: that stream IS the normal appearance;
        // /AS is ignored (§12.5.5). Streams are indirect (§7.3.8.1), so
        // `n` is a reference and carries the cycle-guard identity.
        Object::Stream(_) => Appearance::Normal {
            stream_id: n.as_reference(),
        },
        // Form 2 — /N is a subdictionary keyed by appearance state; /AS
        // selects.
        Object::Dict(subdict) => {
            let state = annot
                .get(b"AS")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_name);
            select_state(graph, subdict, state, missing_as)
        }
        // /N present but neither stream nor dictionary (malformed). Under
        // R43 there is no usable appearance; named-not-painted.
        _ => Appearance::None,
    }
}

/// Select one stream from a `/N` appearance-state subdictionary using
/// `/AS` (§12.5.5, Table 164 `/AS` + NOTE 3).
pub(super) fn select_state<G: ObjectGraph + ?Sized>(
    graph: &G,
    subdict: &Dict,
    state: Option<&Name>,
    missing_as: MissingAppearanceState,
) -> Appearance {
    match state {
        // /AS present: paint the sub-entry it names, or display nothing if
        // that state is absent (§12.5.5 NOTE 3).
        Some(state) => match subdict.get(state.as_bytes()) {
            Some(entry) => classify_state_entry(graph, entry),
            None => Appearance::StateUnresolved,
        },
        // /AS absent. §12.5.5: /AS is Required when /AP holds
        // subdictionaries, so this is malformed. The RAG's negative
        // result: the spec gives NO rule for choosing among entries, so
        // "display nothing" is the conservative extension of NOTE 3 —
        // pdfcer must NOT guess a first/On/Off key *by default*. Under
        // R169 the guesses are available, named, and opt-in (`AS-A1`).
        None => {
            let mut present = subdict.iter().filter(|(_, v)| !matches!(v, Object::Null));
            match (present.next(), present.next()) {
                // Empty subdictionary ⇒ nothing to paint.
                (None, _) => Appearance::None,
                // Exactly one entry ⇒ unambiguous: there is only one
                // possible appearance, so painting it is not "guessing
                // among alternatives" that the RAG forbids — there are no
                // alternatives. (The forbidden case is a *multi-entry*
                // subdictionary with no /AS.) The setting does NOT reach
                // this arm: there is nothing here to have a policy about.
                (Some((_, only)), None) => classify_state_entry(graph, only),
                // Two or more entries, no /AS ⇒ the one genuinely
                // undefined case, and the only one `missing_as` governs.
                // Whichever way it goes the annotation is still surfaced
                // as state-unresolved when nothing is painted, so the
                // count never depends on the setting.
                (Some((_, first)), Some(_)) => match missing_as {
                    MissingAppearanceState::PaintNothing => Appearance::StateUnresolved,
                    // "First" is the dictionary's own iteration order,
                    // which `Dict` preserves from the file — so this is
                    // the PRODUCER's first entry, not an alphabetical
                    // invention of pdfcer's.
                    MissingAppearanceState::FirstEntry => classify_state_entry(graph, first),
                    // The checkbox-shaped guess. `/Off` is Table 164's own
                    // conventional name for an unset widget state, and it
                    // is the state that misleads least if the guess is
                    // wrong. Absent ⇒ back to painting nothing rather than
                    // falling through to a second guess.
                    MissingAppearanceState::OffElseNothing => subdict
                        .get(b"Off")
                        .filter(|v| !matches!(v, Object::Null))
                        .map_or(Appearance::StateUnresolved, |entry| {
                            classify_state_entry(graph, entry)
                        }),
                },
            }
        }
    }
}

/// Classify one appearance-subdictionary entry: a stream is paintable, a
/// dangling/non-stream entry is not (R43 named-not-painted).
pub(super) fn classify_state_entry<G: ObjectGraph + ?Sized>(
    graph: &G,
    entry: &Object,
) -> Appearance {
    match graph.resolve(entry) {
        Object::Stream(_) => Appearance::Normal {
            stream_id: entry.as_reference(),
        },
        _ => Appearance::None,
    }
}

/// Read a `/Rect`-shaped array (four numbers, each possibly an indirect
/// reference per §7.3.10) and normalise it per §7.9.5.
///
/// Returns `None` when the value is not an array of four resolvable
/// numbers — a malformed `/Rect`, surfaced by the caller as a missing
/// placement target rather than repaired.
pub(super) fn read_rect<G: ObjectGraph + ?Sized>(graph: &G, obj: &Object) -> Option<Rect> {
    let array = graph.resolve(obj).as_array()?;
    let nums: Vec<f64> = array
        .iter()
        .filter_map(|o| graph.resolve(o).as_number())
        .collect();
    match nums.as_slice() {
        &[x1, y1, x2, y2] => Some(Rect::from_corners(x1, y1, x2, y2)),
        _ => None,
    }
}

/// An `/OC` value split as [`Annotation::oc`] and [`Annotation::oc_in_place`].
fn oc_entry<G: ObjectGraph + ?Sized>(
    graph: &G,
    oc: Option<&Object>,
) -> (Option<ObjId>, Option<Dict>) {
    match oc {
        Some(Object::Reference(id)) => (Some(*id), None),
        Some(Object::Dict(d)) if is_ocmd(graph, d) => (None, Some(d.clone())),
        _ => (None, None),
    }
}
