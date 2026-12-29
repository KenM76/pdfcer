//! The verbs must refuse, never panic, on hostile images: truncated or
//! missing sample data, absurd dimensions, a non-stream XObject, and the
//! truncated prefixes of a whole file.

use pdfcer_deskew::{
    DeskewEncoding, DeskewFault, DeskewHost, deskew_image_with, detect_image_skew, largest_image,
    upscale_image,
};
use pdfcer_model::document::Document;
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::page_tree::pages_in;
use pdfcer_model::span::ByteSpan;
use pdfcer_ocr::upscale::{Upscale, UpscaleFilter};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;
use pdfcer_vector::{ImageObject, Matrix, PageObjects, VectorObject, decompose_page};

/// A session that looks images up read-only and refuses every write.
struct Host(SessionCore);

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.0
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.0
    }
}

fn refused() -> DeskewFault {
    DeskewFault::Unsupported {
        reason: "test host".to_owned(),
    }
}

impl Host {
    fn objects(&self, page_index: usize) -> Result<(Dict, PageObjects), DeskewFault> {
        let view = self.0.view();
        let pages = pages_in(view.graph()).map_err(|_| refused())?;
        let page = pages.get(page_index).ok_or_else(refused)?;
        let model = decompose_page(&view, page, Matrix::IDENTITY).map_err(|_| refused())?;
        Ok(((*page.resources).clone(), model))
    }
}

impl DeskewHost for Host {
    type Error = DeskewFault;

    fn editable_placed_image(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<ImageObject, DeskewFault> {
        match self.objects(page_index)?.1.objects.get(object_index) {
            Some(VectorObject::Image(img)) => Ok(img.clone()),
            _ => Err(refused()),
        }
    }

    fn largest_page_image(&mut self, page_index: usize) -> Result<Option<usize>, DeskewFault> {
        Ok(pdfcer_deskew::largest_image(&self.objects(page_index)?.1))
    }

    fn page_resources(&mut self, page_index: usize) -> Result<Dict, DeskewFault> {
        Ok(self.objects(page_index)?.0)
    }

    fn repoint_image_placement(
        &mut self,
        _: CommandKind,
        _: usize,
        _: ByteSpan,
        _: ObjId,
        _: Vec<ObjectWrite>,
        _: fn(&[u8]) -> Vec<u8>,
    ) -> Result<Vec<u8>, DeskewFault> {
        Err(refused())
    }

    fn drop_replaced_image(
        &mut self,
        _: CommandKind,
        _: usize,
        _: ObjId,
    ) -> Result<bool, DeskewFault> {
        Ok(false)
    }
}

/// One page drawing image `/Im0` = object 4, whose dictionary is `image`.
fn pdf(image: &str) -> Vec<u8> {
    format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
         /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n\
         4 0 obj\n{image}\nendobj\n\
         5 0 obj\n<< /Length 30 >>\nstream\nq 100 0 0 100 0 0 cm /Im0 Do Q\nendstream\nendobj\n\
         trailer\n<< /Root 1 0 R /Size 6 >>\nstartxref\n0\n%%EOF\n"
    )
    .into_bytes()
}

const HOSTILE: &[&str] = &[
    // Fewer samples than 4x4 needs.
    "<< /Type /XObject /Subtype /Image /Width 4 /Height 4 /ColorSpace /DeviceGray \
     /BitsPerComponent 8 /Length 3 >>\nstream\nabc\nendstream",
    // Dimensions far beyond the data and any sane allocation.
    "<< /Type /XObject /Subtype /Image /Width 4000000000 /Height 4000000000 \
     /ColorSpace /DeviceRGB /BitsPerComponent 16 /Length 3 >>\nstream\nabc\nendstream",
    // An unsupported bit depth.
    "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray \
     /BitsPerComponent 3 /Length 4 >>\nstream\nabcd\nendstream",
    // A corrupt Flate stream.
    "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray \
     /BitsPerComponent 8 /Filter /FlateDecode /Length 4 >>\nstream\nzzzz\nendstream",
    // Not a stream at all.
    "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 >>",
];

fn host(bytes: Vec<u8>) -> Option<Host> {
    Document::from_bytes(bytes)
        .ok()
        .map(|d| Host(SessionCore::new(d)))
}

#[test]
fn hostile_images_are_refused_without_panicking() {
    for image in HOSTILE {
        let Some(mut h) = host(pdf(image)) else {
            continue;
        };
        let _ = detect_image_skew(&mut h, 0, 0);
        assert!(deskew_image_with(&mut h, 0, 0, 1.5, DeskewEncoding::SameFamily).is_err());
        assert!(upscale_image(&mut h, 0, 0, two()).is_err());
        assert!(h.0.state.is_empty(), "a refused verb wrote nothing");
    }
}

#[test]
fn out_of_range_angles_and_objects_are_refused() {
    let Some(mut h) = host(pdf(HOSTILE[0])) else {
        return;
    };
    for angle in [f64::NAN, f64::INFINITY, 90.0, 0.0] {
        assert!(deskew_image_with(&mut h, 0, 0, angle, DeskewEncoding::Flate).is_err());
    }
    assert!(detect_image_skew(&mut h, 0, 99).is_err());
    assert!(detect_image_skew(&mut h, 7, 0).is_err());
}

#[test]
fn truncated_files_never_panic() {
    let bytes = pdf(HOSTILE[0]);
    for n in (0..bytes.len()).step_by(7) {
        if let Some(mut h) = host(bytes.get(..n).unwrap_or_default().to_vec()) {
            let _ = detect_image_skew(&mut h, 0, 0);
            let _ = deskew_image_with(&mut h, 0, 0, 2.0, DeskewEncoding::SameFamily);
        }
    }
}

#[test]
fn the_scan_image_is_found_even_when_undecodable() {
    let Some(h) = host(pdf(HOSTILE[0])) else {
        return;
    };
    if let Ok((_, model)) = h.objects(0) {
        assert_eq!(largest_image(&model), Some(0));
    }
}

fn two() -> Upscale {
    Upscale::new(2.0, UpscaleFilter::default()).unwrap_or_else(|e| panic!("{e}"))
}
