//! Optional content (layers, §8.11): `pdfcer_attach::layers`, plus
//! [`group_in_use`], which needs core's OCR layer reader.

pub use crate::ocr::group::group_in_use;
pub use pdfcer_attach::layers::*;
