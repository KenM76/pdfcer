//! What a form verb needs from the session beyond [`SessionHost`].

use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;

use crate::richtext::draw::RichStylePrecedence;

/// The value a form verb just wrote, in the shape the XFA packet mirrors it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XfaValue<'a> {
    /// A text field's string.
    Text(&'a str),
    /// A password the verb declined to store; nothing is mirrored.
    Withheld,
    /// A choice field's export values.
    Choice(Vec<String>),
    /// A check box or radio group's state name (`Off` clears).
    Button(&'a str),
}

/// What mirroring a value into the XFA data packet came to.
#[derive(Debug, Clone)]
pub struct XfaPlan<S> {
    /// The host's disclosure of what happened, carried to the outcome as is.
    pub sync: S,
    /// Whether the packet now agrees with the AcroForm value.
    pub written: bool,
    /// The rewritten packet stream, to join the verb's command.
    pub write: Option<ObjectWrite>,
}

/// A session a form verb runs on: the commit hooks of [`SessionHost`] plus two
/// facts only the wrapping session holds.
pub trait FormHost: SessionHost {
    /// The host's record of an XFA mirror attempt; the XFA reader lives above
    /// this crate, so its outcome type does too.
    type Xfa;

    /// The operator's rich-text style precedence setting.
    fn rich_style_precedence(&self) -> RichStylePrecedence;

    /// Mirror `value` for the field `fqn` into the document's static XFA
    /// data, staging nothing: the write rides in the returned plan.
    fn plan_xfa_sync(&mut self, fqn: &str, value: XfaValue<'_>) -> XfaPlan<Self::Xfa>;
}
