//! What a one-time key signs.

use kaa_devkit_argent::Word;

use crate::{MessageError, message::MESSAGE_BYTES};

/// The message one signature covers. Fixed length, so it needs no framing.
///
/// It names the sigscheme that signs, the account it acts for, the guard
/// the key opens, the guard the sigscheme holds afterwards and the
/// engine's signing hash of the sigscheme's input. That hash covers the
/// account and every policy between the account and this sigscheme too:
/// their outpoints as inputs and their successors, scripts included, as
/// outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpendMessage {
    /// The covenant ID of the sigscheme that signs.
    pub controller_id: Word,
    /// The account's covenant ID.
    pub account_id: Word,
    pub guard: Word,
    /// The guard the sigscheme's successor will hold.
    pub previous: Word,
    /// The engine's signing hash of the sigscheme's input, hash type
    /// "all": the `m` of the witness (kaa-account's `spend::signing_hash`).
    pub sighash: Word,
}

impl SpendMessage {
    /// `controller || account || guard || previous || m`
    ///
    /// The message holds no tag. The key signs
    /// `BLAKE3(SPEND || salt || these bytes)`, [`crate::one_time_signature::spend_digest`],
    /// with this crate's one-byte spend tag, and
    /// [`crate::one_time_signature::SigningKey::sign`] computes it.
    pub fn bytes(&self) -> Result<[u8; MESSAGE_BYTES], MessageError> {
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
        let mut bytes = [0; MESSAGE_BYTES];
        let mut at = 0;
        for part in
            [&self.controller_id, &self.account_id, &self.guard, &self.previous, &self.sighash]
        {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        debug_assert_eq!(at, MESSAGE_BYTES);
        Ok(bytes)
    }
}
