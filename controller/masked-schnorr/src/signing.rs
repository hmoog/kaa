//! The commitment to a key, and the signature a spend carries.
//!
//! `contracts/masked_schnorr_controller.ag` computes the same commitment
//! from its witness and checks the same signature with `OpCheckSig`.
//! `docs/protocol.md` gives the bytes.

use kaa_account::{SigningHash, Word};

/// The domain tag of the commitment, ASCII without a terminator. It is
/// this package's own and appears nowhere else in the workspace.
pub const KEY_TAG: &[u8] = b"KAA1/masked-schnorr/key";

/// What can go wrong with a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningError {
    /// 32 bytes that are no secret key of secp256k1.
    InvalidSecretKey,
}

impl std::fmt::Display for SigningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSecretKey => write!(f, "not a secret key of secp256k1"),
        }
    }
}

impl std::error::Error for SigningError {}

/// `BLAKE3("KAA1/masked-schnorr/key" || key)`, all 32 bytes: what a
/// controller holds for the x-only public key `key`. It stays a function:
/// it is a hash of 32 bytes. [`crate::MaskedSchnorrState::of_key`] is the
/// state that holds it.
pub fn commitment(key: &Word) -> Word {
    let mut hasher = blake3::Hasher::new();
    hasher.update(KEY_TAG);
    hasher.update(key);
    *hasher.finalize().as_bytes()
}

fn keypair(secret: &Word) -> Result<secp256k1::Keypair, SigningError> {
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret).map_err(|_| SigningError::InvalidSecretKey)
}

/// The x-only public key of `secret`: what a spend reveals, and what
/// [`commitment`] is taken of. It stays a function of 32 bytes, as
/// [`commitment`] does.
pub fn public_key(secret: &Word) -> Result<Word, SigningError> {
    Ok(keypair(secret)?.x_only_public_key().0.serialize())
}

/// What a spend's witness carries of a signature: the x-only public key
/// it reveals, and a BIP-340 signature by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskedSignature {
    pub key: Word,
    pub signature: [u8; 64],
}

impl MaskedSignature {
    /// A BIP-340 signature of `m` by `secret`, without auxiliary
    /// randomness, so that the same key and `m` always give the same 64
    /// bytes, and the public key it reveals. The script appends the hash
    /// type byte itself. `m` comes from a spend's checks: there is no other
    /// way to get one.
    pub fn sign(secret: &Word, m: &SigningHash) -> Result<Self, SigningError> {
        let keypair = keypair(secret)?;
        Ok(Self {
            key: keypair.x_only_public_key().0.serialize(),
            signature: secp256k1::SECP256K1
                .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(m.bytes()), &keypair)
                .serialize(),
        })
    }
}
