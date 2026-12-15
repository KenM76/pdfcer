//! Choice-field option values and their ordering helpers (ISO 32000-1 §12.7.4.4).

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::Object;

/// A choice field's `/Opt` array (§12.7.4.4).
///
/// An element is a bare `(Display)` string when export and display coincide,
/// or `[(export) (display)]` when they differ. Writing the short form where
/// it applies keeps the file the shape a hand-written one would be rather
/// than uniformly verbose.
///
/// # Shared by creation and editing, deliberately
///
/// `add_choice_field` built this inline until `Pass 134.0` added a second
/// caller. Two builders of the same array is exactly the arrangement in which
/// a created field and an edited one come to disagree about the short form —
/// and the disagreement is invisible, because both files open and both
/// drop-downs read correctly. The Acrobat reference names the failure this
/// pair guards: collapsing export into display *"would silently break
/// forms"*, the document still opens and the SUBMITTED DATA is wrong.
pub fn choice_opt_array(options: &[ChoiceOption]) -> Object {
    Object::Array(
        options
            .iter()
            .map(|o| {
                if o.is_plain() {
                    Object::String(encode_text_string(&o.display))
                } else {
                    Object::Array(vec![
                        Object::String(encode_text_string(&o.export)),
                        Object::String(encode_text_string(&o.display)),
                    ])
                }
            })
            .collect(),
    )
}

/// One entry in a choice field's `/Opt` array: what the form SUBMITS and what
/// the operator SEES.
///
/// §12.7.4.4 lets an `/Opt` element be either a single text string (the two
/// coincide) or a two-element array `[(export) (display)]`. Keeping them as
/// separate fields here — rather than as one string with a convention — is
/// what stops the pair being collapsed by accident. The Acrobat reference
/// names that collapse as something that *"would silently break forms"*: the
/// document still opens, the drop-down still reads correctly, and the
/// submitted data is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceOption {
    /// The export value — what the form submits for this item.
    pub export: String,
    /// The display string — what the operator sees in the list.
    pub display: String,
}

impl ChoiceOption {
    /// An option whose export value and display string are the same.
    ///
    /// Emitted as a **bare string** rather than a one-element-repeated array,
    /// which is both what §12.7.4.4 intends and what keeps a round-tripped
    /// file byte-comparable with a hand-written one.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            export: text.clone(),
            display: text,
        }
    }

    /// An option whose submitted value differs from its label.
    #[must_use]
    pub fn new(export: impl Into<String>, display: impl Into<String>) -> Self {
        Self {
            export: export.into(),
            display: display.into(),
        }
    }

    /// Whether this option can be written as a bare string.
    #[doc(hidden)]
    pub fn is_plain(&self) -> bool {
        self.export == self.display
    }
}

/// The order `EditSession::add_choice_field` and `EditSession::edit_field`
/// put an `/Opt` list into when asked to sort it (`Pass 308.8`, request
/// `G026`).
///
/// # Exported because a shell had copied it
///
/// The comparator was a private `sort_by` inside `add_choice_field`, and
/// `edit_field`'s `sort_claim_unmet` gate tested the result with
/// `<[String]>::is_sorted`. Those agree — both are byte-lexicographic over the
/// decoded display string — **because they happen to be the same comparator,
/// not because anything held them together.** `pdfcer-gui` needed to sort a
/// list before sending it and had no choice but to copy the line.
///
/// ⇒ *Two independent implementations of one ordering will agree until one of
/// them is improved.* Make the placement sort case-insensitive, or
/// locale-aware, or fall back to `export` when `display` is empty, and the two
/// inside the engine move together while every copy outside it does not — at
/// which point a shell sorts a list, sends it, and is immediately told the
/// file claims something untrue about a list pdfcer itself would have sorted
/// the same way. No test on either side could catch that, because each side
/// stays internally consistent.
///
/// So the ordering is one exported function. A caller that sorts with this
/// cannot disagree with the gate that checks it.
///
/// # What the order IS, and why it is not more clever
///
/// Byte-lexicographic over the **display** string — `String`'s own `Ord`,
/// which is what `is_sorted` has always tested. Not case-insensitive, not
/// locale-aware: §12.7.4.4 says a reader *"shall display the options in the
/// order in which they occur in the Opt array"* and says nothing about how a
/// writer chooses that order, so any cleverness here would be pdfcer inventing
/// a collation and then having to keep it stable forever. If that changes it
/// changes **here**, once, and every caller moves with it.
#[must_use]
pub fn choice_option_order(a: &ChoiceOption, b: &ChoiceOption) -> std::cmp::Ordering {
    a.display.cmp(&b.display)
}

/// The first export value repeated in an `/Opt` list, or `None` when every
/// option exports something different (`Pass 308.9`, request `G027`).
///
/// # Exported for the reason the ordering was, one request later
///
/// `Pass 308.8` made [`choice_option_order`] public so a shell could not hold
/// a second opinion about it. The duplicate rule is the same shape and did not
/// move with it: the refusal shipped on both writing verbs
/// (`Pass 308.7`) and stayed private, so the shell that wanted to ASK before
/// sending still had to spell the rule itself — a `BTreeSet` over `export`,
/// independently written, agreeing by construction and not by contract.
///
/// # Why a shell asks at all, rather than letting the refusal do the work
///
/// Because an `EditError` reaching a generic funnel renders as a generic
/// sentence, and `pdfcer-gui` put the cost of that plainly:
///
/// > *A refusal that names nothing is, to the person holding the mouse,
/// > barely distinguishable from nothing happening.*
///
/// An operator looking at a thirty-row drop-down needs to know **which** export
/// repeated. So the predicate returns the offending value rather than a
/// `bool`: a caller can name it in its own words before committing, and
/// `EditSession::edit_field` refuses with the same fact if the caller does
/// not bother.
///
/// ⇒ *Exporting the PREDICATE closes this; exporting a prettier error would
/// not.* A predicate cannot go stale in a translation, and it is the same
/// rule rather than a second description of it.
///
/// # What counts as duplicate
///
/// Byte equality on `export`, and only on `export` — two options may share a
/// display string, which is why the sort is stable. The export is what a fill
/// resolves against and what the form submits; two options exporting the same
/// value make the second permanently unselectable, because the fill verb
/// resolves to the first match.
#[must_use]
pub fn duplicate_choice_export(options: &[ChoiceOption]) -> Option<&str> {
    let mut seen = std::collections::BTreeSet::new();
    options
        .iter()
        .find(|opt| !seen.insert(opt.export.as_str()))
        .map(|opt| opt.export.as_str())
}

/// Sort an `/Opt` list into [`choice_option_order`].
///
/// The convenience half of the export: a shell wanting to show the sorted
/// order before committing calls this rather than reimplementing the
/// comparator. Stable, so options sharing a display string keep the order the
/// caller gave them.
pub fn sort_choice_options(options: &mut [ChoiceOption]) {
    options.sort_by(choice_option_order);
}
