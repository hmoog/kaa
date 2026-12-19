//! What a spend asks a key of a one-time-signature sigscheme to sign.

use kaa_devkit::wallet::Word;

/// What a spend asks to be signed, and by which key. The signature covers
/// [`SigningRequest::sighash`] alone. The two public keys say which key signs it and what the
/// sigscheme holds afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SigningRequest {
    /// The public key of the key that signs: what the sigscheme holds now.
    pub public_key: Word,
    /// The public key the sigscheme's successor will hold.
    pub next_public_key: Word,
    /// The engine's signing hash of the sigscheme's input, hash type "all"
    /// ([`kaa_devkit::wallet::TransactionExt::signing_hash`]): the 32 bytes the key signs.
    pub sighash: Word,
}
