//! One record of the journal: a slot bound to a message.

use crate::SpendMessage;

/// What a slot is bound to once its signature may have left the process.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    /// The message the slot signs.
    pub(super) message: [u8; SpendMessage::LEN],
    /// Where the stored transaction starts in the file.
    pub(super) plan_offset: u64,
    /// The stored transaction's length.
    pub(super) plan_len: u32,
}
