//! The session facts the 3D poster verb in `pdfcer_threed::verbs` needs that
//! live in core: image staging and the placeholder frame the annotation author
//! draws.

use crate::annot_author::{self, Color};
use crate::edit::{EditError, EditSession, ObjectWrite};
use crate::image_import::ImportedImage;
use crate::page_tree::Rect;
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
}
