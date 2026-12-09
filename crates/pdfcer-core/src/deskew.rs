//! Skew detection and correction for scanned images (pdfcer-gui request
//! G165).
//!
//! **Detection** is a projection profile: ink pixels are projected onto the
//! axis perpendicular to a candidate text-line direction, and the angle whose
//! profile is most sharply peaked (largest sum of squared bin counts) wins.
//! Lines of text, table rules and title blocks all produce that peak; it
//! needs no OCR and no language. Precision is about one pixel over the
//! length of the lines: 0.05° for lines 1000 pixels long.
//!
//! **Angles** are degrees, positive counter-clockwise **as displayed**: a
//! skew of `+1.0` means the content's horizontal lines rise to the right by
//! one degree, and correcting it rotates the content one degree clockwise.
//!
//! **Correction** rotates the samples about the image centre into an image of
//! the same size, so the placement on the page is unchanged; corners the
//! rotation uncovers take the image's background — the pixel value most
//! common along its border — so a scan on tinted paper is not given white or
//! black corners. Samples are laid out as ISO 32000-1 §8.9.3 describes:
//! components interleaved, each row padded to a byte boundary, most
//! significant bit first. 8- and 16-bit images are resampled bilinearly;
//! 1-, 2- and 4-bit images and `/Indexed` images by nearest neighbour,
//! because a blend of two bilevel samples or two palette indices is not a
//! sample of the same kind.

pub use crate::edit::deskew::{detect_image_skew, page_scan_image};
pub use pdfcer_samples::{MAX_SKEW_DEGREES, SkewEstimate, detect_skew};
