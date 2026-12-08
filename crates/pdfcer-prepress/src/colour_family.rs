//! The colour-space families preflight reports and the content walk classifies.

/// A colour-space family a page can paint with (ISO 32000-2 §8.6).
/// `Indexed` is reported as its base family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ColourFamily {
    /// `DeviceGray`.
    DeviceGray,
    /// `DeviceRGB`.
    DeviceRgb,
    /// `DeviceCMYK`.
    DeviceCmyk,
    /// `CalGray`.
    CalGray,
    /// `CalRGB`.
    CalRgb,
    /// `Lab`.
    Lab,
    /// `ICCBased`, one component.
    IccGray,
    /// `ICCBased`, three components.
    IccRgb,
    /// `ICCBased`, four components.
    IccCmyk,
    /// `ICCBased` with another or unreadable `/N`.
    IccOther,
    /// `Separation`.
    Separation,
    /// `DeviceN`.
    DeviceN,
    /// `Pattern`.
    Pattern,
}

impl ColourFamily {
    /// Every family, in declaration order.
    pub const ALL: [Self; 13] = [
        Self::DeviceGray,
        Self::DeviceRgb,
        Self::DeviceCmyk,
        Self::CalGray,
        Self::CalRgb,
        Self::Lab,
        Self::IccGray,
        Self::IccRgb,
        Self::IccCmyk,
        Self::IccOther,
        Self::Separation,
        Self::DeviceN,
        Self::Pattern,
    ];

    /// The name profiles use: `device-rgb`, `icc-cmyk`, `lab`, and so on.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeviceGray => "device-gray",
            Self::DeviceRgb => "device-rgb",
            Self::DeviceCmyk => "device-cmyk",
            Self::CalGray => "cal-gray",
            Self::CalRgb => "cal-rgb",
            Self::Lab => "lab",
            Self::IccGray => "icc-gray",
            Self::IccRgb => "icc-rgb",
            Self::IccCmyk => "icc-cmyk",
            Self::IccOther => "icc-other",
            Self::Separation => "separation",
            Self::DeviceN => "device-n",
            Self::Pattern => "pattern",
        }
    }

    /// Parse [`Self::as_str`]'s spelling.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.as_str() == name)
    }
}
