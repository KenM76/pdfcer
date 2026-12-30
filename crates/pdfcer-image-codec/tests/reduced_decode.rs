//! `decode_image_reduced`: an uncoded image comes back at the reduced size,
//! averaged or centre-sampled, charged at that size; a codec with no reduced
//! decode answers `None`.

use pdfcer_image_codec::peak::DecodeLimits;
use pdfcer_image_codec::{
    DecodeOptions, ImageCodecError, Reduction, decode_image_reduced, decode_image_view_with,
};

use crate::peak_memory::{empty_document, image_dict};

const W: u32 = 10;
const H: u32 = 7;

fn samples() -> Vec<u8> {
    (0..W * H).map(|i| (i * 13 % 251) as u8).collect()
}

fn reduce(average: bool, limits: DecodeLimits) -> Result<Option<Vec<u8>>, ImageCodecError> {
    let doc = empty_document();
    let dict = image_dict(None, W, H, 8, b"DeviceGray");
    let reduction = Reduction {
        x: 4,
        y: 3,
        average,
    };
    let options = DecodeOptions::default().with_limits(limits);
    let coded = decode_image_reduced(
        &doc.view(),
        &dict,
        &samples(),
        false,
        options,
        reduction,
        &|| false,
    )?;
    Ok(coded.map(|c| {
        assert_eq!((c.width, c.height), (3, 3));
        c.samples
    }))
}

#[test]
fn a_box_is_averaged_over_the_samples_it_holds() {
    let src = samples();
    let out = reduce(true, DecodeLimits::default())
        .expect("decodes")
        .expect("an uncoded image reduces");
    let mean = |x0: u32, y0: u32| {
        let (x1, y1) = ((x0 + 4).min(W), (y0 + 3).min(H));
        let mut sum = 0u32;
        for y in y0..y1 {
            for x in x0..x1 {
                sum += u32::from(src[(y * W + x) as usize]);
            }
        }
        let n = (x1 - x0) * (y1 - y0);
        ((sum + n / 2) / n) as u8
    };
    let want: Vec<u8> = (0..3)
        .flat_map(|oy| (0..3).map(move |ox| (ox, oy)))
        .map(|(ox, oy)| mean(ox * 4, oy * 3))
        .collect();
    assert_eq!(out, want);
}

#[test]
fn a_centre_sample_is_a_value_the_image_holds_in_that_box() {
    let src = samples();
    let out = reduce(false, DecodeLimits::default())
        .expect("decodes")
        .expect("an uncoded image reduces");
    for (i, v) in out.iter().enumerate() {
        let (ox, oy) = (i as u32 % 3, i as u32 / 3);
        let found = (oy * 3..(oy * 3 + 3).min(H))
            .flat_map(|y| (ox * 4..(ox * 4 + 4).min(W)).map(move |x| (x, y)))
            .any(|(x, y)| src[(y * W + x) as usize] == *v);
        assert!(found, "sample {i} = {v} is not from its box");
    }
}

#[test]
fn the_budget_is_charged_at_the_reduced_size() {
    let doc = empty_document();
    let dict = image_dict(None, W, H, 8, b"DeviceGray");
    let tight = DecodeOptions::default().with_limits(DecodeLimits::new(1));
    let full = decode_image_view_with(&doc.view(), &dict, &samples(), false, tight);
    let Err(ImageCodecError::LimitExceeded { needed, .. }) = full else {
        panic!("expected a refusal, got {full:?}");
    };
    reduce(true, DecodeLimits::new(needed - 1))
        .expect("the reduced decode fits where the full one does not")
        .expect("reduces");
    let over = reduce(true, DecodeLimits::new(1));
    assert!(matches!(over, Err(ImageCodecError::LimitExceeded { .. })));
}

#[test]
fn a_codec_with_no_reduced_decode_answers_none() {
    let doc = empty_document();
    let dict = image_dict(Some(b"DCTDecode"), W, H, 8, b"DeviceGray");
    let reduction = Reduction {
        x: 2,
        y: 2,
        average: true,
    };
    let coded = decode_image_reduced(
        &doc.view(),
        &dict,
        &[0xFF, 0xD8],
        false,
        DecodeOptions::default(),
        reduction,
        &|| false,
    );
    assert!(matches!(coded, Ok(None)), "{coded:?}");
}
