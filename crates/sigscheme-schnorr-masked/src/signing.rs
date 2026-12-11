//! The commitment to a key, and the signature a spend carries.
//!
//! `contracts/sigscheme.ag` computes the same commitment from its witness
//! and checks the same signature with `OpCheckSig`. `README.md` gives
//! the bytes.

use kaa_devkit_argent::Word;

use crate::SigningError;

/// The tag of the commitment, the one tag of this crate: one byte,
/// spelled here and in [`commitment`] only. In script, `key_commitment` of
/// `contracts/commitment.ag` spells the same byte, and so does
/// `contracts/sigscheme.ag`, which writes the commitment out. A format
/// that changes gets a new byte, and a byte that is retired is never used
/// again.
const KEY: u8 = 0x01;

/// `BLAKE3(KEY || key)`, all 32 bytes, with this crate's one-byte key
/// tag: what a controller holds for the x-only public key `key`. The
/// script computes the same bytes, and so does `key_commitment` of
/// `contracts/commitment.ag`.
/// It stays a function: it is a hash of 32 bytes.
/// [`crate::SchnorrMaskedState::of_key`] is the state that holds it.
pub fn commitment(key: &Word) -> Word {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[KEY]);
    hasher.update(key);
    *hasher.finalize().as_bytes()
}

pub(crate) fn keypair(secret: &Word) -> Result<secp256k1::Keypair, SigningError> {
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret)
        .map_err(|_| SigningError::InvalidSecretKey)
}

/// The x-only public key of `secret`: what a spend reveals, and what
/// [`commitment`] is taken of. It stays a function of 32 bytes, as
/// [`commitment`] does.
pub fn public_key(secret: &Word) -> Result<Word, SigningError> {
    Ok(keypair(secret)?.x_only_public_key().0.serialize())
}
