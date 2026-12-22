//! Replace Text authoring and the review-state reply chain.

use pdfcer_annot::annot::{AnnotFlags, Annotation, page_annotations};
use pdfcer_forms::annot_author::{
    self, AppearanceOptions, CaretSpec, MarkupSpec, Quad, TextMarkupKind,
};
use pdfcer_forms::verbs::markup_author::{
    MarkupAuthorFault, MarkupAuthorHost, MarkupAuthorOptions, stage_authored_icon,
    validate_geometry,
};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::commit;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::{AnnotKind, CommandKind};
use pdfcer_session::session::SessionCore;

use crate::annot_review::ReplaceTextAdded;

/// Author a Replace Text edit: a `/Caret` at `caret.rect` and a `/StrikeOut`
/// over `struck`, grouped (ISO 32000-1 §12.5.6.2, Table 170) so a reader
/// shows, moves and deletes them as one comment, as one undo entry.
///
/// The caret is the group's primary and carries `options.note` and
/// `/IT /Replace`; the strikeout is subordinate (`/IRT` to the caret,
/// `/RT /Group`, `/IT /StrikeOutTextEdit`, no note). Both use `caret.color`
/// and `options.opacity`. The caller has validated `options` and wraps the
/// call in any layer marking.
///
/// # Errors
///
/// [`MarkupAuthorFault::EmptyGeometry`] when `struck` is empty, then the page
/// target, allocation and `/Annots` faults; all fire before any commit.
pub fn add_replace_text<H: MarkupAuthorHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    caret: &CaretSpec,
    struck: &[Quad],
    options: &MarkupAuthorOptions<'_>,
) -> Result<ReplaceTextAdded, MarkupAuthorFault> {
    let strike_spec = replace_text_strike_spec(caret, struck);
    validate_geometry(&strike_spec)?;
    let order = host.quad_point_order();
    let core = host.core_mut();
    let (slots, page_id) = pdfcer_annot::verbs::annotation_author_target(core, page_index)?;
    let staged = stage_authored_icon(core, annot_author::caret(caret), page_id, options)?;
    let (caret_id, mut caret_annot) = (staged.annot_id, staged.annot);
    caret_annot.insert(Name::from(b"IT"), Object::Name(Name::from(b"Replace")));

    let (strike_id, strike_write, strike_ap_write) =
        stage_strike_out(core, &strike_spec, order, page_id, caret_id, options)?;
    let mut objects = vec![
        staged.ap_write,
        written(caret_id, Object::Dict(caret_annot)),
        strike_ap_write,
        strike_write,
    ];
    objects.append(&mut pdfcer_annot::verbs::annots_append(
        core,
        page_id,
        &[caret_id, strike_id],
        &slots,
    )?);
    commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: AnnotKind::ReplaceText,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(ReplaceTextAdded {
        caret_id,
        strike_out_id: strike_id,
    })
}

/// The `/StrikeOut` spec [`add_replace_text`] draws over `struck`, exposed so
/// a caller can validate it before opening a layer-marking scope.
#[must_use]
pub fn replace_text_strike_spec(caret: &CaretSpec, struck: &[Quad]) -> MarkupSpec {
    MarkupSpec::TextMarkup {
        kind: TextMarkupKind::StrikeOut,
        quads: struck.to_vec(),
        color: caret.color,
    }
}

/// Allocate and build the subordinate strikeout; returns its id, its write
/// and its appearance stream's write.
fn stage_strike_out(
    core: &mut SessionCore,
    spec: &MarkupSpec,
    order: pdfcer_annot::options::QuadPointOrder,
    page_id: ObjId,
    caret_id: ObjId,
    options: &MarkupAuthorOptions<'_>,
) -> Result<(ObjId, ObjectWrite, ObjectWrite), MarkupAuthorFault> {
    let strike =
        annot_author::build_appearance_opts(spec, &AppearanceOptions::new(order, None, false));
    let ap_id = alloc(core)?;
    let id = alloc(core)?;
    let mut ap_dict = strike.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(strike.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let data_span = core.stage_bytes(&strike.ap_content);
    let mut annot = strike.annot;
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));
    annot.insert(
        Name::from(b"F"),
        Object::Integer(i64::from(AnnotFlags::PRINT)),
    );
    if let Some(alpha) = options.opacity {
        annot.insert(Name::from(b"CA"), Object::Real(alpha));
    }
    annot.insert(Name::from(b"IRT"), Object::Reference(caret_id));
    annot.insert(Name::from(b"RT"), Object::Name(Name::from(b"Group")));
    annot.insert(
        Name::from(b"IT"),
        Object::Name(Name::from(b"StrikeOutTextEdit")),
    );
    let ap_write = written(
        ap_id,
        Object::Stream(Stream {
            dict: ap_dict,
            data_span,
        }),
    );
    Ok((id, written(id, Object::Dict(annot)), ap_write))
}

fn alloc(core: &mut SessionCore) -> Result<ObjId, MarkupAuthorFault> {
    let number = core
        .alloc_number()
        .ok_or(pdfcer_annot::verbs::AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

fn written(id: ObjId, after: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: None,
        after: Some(after),
    }
}

/// The annotation a new state by `author` must reply to, and how many of that
/// author's states already hang off `target` (ISO 32000-1 §12.5.6.3: "in reply
/// to the previous reply for a given user").
///
/// Returns `target` itself when the author has no state on it yet. The walk is
/// depth-bounded so a malformed `/IRT` cycle terminates.
#[must_use]
pub fn deepest_state_for_author(core: &SessionCore, target: ObjId, author: &str) -> (ObjId, usize) {
    const MAX_CHAIN: usize = 64;
    let Ok(slots) = page_slots(core) else {
        return (target, 0);
    };
    // Every annotation on every page: the chain is page-bound by `/IRT`'s own
    // rule, but reading them all is robust to a file that broke that rule.
    let all: Vec<Annotation> = slots
        .iter()
        .flat_map(|slot| page_annotations(core, slot.id))
        .collect();

    let mut current = target;
    let mut depth = 0usize;
    loop {
        let next = all.iter().find(|a| {
            a.in_reply_to == Some(current)
                && a.state.is_some()
                && a.title.as_deref() == Some(author)
        });
        match next {
            Some(a) if depth < MAX_CHAIN => {
                let Some(id) = a.id else { break };
                current = id;
                depth = depth.saturating_add(1);
            }
            _ => break,
        }
    }
    (current, depth)
}
