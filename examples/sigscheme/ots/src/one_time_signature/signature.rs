//! A one-time signature, and what checking one takes.

use kaa_devkit_wallet::Word;

use crate::{
    SigningKey,
    one_time_signature::{CHAIN_END, SPEND},
};

/// A one-time signature: the salt that gave a digest whose digits sum to [`Signature::TARGET_SUM`],
/// and the value of each chain at its digit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The salt of the signed digest.
    pub salt: Word,
    /// The value of each of the [`Signature::CHAINS`] chains at its digit, 32 bytes each.
    pub proof: Vec<u8>,
}

impl Signature {
    /// The number of chains, one per base-16 digit of a digest.
    pub const CHAINS: usize = 64;
    /// The sum of the digits of every digest a key signs.
    pub const TARGET_SUM: u16 = 480;
    /// The length of a proof: 32 bytes per chain.
    pub const PROOF_LEN: usize = Self::CHAINS * 32;

    /// The digest a one-time key signs for `message` under `salt`: `BLAKE3(SPEND || salt ||
    /// message)`. `contracts/sigscheme.ag` computes the same bytes, and so does `spend_digest` of
    /// `contracts/ots.ag`.
    pub fn spend_digest(salt: &Word, message: &[u8]) -> Word {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[SPEND]);
        hasher.update(salt);
        hasher.update(message);
        *hasher.finalize().as_bytes()
    }

    /// The 64 base-16 digits of a digest, the high nibble of each byte first. A signature opens
    /// chain `i` at digit `i`.
    pub fn digits_of(digest: &Word) -> [u8; Self::CHAINS] {
        let mut digits = [0; Self::CHAINS];
        for (&byte, pair) in digest.iter().zip(digits.as_chunks_mut::<2>().0) {
            pair[0] = byte >> 4;
            pair[1] = byte & 15;
        }
        digits
    }

    /// Whether `digits` sum to [`Signature::TARGET_SUM`], as the digits of a signed digest do.
    pub(super) fn has_target_sum(digits: &[u8; Self::CHAINS]) -> bool {
        digits.iter().copied().map(u16::from).sum::<u16>() == Self::TARGET_SUM
    }

    /// Whether this is a signature over `message` by the one-time key with public key `pk`.
    pub fn verify(&self, pk: Word, message: &[u8]) -> bool {
        if self.proof.len() != Self::PROOF_LEN {
            return false;
        }
        let digits = Self::digits_of(&Self::spend_digest(&self.salt, message));
        if !Self::has_target_sum(&digits) {
            return false;
        }
        let mut recovered = SigningKey::key_hasher();
        for (state, digit) in self.proof.as_chunks::<32>().0.iter().zip(digits) {
            recovered.update(&SigningKey::chain(*state, CHAIN_END - digit));
        }
        pk == *recovered.finalize().as_bytes()
    }
}
