//! One record of the journal: a slot bound to a message.

use kaa_devkit::wallet::Word;

/// What a slot is bound to once its signature may have left the process.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    /// The message the slot signs: the signing hash of its sigscheme's input.
    pub(super) message: Word,
    /// Where the stored transaction starts in the file.
    pub(super) plan_offset: u64,
    /// The stored transaction's length.
    pub(super) plan_len: u32,
}
