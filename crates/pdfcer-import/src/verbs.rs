//! The verbs that place an imported picture or page on a page of a session,
//! over a [`place::PlaceHost`].

pub mod handle;
pub mod image_add;
pub mod place;
pub mod place_artwork;
pub mod place_emf;
#[cfg(feature = "svg")]
pub mod place_svg;
