//! What a key of a chain signs for a spend.
//!
//! The key signs the engine's signing hash of the sigscheme's input, which `contracts/sigscheme.ag`
//! takes from the engine. `docs/protocol.md` says what that hash covers.

use kaa_devkit_wallet::Word;

/// What one key signs for a spend, and which key that is. The signature covers
/// [`SpendMessage::sighash`] alone. The two guards say which key of a chain signs it and what the
/// sigscheme holds afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpendMessage {
    /// The guard the key opens: what the sigscheme holds now.
    pub guard: Word,
    /// The guard the sigscheme's successor will hold.
    pub next_guard: Word,
    /// The engine's signing hash of the sigscheme's input, hash type "all"
    /// ([`kaa_devkit_wallet::TransactionExt::signing_hash`]): the 32 bytes the key signs.
    pub sighash: Word,
}
