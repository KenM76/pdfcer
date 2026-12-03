//! The widget-appearance step of [`EditSession::convert_to_pdfa`]: every
//! widget left without `/AP /N` gets one (spec RAG
//! `pdfa__req__interactive.md` IA-12 at 1b, IA-7 at 2b/3b), disclosed as
//! inferred (rule 4).
//!
//! Runs after the variable-text regeneration, so what reaches it is a
//! button, a signature box, or a text/choice field the generator draws
//! nothing for (no value). Check boxes and push buttons get the artwork
//! pdfcer authors for its own buttons; a radio button whose on-state name is
//! unknown (no `/AS`, and not the field's only kid with a `/V`) is left,
//! because the name is the field's value and cannot be invented. Everything else gets an empty appearance, which draws what
//! pdfcer already drew for it: nothing.

use std::collections::HashMap;

use super::{CommandKind, EditError, EditSession, ObjectWrite, PendingWidgetEdit};
use crate::forms::{self, ButtonKind, FieldType, FieldValue};
use crate::object::{Dict, Name, ObjId, Object, Stream};
use crate::textstring::decode_text_string;

/// What one widget missing its appearance receives.
enum Fill {
    /// Check box or push button artwork; `on` is a check box's on state.
    Button {
        kind: ButtonKind,
        on: Option<Vec<u8>>,
    },
    /// An empty form XObject.
    Empty,
}

impl EditSession {
    /// Give every indirect widget with no `/AP /N` an appearance, each kind
    /// disclosed. A direct widget is first moved into an object of its own;
    /// a radio button with no on-state name is left and disclosed for the
    /// validation to report.
    pub(super) fn settle_pdfa_widgets(
        &mut self,
        report: &mut crate::preflight::PdfaConversionReport,
    ) -> Result<(), EditError> {
        self.promote_direct_widgets(report)?;
        let missing = self.widgets_missing_appearance()?;
        if missing.is_empty() {
            return Ok(());
        }
        let form = forms::parse_acroform(&self.graph());
        let owners: HashMap<ObjId, (&forms::Field, &forms::Widget)> = form
            .iter()
            .flat_map(|f| &f.fields)
            .flat_map(|f| f.widgets.iter().map(move |w| (w.id, (f, w))))
            .collect();
        let fonts = self.resolve_dr_fonts();
        let mut writes: Vec<ObjectWrite> = Vec::new();
        let (mut drawn, mut empty) = (0usize, 0usize);
        for id in missing {
            let owner = owners.get(&id).copied();
            match (Self::widget_fill(owner), owner) {
                (Some(Fill::Button { kind, on }), Some((field, widget))) => {
                    let caption = widget
                        .caption
                        .as_deref()
                        .map(|b| decode_text_string(b).text)
                        .unwrap_or_default();
                    let redrawn = self.redraw_button(
                        widget,
                        kind,
                        &PendingWidgetEdit::default(),
                        &caption,
                        (field.default_appearance.clone(), &fonts),
                    )?;
                    self.replace_foreign_button(id, on.as_deref(), redrawn, &mut writes)?;
                    Self::settle_button_state(id, on.as_deref(), field, &mut writes);
                    drawn += 1;
                }
                (Some(Fill::Empty | Fill::Button { .. }), _) => {
                    self.write_empty_appearance(id, owner.map(|(_, w)| w), &mut writes)?;
                    empty += 1;
                }
                (None, _) => report.disclosures.push(format!(
                    "Radio button {id} R has no appearance and no on-state name; it was left."
                )),
            }
        }
        self.commit_writes(CommandKind::ConvertToPdfa, writes);
        if drawn > 0 {
            report
                .steps
                .push(format!("Drew {drawn} check box or button appearance(s)."));
            report.disclosures.push(format!(
                "{drawn} button(s) had no appearance; pdfcer drew its own check box or \
                 button artwork for them, not the document author's."
            ));
        }
        if empty > 0 {
            report
                .steps
                .push(format!("Gave {empty} widget(s) an empty appearance."));
            report.disclosures.push(format!(
                "{empty} widget(s) (signature boxes, empty fields, widgets with no field) \
                 had no appearance; each now has an empty one, so it draws nothing, as before."
            ));
        }
        Ok(())
    }

    /// Move every direct widget with no `/AP /N` out of its page's `/Annots`
    /// into an object of its own, so the appearance step can write it.
    /// The array keeps its order; the move is reported.
    fn promote_direct_widgets(
        &mut self,
        report: &mut crate::preflight::PdfaConversionReport,
    ) -> Result<(), EditError> {
        let mut writes: Vec<ObjectWrite> = Vec::new();
        let mut moved = 0usize;
        let mut seen = std::collections::HashSet::new();
        for page in self.pages()? {
            let Some(Object::Dict(page_dict)) = self.value(page.id).cloned() else {
                continue;
            };
            let (holder, mut items) = match page_dict.get(b"Annots") {
                Some(Object::Reference(r)) if !seen.insert(*r) => continue,
                Some(Object::Reference(r)) => match self.value(*r) {
                    Some(Object::Array(a)) => (Some(*r), a.clone()),
                    _ => continue,
                },
                Some(Object::Array(a)) => (None, a.clone()),
                _ => continue,
            };
            let mut changed = false;
            for item in &mut items {
                let Object::Dict(d) = item else { continue };
                if self.name_of(d, b"Subtype").as_deref() != Some(b"Widget".as_slice())
                    || self.has_normal_appearance(d)
                {
                    continue;
                }
                let id = ObjId::new(self.alloc_number()?, 0);
                writes.push(ObjectWrite {
                    id,
                    before: None,
                    after: Some(Object::Dict(std::mem::take(d))),
                });
                *item = Object::Reference(id);
                changed = true;
                moved += 1;
            }
            if !changed {
                continue;
            }
            match holder {
                Some(id) => writes.push(self.write_of(id, Object::Array(items))),
                None => {
                    let mut updated = page_dict;
                    updated.insert(Name::from(b"Annots"), Object::Array(items));
                    writes.push(self.write_of(page.id, Object::Dict(updated)));
                }
            }
        }
        if moved > 0 {
            self.commit_writes(CommandKind::ConvertToPdfa, writes);
            report.steps.push(format!(
                "Moved {moved} widget(s) stored inline in a page's annotation list into objects of their own."
            ));
        }
        Ok(())
    }

    /// The indirect widgets on every page with no `/AP /N`.
    fn widgets_missing_appearance(&self) -> Result<Vec<ObjId>, EditError> {
        let mut out = Vec::new();
        for page in self.pages()? {
            for item in self.page_annots(page.id) {
                let Some(d) = self.deref(&item).and_then(Object::as_dict) else {
                    continue;
                };
                if self.name_of(d, b"Subtype").as_deref() != Some(b"Widget".as_slice())
                    || self.has_normal_appearance(d)
                {
                    continue;
                }
                if let Some(id) = item.as_reference().filter(|id| !out.contains(id)) {
                    out.push(id);
                }
            }
        }
        Ok(out)
    }

    fn has_normal_appearance(&self, d: &Dict) -> bool {
        d.get(b"AP")
            .and_then(|o| self.deref(o))
            .and_then(Object::as_dict)
            .and_then(|ap| ap.get(b"N"))
            .and_then(|n| self.deref(n))
            .is_some_and(|n| matches!(n, Object::Stream(_) | Object::Dict(_)))
    }

    /// `None` for a radio button whose on-state name is unknown.
    fn widget_fill(owner: Option<(&forms::Field, &forms::Widget)>) -> Option<Fill> {
        let Some((field, widget)) = owner else {
            return Some(Fill::Empty);
        };
        if field.field_type != Some(FieldType::Button) {
            return Some(Fill::Empty);
        }
        let named_on = widget
            .appearance_state
            .clone()
            .filter(|s| s.as_slice() != b"Off");
        match field.button_kind {
            Some(ButtonKind::Push) => Some(Fill::Button {
                kind: ButtonKind::Push,
                on: None,
            }),
            // §12.7.4.2.3 suggests `Yes` as a check box's on state.
            Some(ButtonKind::Check) => {
                let from_value = match &field.value {
                    FieldValue::Name(v) if v.as_slice() != b"Off" => Some(v.clone()),
                    _ => None,
                };
                Some(Fill::Button {
                    kind: ButtonKind::Check,
                    on: Some(named_on.or(from_value).unwrap_or_else(|| b"Yes".to_vec())),
                })
            }
            // §12.7.4.2.4: the parent's `/V` is the on-state name of the
            // selected kid, so a lone kid's name is `/V` when it is not `Off`.
            Some(ButtonKind::Radio) => named_on
                .or_else(|| match &field.value {
                    FieldValue::Name(v) if field.widgets.len() == 1 && v.as_slice() != b"Off" => {
                        Some(v.clone())
                    }
                    _ => None,
                })
                .map(|on| Fill::Button {
                    kind: ButtonKind::Radio,
                    on: Some(on),
                }),
            None => Some(Fill::Empty),
        }
    }

    /// Point the staged widget write's `/AS` at a state its new `/AP /N`
    /// has: the on state when `/V` selects it, else `Off`. A push button's
    /// single stream becomes a one-state dictionary (IA-9).
    fn settle_button_state(
        id: ObjId,
        on: Option<&[u8]>,
        field: &forms::Field,
        writes: &mut [ObjectWrite],
    ) {
        let Some(Object::Dict(w)) = writes
            .iter_mut()
            .find(|w| w.id == id)
            .and_then(|w| w.after.as_mut())
        else {
            return;
        };
        let state: Vec<u8> = match on {
            Some(on) if matches!(&field.value, FieldValue::Name(v) if v.as_slice() == on) => {
                on.to_vec()
            }
            Some(_) => b"Off".to_vec(),
            None => w
                .get(b"AS")
                .and_then(Object::as_name)
                .map_or_else(|| b"Off".to_vec(), |n| n.as_bytes().to_vec()),
        };
        if on.is_none()
            && let Some(Object::Dict(mut ap)) = w.get(b"AP").cloned()
            && let Some(single) = ap.remove(b"N")
        {
            let mut states = Dict::default();
            states.insert(Name(state.clone()), single);
            ap.insert(Name::from(b"N"), Object::Dict(states));
            w.insert(Name::from(b"AP"), Object::Dict(ap));
        }
        w.insert(Name::from(b"AS"), Object::Name(Name(state)));
    }

    /// Stage an empty form XObject the size of the widget as its `/AP /N`.
    fn write_empty_appearance(
        &mut self,
        id: ObjId,
        widget: Option<&forms::Widget>,
        writes: &mut Vec<ObjectWrite>,
    ) -> Result<(), EditError> {
        let Some(Object::Dict(dict)) = self.value(id) else {
            return Ok(());
        };
        let mut updated = dict.clone();
        let (w, h) = widget
            .and_then(|w| w.rect)
            .map_or((0.0, 0.0), |r| (r.width(), r.height()));
        let ap_id = ObjId::new(self.alloc_number()?, 0);
        let mut xobject = Dict::default();
        xobject.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
        xobject.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Form")));
        xobject.insert(
            Name::from(b"BBox"),
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Real(w),
                Object::Real(h),
            ]),
        );
        xobject.insert(Name::from(b"Length"), Object::Integer(0));
        let data_span = self.stage_bytes(&[]);
        writes.push(ObjectWrite {
            id: ap_id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: xobject,
                data_span,
            })),
        });
        let mut ap = Dict::default();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        updated.insert(Name::from(b"AP"), Object::Dict(ap));
        writes.push(ObjectWrite {
            id,
            before: self.core.state.get(&id).cloned(),
            after: Some(Object::Dict(updated)),
        });
        Ok(())
    }
}
