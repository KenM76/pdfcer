//! Line width, dash pattern and constant alpha: the model's [`Dash`], the
//! [`StrokeStyle`] request `pdfcer_core::edit::EditSession::set_object_stroke_style`
//! takes, and the prefix it wraps each object in.
//!
//! ISO 32000-2 §8.4.3.2 (`w`), §8.4.3.6 (`d`, the dash array and phase, both
//! in user space), §8.4.5 Table 58 (`/D`, `/CA`, `/ca`) and §11.6.4.4 (the
//! alpha constants).

use crate::stroke::Dash;
use pdfcer_model::object::Object;

use super::ImageSource;

use super::VectorEditError;
use pdfcer_model::writer::content::emit_number;

/// The unit a [`StrokeStyle`]'s `width` and `dash` lengths are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StrokeUnits {
    /// Each path's own user space, as [`PathObject::line_width`](crate::decompose::PathObject::line_width) and
    /// [`PathObject::dash`](crate::decompose::PathObject::dash) report them. One value means different page
    /// lengths on paths under different CTM scales.
    #[default]
    UserSpace,
    /// Points of default user space. Each path's value is divided by its
    /// [`PathObject::stroke_scale`](crate::decompose::PathObject::stroke_scale) before it is written, so "5 pt" strokes
    /// 5 pt on every path of a selection, and reads back through
    /// [`PathObject::line_width_pt`](crate::decompose::PathObject::line_width_pt) and [`PathObject::dash_pt`](crate::decompose::PathObject::dash_pt).
    Page,
}

/// What `pdfcer_core::edit::EditSession::set_object_stroke_style` sets. `None`
/// leaves that parameter as the object already paints it.
///
/// `width` and `dash` are in [`Self::units`]. The alphas are constant
/// opacities in `0.0..=1.0`, replacing (not multiplying) the ones in force.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StrokeStyle {
    /// Line width, `>= 0`; `0` is the thinnest line the device can draw.
    pub width: Option<f64>,
    /// Dash pattern; [`Dash::default`] makes the stroke solid.
    pub dash: Option<Dash>,
    /// Stroking alpha (`/CA`).
    pub stroke_alpha: Option<f64>,
    /// Non-stroking (fill) alpha (`/ca`).
    pub fill_alpha: Option<f64>,
    /// The unit of `width` and `dash`; user space by default.
    pub units: StrokeUnits,
}

impl StrokeStyle {
    /// Whether nothing is set.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.width.is_none()
            && self.dash.is_none()
            && self.stroke_alpha.is_none()
            && self.fill_alpha.is_none()
    }

    /// Whether an `/ExtGState` is needed to express this.
    #[must_use]
    pub const fn sets_alpha(&self) -> bool {
        self.stroke_alpha.is_some() || self.fill_alpha.is_some()
    }

    /// Refuse a value the operators cannot carry.
    ///
    /// # Errors
    ///
    /// [`VectorEditError::InvalidStrokeStyle`] naming the first bad value.
    pub fn validate(&self) -> Result<(), VectorEditError> {
        let bad = |reason| Err(VectorEditError::InvalidStrokeStyle { reason });
        if self.width.is_some_and(|w| !w.is_finite() || w < 0.0) {
            return bad("the line width must be finite and nonnegative");
        }
        let alpha_ok = |a: Option<f64>| a.is_none_or(|a| (0.0..=1.0).contains(&a));
        if !alpha_ok(self.stroke_alpha) || !alpha_ok(self.fill_alpha) {
            return bad("an alpha must be between 0 and 1");
        }
        self.dash
            .as_ref()
            .map_or(Ok(()), Dash::check)
            .map_err(|reason| VectorEditError::InvalidStrokeStyle { reason })
    }

    /// This style with `width` and `dash` in the user space of a path whose
    /// [`PathObject::stroke_scale`] is `scale`. Unchanged for
    /// [`StrokeUnits::UserSpace`].
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit verbs
    pub fn in_user_space(&self, scale: f64) -> Self {
        if self.units == StrokeUnits::UserSpace {
            return self.clone();
        }
        Self {
            width: self.width.map(|w| w / scale),
            dash: self.dash.as_ref().map(|d| d.scaled(1.0 / scale)),
            units: StrokeUnits::UserSpace,
            ..self.clone()
        }
    }

    /// Whether this style changes how an image or form object paints. An
    /// image takes only the non-stroking alpha (§11.6.4.4: `Do` on an image
    /// is a non-stroking operation); a form takes either alpha as the
    /// starting state of its content. Width and dash never reach either.
    #[must_use]
    pub const fn fades(&self, source: ImageSource) -> bool {
        match source {
            ImageSource::Form => self.sets_alpha(),
            ImageSource::Inline | ImageSource::XObject => self.fill_alpha.is_some(),
        }
    }

    /// The `/ExtGState` dictionary for the alphas (§8.4.5 Table 58).
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit verbs
    pub fn ext_gstate(&self) -> pdfcer_model::object::Dict {
        use pdfcer_model::object::{Dict, Name};
        let mut d = Dict::new();
        d.insert(Name::from(b"Type"), Object::Name(Name::from(b"ExtGState")));
        if let Some(a) = self.stroke_alpha {
            d.insert(Name::from(b"CA"), Object::Real(a));
        }
        if let Some(a) = self.fill_alpha {
            d.insert(Name::from(b"ca"), Object::Real(a));
        }
        d
    }

    /// The prefix for an image or form object: only the alphas' `gs`, so a
    /// form's own content never inherits the width or dash.
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit verbs
    pub fn alpha_prefix(gs_name: Option<&[u8]>) -> Vec<u8> {
        Self::default().prefix(gs_name)
    }

    /// The operators to put inside the object's `q`, with `gs_name` the
    /// resource name the alphas were bound under.
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit verbs
    pub fn prefix(&self, gs_name: Option<&[u8]>) -> Vec<u8> {
        let mut out = b"q ".to_vec();
        if let Some(w) = self.width {
            emit_number(&mut out, w);
            out.extend_from_slice(b" w ");
        }
        if let Some(d) = &self.dash {
            d.emit(&mut out);
        }
        if let Some(name) = gs_name {
            out.push(b'/');
            out.extend_from_slice(name);
            out.extend_from_slice(b" gs ");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_spells_each_operator() {
        let s = StrokeStyle {
            width: Some(2.5),
            dash: Some(Dash::new(vec![3.0, 1.0], 0.5)),
            ..StrokeStyle::default()
        };
        assert_eq!(s.prefix(Some(b"GS1")), b"q 2.5 w [3 1] 0.5 d /GS1 gs ");
        assert_eq!(StrokeStyle::default().prefix(None), b"q ");
    }

    #[test]
    fn bad_values_are_refused() {
        let all_zero = StrokeStyle {
            dash: Some(Dash::new(vec![0.0, 0.0], 0.0)),
            ..StrokeStyle::default()
        };
        assert!(all_zero.validate().is_err());
        let alpha = StrokeStyle {
            fill_alpha: Some(1.5),
            ..StrokeStyle::default()
        };
        assert!(alpha.validate().is_err());
        let width = StrokeStyle {
            width: Some(f64::NAN),
            ..StrokeStyle::default()
        };
        assert!(width.validate().is_err());
        let solid = StrokeStyle {
            dash: Some(Dash::default()),
            ..StrokeStyle::default()
        };
        assert!(solid.validate().is_ok());
    }
}
