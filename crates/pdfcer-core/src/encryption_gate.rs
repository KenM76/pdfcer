//! The one test every editing verb applies to an encrypted document; it
//! lives in the session base so feature crates share it.

pub(crate) use pdfcer_session::session::encryption_forbids as forbids;
