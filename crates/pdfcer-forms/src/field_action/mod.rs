//! Push-button actions and `/AA` field scripts: the specs a caller passes
//! and the outcomes the verbs return (ISO 32000-1 §12.6.3, §12.6.4,
//! §12.7.5). The verbs themselves are on `pdfcer_core::edit::FormsMut`.

mod button;
mod change;
#[doc(hidden)]
pub mod readback;
mod submit;

pub use button::{
    ButtonAction, ButtonActionState, HideDisclosure, NamedAction, PageView, SubmitDisclosure,
};
pub use change::{ButtonActionChange, CalcOrderChange, FieldScriptChange};
pub(crate) use submit::submit_flag_word;
pub use submit::{FdfOptions, ResetScope, SubmitFormat, SubmitScope, SubmitSpec};
