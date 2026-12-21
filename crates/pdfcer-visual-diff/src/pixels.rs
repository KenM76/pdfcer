//! A borrowed, validated view over an 8-bit pixel buffer.

/// How a pixel's bytes are laid out. Alpha is ignored by every comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PixelFormat {
    /// Four bytes per pixel: red, green, blue, alpha.
    Rgba8,
    /// Three bytes per pixel: red, green, blue.
    Rgb8,
}

impl PixelFormat {
    /// Bytes one pixel occupies.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba8 => 4,
            Self::Rgb8 => 3,
        }
    }
}

/// Why a buffer is not a valid view.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PixelError {
    /// The row stride is shorter than one row of pixels.
    #[error("stride {stride} is shorter than a {width}-pixel row of {needed} bytes")]
    StrideTooShort {
        /// Stride given, bytes.
        stride: usize,
        /// Pixels per row.
        width: u32,
        /// Bytes one row needs.
        needed: usize,
    },
    /// The buffer ends before the last row does.
    #[error("buffer holds {len} bytes but {needed} are needed")]
    BufferTooShort {
        /// Bytes given.
        len: usize,
        /// Bytes needed.
        needed: usize,
    },
}

/// `width` x `height` pixels in `data`, rows `stride` bytes apart, top row
/// first. Construction checks the buffer is long enough, so reading a pixel
/// inside the view never fails.
#[derive(Debug, Clone, Copy)]
pub struct PixelView<'a> {
    width: u32,
    height: u32,
    stride: usize,
    format: PixelFormat,
    data: &'a [u8],
}

impl<'a> PixelView<'a> {
    /// A view of `data` as `width` x `height` pixels.
    ///
    /// # Errors
    ///
    /// [`PixelError::StrideTooShort`] when `stride` is under one row;
    /// [`PixelError::BufferTooShort`] when `data` ends before the last row's
    /// pixels.
    ///
    /// ```
    /// use pdfcer_visual_diff::{PixelFormat, PixelView};
    ///
    /// let data = [255_u8; 2 * 2 * 4];
    /// assert!(PixelView::new(2, 2, 8, PixelFormat::Rgba8, &data).is_ok());
    /// assert!(PixelView::new(2, 2, 8, PixelFormat::Rgba8, &data[..15]).is_err());
    /// ```
    pub fn new(
        width: u32,
        height: u32,
        stride: usize,
        format: PixelFormat,
        data: &'a [u8],
    ) -> Result<Self, PixelError> {
        let row = (width as usize).saturating_mul(format.bytes_per_pixel());
        if width > 0 && stride < row {
            return Err(PixelError::StrideTooShort {
                stride,
                width,
                needed: row,
            });
        }
        let needed = if width == 0 || height == 0 {
            0
        } else {
            (height as usize)
                .saturating_sub(1)
                .saturating_mul(stride)
                .saturating_add(row)
        };
        if data.len() < needed {
            return Err(PixelError::BufferTooShort {
                len: data.len(),
                needed,
            });
        }
        Ok(Self {
            width,
            height,
            stride,
            format,
            data,
        })
    }

    /// A tightly packed RGBA8 view (`stride` = `width * 4`).
    ///
    /// # Errors
    ///
    /// As [`PixelView::new`].
    pub fn rgba8(width: u32, height: u32, data: &'a [u8]) -> Result<Self, PixelError> {
        Self::new(
            width,
            height,
            (width as usize).saturating_mul(4),
            PixelFormat::Rgba8,
            data,
        )
    }

    /// A view of no pixels.
    #[must_use]
    pub const fn empty() -> PixelView<'static> {
        PixelView {
            width: 0,
            height: 0,
            stride: 0,
            format: PixelFormat::Rgba8,
            data: &[],
        }
    }

    /// Pixels per row.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Rows.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The colour at `(x, y)`, or `None` outside the view.
    #[must_use]
    pub fn rgb(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize)
            .saturating_mul(self.stride)
            .saturating_add((x as usize).saturating_mul(self.format.bytes_per_pixel()));
        match self.data.get(i..i.saturating_add(3)) {
            Some(&[r, g, b]) => Some([r, g, b]),
            _ => None,
        }
    }

    /// The colour at `(x, y)`, white outside the view.
    #[must_use]
    pub fn rgb_or_white(&self, x: u32, y: u32) -> [u8; 3] {
        self.rgb(x, y).unwrap_or([255; 3])
    }

    /// Every pixel's colour, row by row, top-left first.
    pub fn pixels(&self) -> impl Iterator<Item = [u8; 3]> + '_ {
        (0..self.height).flat_map(move |y| (0..self.width).map(move |x| self.rgb_or_white(x, y)))
    }
}
