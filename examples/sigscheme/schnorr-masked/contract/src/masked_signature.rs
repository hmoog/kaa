//! A signature with the key it reveals.

use kaa_devkit::wallet::Word;

/// What a spend's witness carries of a signature: the x-only public key it reveals, and a BIP-340
/// signature by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskedSignature {
    /// The x-only public key the signature reveals.
    pub key: Word,
    /// The BIP-340 signature by that key, without a hash type byte.
    pub signature: [u8; 64],
}
