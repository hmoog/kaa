//! One record of the journal: a slot bound to a message.

use crate::message::MessageBytes;

/// What a slot is bound to once its signature may have left the process.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    pub(super) message: MessageBytes,
    pub(super) plan_offset: u64,
    pub(super) plan_len: u32,
}
