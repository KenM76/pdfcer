//! Building an [`ImportedImage`] from decoded samples, and the image
//! XObject dictionary one is placed with.

use pdfcer_model::object::{Dict, Name, ObjId, Object};

use super::{
    ImageFormat, ImageImportError, ImportColorSpace, ImportFilter, ImportNotes, ImportedImage,
    Orientation, PdfFeature, SoftMask, flate_encode, raise_version,
};

impl ImportedImage {
    /// An 8-bit `/DeviceRGB` image with an 8-bit soft mask, both
    /// `/FlateDecode`d, for an importer that decoded the pixels itself
    /// (EMF's alpha-blended bitmaps). `format` names the source container.
    ///
    /// # Errors
    ///
    /// [`ImageImportError::Corrupt`] when `rgb` is not `width × height × 3`
    /// bytes or `alpha` is not `width × height`; the encoder's error otherwise.
    pub fn from_rgb_alpha(
        format: ImageFormat,
        width: u32,
        height: u32,
        rgb: &[u8],
        alpha: &[u8],
    ) -> Result<Self, ImageImportError> {
        let pixels = usize::try_from(u64::from(width).saturating_mul(u64::from(height)))
            .map_err(|_| super::corrupt("image too large"))?;
        if Some(rgb.len()) != pixels.checked_mul(3) || alpha.len() != pixels {
            return Err(super::corrupt("sample count disagrees with the dimensions"));
        }
        let mut notes = ImportNotes {
            alpha_to_soft_mask: true,
            ..ImportNotes::default()
        };
        raise_version(&mut notes.requires_pdf_version, PdfFeature::SoftMask);
        Ok(Self {
            format,
            width,
            height,
            bits_per_component: 8,
            color_space: ImportColorSpace::DeviceRgb,
            filter: ImportFilter::Flate,
            data: flate_encode(rgb)?,
            soft_mask: Some(SoftMask {
                width,
                height,
                bits_per_component: 8,
                data: flate_encode(alpha)?,
            }),
            color_key_mask: None,
            orientation: Orientation::Identity,
            dpi: None,
            notes,
        })
    }
}

/// Build the image XObject's dictionary from an [`ImportedImage`]
/// (§8.9.5 Table 89 + §7.3.8 Table 5).
///
/// Key order is fixed and deliberate — `/Type` `/Subtype` `/Width`
/// `/Height` `/ColorSpace` `/BitsPerComponent` then the filter group —
/// so two runs over the same input produce byte-identical output and a
/// diff of two saved files shows only what actually changed.
///
/// `/Type` is written even though Table 89 marks it optional
/// (*"If present, shall be `XObject`"*), because §8.8's `Do` dispatches
/// on `/Subtype` and any tool inspecting objects generically benefits
/// from the type being stated. `/Decode` and `/Interpolate` are written
/// by **nothing**: `/Decode`'s absence is R29's whole point (Table 90's
/// default is the identity ramp for every space here), and
/// `/Interpolate` is a rendering preference the operator did not
/// express.
pub fn xobject_dict(img: &ImportedImage, soft_mask_id: Option<ObjId>) -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
    d.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Image")));
    d.insert(Name::from(b"Width"), Object::Integer(i64::from(img.width)));
    d.insert(
        Name::from(b"Height"),
        Object::Integer(i64::from(img.height)),
    );
    d.insert(
        Name::from(b"ColorSpace"),
        match &img.color_space {
            ImportColorSpace::DeviceGray => Object::Name(Name::from(b"DeviceGray")),
            ImportColorSpace::DeviceRgb => Object::Name(Name::from(b"DeviceRGB")),
            ImportColorSpace::DeviceCmyk => Object::Name(Name::from(b"DeviceCMYK")),
            // §8.6.6.3: `[/Indexed base hival lookup]`, where the lookup
            // may be "a stream or (PDF 1.2) a byte string". A string is
            // used here: a palette is at most 3 × 256 = 768 bytes, so a
            // whole indirect stream object for it would cost more than it
            // saves and would put a second object between the image and
            // its colours.
            ImportColorSpace::Indexed { hival, lookup } => Object::Array(vec![
                Object::Name(Name::from(b"Indexed")),
                Object::Name(Name::from(b"DeviceRGB")),
                Object::Integer(i64::from(*hival)),
                Object::String(lookup.clone()),
            ]),
        },
    );
    d.insert(
        Name::from(b"BitsPerComponent"),
        Object::Integer(i64::from(img.bits_per_component)),
    );
    match img.filter {
        ImportFilter::DctDecode => {
            d.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"DCTDecode")),
            );
            // NO /DecodeParms /ColorTransform — Table 13 makes the
            // codestream's Adobe marker outrank it, and that marker
            // travels with the verbatim bytes. See `image_import::jpeg`.
        }
        ImportFilter::Flate => {
            d.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"FlateDecode")),
            );
        }
        ImportFilter::FlatePngPredictor {
            colors,
            bits_per_component,
            columns,
        } => {
            d.insert(
                Name::from(b"Filter"),
                Object::Name(Name::from(b"FlateDecode")),
            );
            // Table 8. Every one of these is REQUIRED for correctness,
            // not decoration: their defaults are 1/1/8/1, and a missing
            // /Columns alone turns the whole image into noise.
            let mut parms = Dict::new();
            parms.insert(Name::from(b"Predictor"), Object::Integer(15));
            parms.insert(Name::from(b"Colors"), Object::Integer(i64::from(colors)));
            parms.insert(
                Name::from(b"BitsPerComponent"),
                Object::Integer(i64::from(bits_per_component)),
            );
            parms.insert(Name::from(b"Columns"), Object::Integer(i64::from(columns)));
            d.insert(Name::from(b"DecodeParms"), Object::Dict(parms));
        }
    }
    if let Some(mask) = &img.color_key_mask {
        // §8.9.6.4: an array of 2 × n integers in SOURCE sample space.
        d.insert(
            Name::from(b"Mask"),
            Object::Array(mask.iter().copied().map(Object::Integer).collect()),
        );
    }
    if let Some(id) = soft_mask_id {
        d.insert(Name::from(b"SMask"), Object::Reference(id));
    }
    d.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(img.data.len()).unwrap_or(i64::MAX)),
    );
    d
}
