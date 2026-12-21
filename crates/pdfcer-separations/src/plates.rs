//! Plate grey arithmetic: a plate's grey is the darkest channel of one ink
//! alone printed on white, so 100% ink is black and a tint is its share of
//! grey (an approximation of the plate's density; ISO 32000-2 §10.8.3).

/// Premultiplied RGBA over white, in place: each pixel becomes the grey of
/// its darkest channel, fully opaque. A trailing partial pixel is left
/// alone.
pub fn to_plate_grey(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = px;
        let over = |c: u8| c.saturating_add(255_u8.saturating_sub(*a));
        let grey = over(*r).min(over(*g)).min(over(*b));
        px.copy_from_slice(&[grey, grey, grey, 255]);
    }
}

/// Channel `channel` (0 red, 1 green, 2 blue, 3 alpha) of each pixel of the
/// packed RGBA raster `packed`, as opaque grey RGBA written into `out`.
/// A channel outside 0..4 reads white. Only as many pixels as both slices
/// hold are written.
pub fn plate_channel_grey(packed: &[u8], channel: usize, out: &mut [u8]) {
    for (dst, src) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(packed.as_chunks::<4>().0)
    {
        let grey = src.get(channel).copied().unwrap_or(255);
        *dst = [grey, grey, grey, 255];
    }
}

/// The red byte of each pixel of the grey `plate` (RGBA) written into
/// channel `channel` of the packed RGBA raster `packed`. A channel outside
/// 0..4 writes nothing. Only as many pixels as both slices hold are written.
pub fn write_plate_channel(packed: &mut [u8], plate: &[u8], channel: usize) {
    for (dst, src) in packed
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(plate.as_chunks::<4>().0)
    {
        if let (Some(d), Some(g)) = (dst.get_mut(channel), src.first()) {
            *d = *g;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_is_the_darkest_channel_over_white() {
        let mut px = [
            0, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 64, 64, 128,
        ];
        to_plate_grey(&mut px);
        assert_eq!(
            px.get(0..4),
            Some(&[0, 0, 0, 255][..]),
            "full cyan prints black"
        );
        assert_eq!(
            px.get(4..8),
            Some(&[255, 255, 255, 255][..]),
            "white stays white"
        );
        assert_eq!(
            px.get(8..12),
            Some(&[255, 255, 255, 255][..]),
            "transparent is white"
        );
        assert_eq!(
            px.get(12..16),
            Some(&[127, 127, 127, 255][..]),
            "half alpha over white"
        );
    }

    #[test]
    fn a_channel_round_trips_through_the_packed_raster() {
        let mut packed = [255_u8; 8];
        write_plate_channel(&mut packed, &[10, 10, 10, 255, 20, 20, 20, 255], 2);
        assert_eq!(packed, [255, 255, 10, 255, 255, 255, 20, 255]);
        let mut out = [0_u8; 8];
        plate_channel_grey(&packed, 2, &mut out);
        assert_eq!(out, [10, 10, 10, 255, 20, 20, 20, 255]);
    }

    #[test]
    fn mismatched_lengths_and_channels_never_panic() {
        let mut out = [0_u8; 3];
        plate_channel_grey(&[1, 2, 3, 4, 5, 6, 7, 8], 9, &mut out);
        assert_eq!(out, [0; 3], "a partial pixel is left alone");
        let mut packed = [7_u8; 6];
        write_plate_channel(&mut packed, &[], 1);
        write_plate_channel(&mut packed, &[1, 2, 3, 4], 9);
        assert_eq!(packed, [7; 6]);
    }
}
