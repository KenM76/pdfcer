//! Planning and writing a widget's free turn (§12.5.5): the appearance
//! `/Matrix` composition, the `/Rect` bound and the copy of a shared stream.

use pdfcer_annot::verbs::geometry::transformed_box_bound;
use pdfcer_annot::widget_frame::{
    appearance_streams_of, is_rotation, read_matrix, read_rect_array,
};
use pdfcer_geom::geometry::Matrix;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::FormEditError;
use super::turn::{matrix_object, snap};
use crate::forms;

/// One appearance stream of the turning widget and where the turn puts it.
pub struct Turned {
    id: ObjId,
    stream: Stream,
    placed: Matrix,
    bbox: [f64; 4],
}

impl Turned {
    /// The stream's `/BBox` and the matrix that places it after the turn,
    /// for bounding the turned artwork.
    #[must_use]
    pub fn frame(&self) -> ([f64; 4], Matrix) {
        (self.bbox, self.placed)
    }
}

/// The scale and shift taking `bound` onto `rect`, `None` when either is
/// degenerate.
fn fit(bound: [f64; 4], rect: Rect) -> Option<Matrix> {
    let sx = rect.width() / (bound[2] - bound[0]);
    let sy = rect.height() / (bound[3] - bound[1]);
    (sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0).then(|| {
        Matrix::new(
            sx,
            0.0,
            0.0,
            sy,
            rect.llx - sx * bound[0],
            rect.lly - sy * bound[1],
        )
    })
}

fn appearance_stream_ids(core: &SessionCore, widget_id: ObjId) -> Vec<ObjId> {
    match core.value(widget_id) {
        Some(Object::Dict(dict)) => appearance_streams_of(core.view().graph(), dict),
        _ => Vec::new(),
    }
}

/// Appearance stream ids this widget shares with another form widget.
fn shared_appearance_ids(core: &SessionCore, widget_id: ObjId) -> Vec<ObjId> {
    let mine = appearance_stream_ids(core, widget_id);
    let Some(form) = forms::parse_acroform(core.view().graph()) else {
        return Vec::new();
    };
    let mut shared = Vec::new();
    for other in form.fields.iter().flat_map(|f| &f.widgets) {
        if other.id == widget_id {
            continue;
        }
        for id in appearance_stream_ids(core, other.id) {
            if mine.contains(&id) && !shared.contains(&id) {
                shared.push(id);
            }
        }
    }
    shared
}

/// Every appearance stream of `widget` with the placement `turn` gives it.
///
/// # Errors
///
/// [`FormEditError::WidgetTurnNeedsAppearance`] when no stream can turn;
/// [`FormEditError::WidgetTurnSharedAppearance`] when a shared stream would
/// need copying in an encrypted file.
pub fn plan_turn(
    core: &SessionCore,
    widget: &forms::Widget,
    rect: Rect,
    turn: Matrix,
    fqn: &str,
    index: usize,
) -> Result<Vec<Turned>, FormEditError> {
    let view = core.view();
    let graph = view.graph();
    let mut plan = Vec::new();
    for id in appearance_stream_ids(core, widget.id) {
        let Some(Object::Stream(stream)) = core.value(id) else {
            continue;
        };
        let Some(bbox) = stream
            .dict
            .get(b"BBox")
            .and_then(|o| read_rect_array(graph, o))
        else {
            continue;
        };
        let m = read_matrix(graph, &stream.dict);
        let Some(a) = transformed_box_bound(bbox, m).and_then(|b| fit(b, rect)) else {
            continue;
        };
        plan.push(Turned {
            id,
            stream: stream.clone(),
            placed: m.post_concat(a).post_concat(turn),
            bbox,
        });
    }
    if plan.is_empty() {
        return Err(FormEditError::WidgetTurnNeedsAppearance {
            name: fqn.to_owned(),
            index,
        });
    }
    let shared = shared_appearance_ids(core, widget.id);
    if core.base.encryption().is_some() && plan.iter().any(|t| shared.contains(&t.id)) {
        return Err(FormEditError::WidgetTurnSharedAppearance {
            name: fqn.to_owned(),
            index,
        });
    }
    Ok(plan)
}

/// The writes that turn `widget`: each stream's `/Matrix` (a shared one
/// copied first), the widget's new `/Rect` and, after a copy, its `/AP`.
/// Pushes the disclosures for a copy and for a non-uniform fit.
///
/// # Errors
///
/// [`FormEditError::ObjectNumbersExhausted`], and
/// [`FormEditError::NotADictionary`] when the widget is not a dictionary.
pub fn write_turn(
    core: &mut SessionCore,
    widget: &forms::Widget,
    plan: Vec<Turned>,
    rect_after: Rect,
    disclosures: &mut Vec<String>,
) -> Result<Vec<ObjectWrite>, FormEditError> {
    let shared = shared_appearance_ids(core, widget.id);
    let mut objects = Vec::new();
    let mut renamed: Vec<(ObjId, ObjId)> = Vec::new();
    let mut skewed = false;
    for t in plan {
        let lin = Matrix::new(t.placed.a, t.placed.b, t.placed.c, t.placed.d, 0.0, 0.0);
        skewed |= !is_rotation(lin);
        let m = [snap(lin.a), snap(lin.b), snap(lin.c), snap(lin.d), 0.0, 0.0];
        let mut stream = t.stream;
        if m == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
            stream.dict.remove(b"Matrix");
        } else {
            stream.dict.insert(Name::from(b"Matrix"), matrix_object(m));
        }
        let id = if shared.contains(&t.id) {
            let number = core
                .alloc_number()
                .ok_or(FormEditError::ObjectNumbersExhausted)?;
            let fresh = ObjId::new(number, 0);
            renamed.push((t.id, fresh));
            fresh
        } else {
            t.id
        };
        objects.push(ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(Object::Stream(stream)),
        });
    }
    let Some(Object::Dict(dict)) = core.value(widget.id) else {
        return Err(FormEditError::NotADictionary {
            id: widget.id,
            key: "Rect",
        });
    };
    let mut updated = dict.clone();
    updated.insert(Name::from(b"Rect"), rect_object(rect_after));
    if !renamed.is_empty() {
        let ap = core.deref_dict(updated.get(b"AP")).unwrap_or_default();
        updated.insert(
            Name::from(b"AP"),
            Object::Dict(repoint(core, &ap, &renamed)),
        );
        disclosures.push(format!(
            "{} appearance stream(s) were shared with another widget; this widget now has \
             its own copy, so the other one does not turn",
            renamed.len()
        ));
    }
    if skewed {
        disclosures.push(
            "this appearance was fitted to its box by a non-uniform scale; it is turned \
             exactly, but a later pdfcer redraw (a fill or a restyle) will draw it upright"
                .to_owned(),
        );
    }
    objects.push(ObjectWrite {
        id: widget.id,
        before: core.state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    Ok(objects)
}

fn rect_object(r: Rect) -> Object {
    Object::Array([r.llx, r.lly, r.urx, r.ury].map(Object::Real).to_vec())
}

/// `ap` with every reference to a renamed stream pointed at its copy.
fn repoint(core: &SessionCore, ap: &Dict, renamed: &[(ObjId, ObjId)]) -> Dict {
    let swap = |o: &Object| match o {
        Object::Reference(id) => renamed
            .iter()
            .find(|(old, _)| old == id)
            .map_or_else(|| o.clone(), |(_, new)| Object::Reference(*new)),
        _ => o.clone(),
    };
    let view = core.view();
    let graph = view.graph();
    let mut out = Dict::new();
    for (key, value) in ap.iter() {
        let next = match graph.resolve(value) {
            Object::Dict(states) => {
                let mut d = Dict::new();
                for (k, v) in states.iter() {
                    d.insert(k.clone(), swap(v));
                }
                Object::Dict(d)
            }
            _ => swap(value),
        };
        out.insert(key.clone(), next);
    }
    out
}
