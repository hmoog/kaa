//! A signature with the key it reveals.

use kaa_devkit_wallet::Word;

use crate::SigningError;

/// What a spend's witness carries of a signature: the x-only public key it reveals, and a BIP-340
/// signature by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskedSignature {
    /// The x-only public key the signature reveals.
    pub key: Word,
    /// The BIP-340 signature by that key.
    pub signature: [u8; 64],
}

impl MaskedSignature {
    /// The x-only public key of `secret`: what a spend reveals, and what
    /// [`crate::SchnorrMaskedState::commitment`] is taken of.
    pub fn public_key(secret: &Word) -> Result<Word, SigningError> {
        Ok(Self::keypair(secret)?.x_only_public_key().0.serialize())
    }

    /// A BIP-340 signature of `m` by `secret`, without auxiliary randomness, so that the same key
    /// and `m` always give the same 64 bytes, and the public key it reveals. The script appends the
    /// hash type byte itself. Sign only the `m` a spend's checks give: what the signing function of
    /// [`kaa_devkit_argent::Spend::append`] is called with.
    pub fn sign(secret: &Word, m: &Word) -> Result<Self, SigningError> {
        let keypair = Self::keypair(secret)?;
        Ok(Self {
            key: keypair.x_only_public_key().0.serialize(),
            signature: secp256k1::SECP256K1
                .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair)
                .serialize(),
        })
    }

    /// The key pair of `secret`, refused for a secret that is no valid key.
    fn keypair(secret: &Word) -> Result<secp256k1::Keypair, SigningError> {
        secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret)
            .map_err(|_| SigningError::InvalidSecretKey)
    }
}
