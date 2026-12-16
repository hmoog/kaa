//! What a one-time key signs.

use kaa_devkit_wallet::Word;

use crate::{MessageError, message::MessageBytes};

/// The message one signature covers. Fixed length, so it needs no framing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpendMessage {
    /// The covenant ID of the sigscheme that signs.
    pub controller_id: Word,
    /// The account ID.
    pub account_id: Word,
    /// The guard the key opens: what the sigscheme holds now.
    pub guard: Word,
    /// The guard the sigscheme's successor will hold.
    pub previous: Word,
    /// The engine's signing hash of the sigscheme's input, hash type "all": the `m` of the witness
    /// (kaa-devkit-wallet's `TransactionExt::signing_hash`).
    pub sighash: Word,
}

impl SpendMessage {
    /// The length of the message: five 32-byte words.
    pub const LEN: usize = 5 * 32;

    /// The bytes of the message, `controller || account || guard || previous || m`, or an error if
    /// one of the first four words is zero or `previous` is `guard`.
    pub fn bytes(&self) -> Result<MessageBytes, MessageError> {
        for (word, name) in [
            (&self.controller_id, "controller ID"),
            (&self.account_id, "account ID"),
            (&self.guard, "guard"),
            (&self.previous, "successor guard"),
        ] {
            if *word == [0; 32] {
                return Err(MessageError::ZeroWord(name));
            }
        }
        if self.previous == self.guard {
            return Err(MessageError::GuardUnchanged);
        }
        let mut bytes = [0; Self::LEN];
        let mut at = 0;
        for part in
            [&self.controller_id, &self.account_id, &self.guard, &self.previous, &self.sighash]
        {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        debug_assert_eq!(at, Self::LEN);
        Ok(bytes)
    }
}
