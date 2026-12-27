//! The session facts the 3D verbs in `pdfcer_threed::verbs` need that live
//! in core: the placeholder frame the annotation author draws and the layer
//! marking of an added annotation.

use crate::edit::{EditError, EditSession, ObjectWrite};
use pdfcer_forms::annot_author::{self, AuthoredTextAnnot, Color};
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;
use pdfcer_threed::verbs::{FittedPoster, ThreeDHost};

impl ThreeDHost for EditSession {
    type Error = EditError;

    fn fitted_poster(
        &mut self,
        rect: Rect,
        image: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<FittedPoster, EditError> {
        let mut authored = annot_author::three_d_placeholder(rect, Color::Gray(0.0));
        let image_id = self.attach_fitted_image(&mut authored, image, objects)?;
        Ok(FittedPoster {
            image_id,
            ap_dict: authored.ap_dict,
            ap_content: authored.ap_content,
        })
    }

    fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        crate::edit::content_mark::on_layer_if(self, page_index, layer, add)
    }
}

impl EditSession {
    /// Stage `img` as an image XObject and make `authored`'s appearance draw
    /// it as `/Poster`, fitted inside `authored.rect`. Returns the image id.
    pub(in crate::edit) fn attach_fitted_image(
        &mut self,
        authored: &mut AuthoredTextAnnot,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, EditError> {
        Ok(pdfcer_threed::verbs::attach_fitted_image(
            &mut self.core,
            authored,
            img,
            objects,
        )?)
    }
}
