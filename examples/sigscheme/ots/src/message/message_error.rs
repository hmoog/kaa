//! Why a message cannot be read.

/// Why [`crate::SpendMessage::bytes`] refuses a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    /// A word of the message is zero: the one named.
    ZeroWord(&'static str),
    /// The guard would stay in place. A one-time key signs once.
    GuardUnchanged,
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroWord(name) => write!(f, "{name} must be nonzero"),
            Self::GuardUnchanged => write!(f, "a one-time guard cannot stay in place"),
        }
    }
}

impl std::error::Error for MessageError {}
