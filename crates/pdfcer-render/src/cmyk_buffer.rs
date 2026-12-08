//! The CMYK + spot colorant buffer, re-exported from `pdfcer-raster`.

pub(crate) use pdfcer_raster::cmyk_buffer::*;

#[cfg(test)]
mod tests {
    use super::{BYTES_PER_PIXEL, DEFAULT_MAX_CMYK_BUFFER_BYTES};

    /// `will_composite_in_cmyk` is the public statement of the buffer's
    /// byte-ceiling policy: a raised ceiling admits what the default refuses.
    #[test]
    fn will_composite_follows_the_ceiling() {
        let px = DEFAULT_MAX_CMYK_BUFFER_BYTES / BYTES_PER_PIXEL + 1;
        let w = u32::try_from(px).unwrap_or(u32::MAX);
        assert!(crate::will_composite_in_cmyk(
            w,
            1,
            Some(DEFAULT_MAX_CMYK_BUFFER_BYTES * 2)
        ));
        assert!(!crate::will_composite_in_cmyk(w, 1, None));
    }
}
