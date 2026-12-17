//! A one-time signature, and what checking one takes.

use kaa_devkit_wallet::Word;

use crate::{
    SigningKey,
    one_time_signature::{MESSAGE_CONTEXT, SPEND},
};

/// A one-time signature with the public key it verifies under: what a witness carries of it. It is
/// valid only if the digits of its challenge sum to [`Signature::TARGET_SUM`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The one-time public key of the key that signed.
    pub public_key: Word,
    /// The public seed of that key, which every hash of the signature starts with.
    pub public_seed: Word,
    /// The value of each of the [`Signature::CHAINS`] chains at its digit, 32 bytes each.
    pub chain_values: Vec<u8>,
    /// The counter of the signed challenge, a big-endian number.
    pub counter: Word,
}

impl Signature {
    /// Whether this is a signature over `message` under its public key.
    pub fn verify(&self, message: &[u8]) -> bool {
        if self.chain_values.len() != Self::CHAINS * 32 {
            return false;
        }
        let digest = Self::spend_digest(message);
        let digits = Self::digits_of(&Self::challenge(&self.public_seed, &digest, &self.counter));
        if !Self::has_target_sum(&digits) {
            return false;
        }
        let mut ends = Vec::with_capacity(self.chain_values.len());
        let values = self.chain_values.as_chunks::<32>().0;
        for (chain, (value, digit)) in values.iter().zip(digits).enumerate() {
            let steps = usize::from(digit)..Self::MAX_DIGIT;
            ends.extend_from_slice(&SigningKey::advance(&self.public_seed, *value, chain, steps));
        }
        self.public_key == SigningKey::compress(&self.public_seed, &ends)
    }

    /// The bytes `OpWotsC` takes as the signature: the public seed, the chain values and the
    /// counter.
    pub fn bytes(&self) -> Vec<u8> {
        [&self.public_seed[..], &self.chain_values[..], &self.counter[..]].concat()
    }

    /// The message hash a key signs for `message`: `BLAKE3(SPEND || message)`.
    pub fn spend_digest(message: &[u8]) -> Word {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[SPEND]);
        hasher.update(message);
        *hasher.finalize().as_bytes()
    }

    /// The challenge of a signature over the message hash `digest`: keyed BLAKE3 of the public
    /// seed, the message hash and the counter.
    pub fn challenge(public_seed: &Word, digest: &Word, counter: &Word) -> Word {
        let key = blake3::derive_key(MESSAGE_CONTEXT, &[]);
        SigningKey::keyed_hash(&key, &[public_seed, digest, counter])
    }

    /// The 52 digits of `challenge`, five bits each, the most significant bit first. The last digit
    /// is the last bit of the challenge followed by four zero bits.
    pub fn digits_of(challenge: &Word) -> [u8; Self::CHAINS] {
        let mut digits = [0; Self::CHAINS];
        for (index, digit) in digits.iter_mut().enumerate() {
            let (byte, bit) = (index * 5 / 8, index * 5 % 8);
            let next = challenge.get(byte + 1).copied().unwrap_or_default();
            let window = u16::from_be_bytes([challenge[byte], next]);
            *digit = (usize::from(window >> (11 - bit)) & Self::MAX_DIGIT) as u8;
        }
        digits
    }

    /// Whether `digits` sum to [`Signature::TARGET_SUM`].
    pub(super) fn has_target_sum(digits: &[u8; Self::CHAINS]) -> bool {
        digits.iter().copied().map(u16::from).sum::<u16>() == Self::TARGET_SUM
    }

    /// The number of chains, one per digit of a challenge.
    pub const CHAINS: usize = 52;
    /// The largest digit, and the steps of a chain: a chain start hashed this often is its end.
    pub const MAX_DIGIT: usize = 31;
    /// The sum of the digits of every challenge a key signs.
    pub const TARGET_SUM: u16 = 806;
    /// The length of a signature as `OpWotsC` takes it: the public seed, 32 bytes per chain and the
    /// counter.
    pub const LEN: usize = 32 + Self::CHAINS * 32 + 32;
}
