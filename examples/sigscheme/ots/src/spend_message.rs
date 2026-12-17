//! The exact bytes a one-time key signs for this sigscheme.
//!
//! `contracts/sigscheme.ag` rebuilds the message from its witness and from transaction
//! introspection. The encodings here must match it exactly. `docs/protocol.md` specifies each
//! field.

use kaa_devkit_wallet::Word;

use crate::{Error, Result};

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
    /// The engine's signing hash of the sigscheme's input, hash type "all"
    /// ([`kaa_devkit_wallet::TransactionExt::signing_hash`]): the `m` the script takes from the
    /// engine.
    pub sighash: Word,
}

impl SpendMessage {
    /// The bytes of the message, `controller || account || guard || previous || m`, or an error if
    /// one of the first four words is zero or `previous` is `guard`.
    pub fn bytes(&self) -> Result<[u8; Self::LEN]> {
        for (word, zero) in [
            (&self.controller_id, Error::ZeroController),
            (&self.account_id, Error::ZeroAccount),
            (&self.guard, Error::ZeroGuard),
            (&self.previous, Error::ZeroSuccessor),
        ] {
            if *word == [0; 32] {
                return Err(zero);
            }
        }
        if self.previous == self.guard {
            return Err(Error::GuardUnchanged);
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

    /// The length of the message: five 32-byte words.
    pub const LEN: usize = 5 * 32;
}
