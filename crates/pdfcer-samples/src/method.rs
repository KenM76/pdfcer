//! How an image is resampled when it is downsampled, and the resolution it
//! is drawn at. Re-exported by `pdfcer-optimize` and by `pdfcer-core` as
//! `optimize::ResampleMethod`.

use std::fmt;

/// How an image is resampled when it is downsampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ResampleMethod {
    /// Never resample.
    Off,
    /// Mean over each output pixel's footprint (Acrobat's "average").
    Average,
    /// The nearest source pixel, no blending.
    Subsample,
    /// Cubic convolution, a = -0.5.
    #[default]
    Bicubic,
    /// Three-lobe Lanczos: sharper, more ringing.
    Lanczos,
}

impl ResampleMethod {
    /// Every method, in spelling order.
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Average,
        Self::Subsample,
        Self::Bicubic,
        Self::Lanczos,
    ];

    /// The profile spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Average => "average",
            Self::Subsample => "subsample",
            Self::Bicubic => "bicubic",
            Self::Lanczos => "lanczos",
        }
    }

    /// The method spelt `name`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == name)
    }
}

/// Pixels per inch along one axis: `samples` drawn across `points`, or `None`
/// when the axis has no extent. Shared by the space audit and preflight, so
/// both report one number.
#[must_use]
pub fn axis_ppi(samples: u32, points: f64) -> Option<f64> {
    (points >= 1e-9).then(|| f64::from(samples) * 72.0 / points)
}

impl fmt::Display for ResampleMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
