//! The decomposition and geometry types the checks walk, under one path.

pub(crate) use pdfcer_geom::geometry::{Bounds, Matrix};
pub(crate) use pdfcer_vector::decompose::{
    ImageObject, ImageSource, PageObjects, VectorObject, decompose_page,
};
