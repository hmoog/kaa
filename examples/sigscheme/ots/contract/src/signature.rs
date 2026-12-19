//! The one-time signature: WOTS+C over BLAKE3, in the format the opcode `OpWotsC` verifies.
//!
//! WOTS+C is the one-time signature of SPHINCS+C (<https://eprint.iacr.org/2022/778>, section 5).
//! A signer searches for a counter that puts the digits of the signed challenge on a fixed sum, so
//! a signature needs no checksum chains. The format is the one of `kaspa-txscript` in Rusty Kaspa's
//! branch `pq`, its `src/opcodes/wots_c.rs`:
//!
//! - **Chains.** 52 chains of 31 steps over 32-byte words. A step is keyed BLAKE3 of the public
//!   seed and the word, under a key BLAKE3 derives from [`CHAIN_CONTEXT`] and two bytes: the index
//!   of the chain and the index of the step.
//! - **The public key.** Keyed BLAKE3 of the public seed and the 52 chain ends, under the key
//!   BLAKE3 derives from [`COMPRESSION_CONTEXT`].
//! - **The challenge.** Keyed BLAKE3 of the public seed, the 32 bytes a key signs and a 32-byte
//!   counter, under the key BLAKE3 derives from [`MESSAGE_CONTEXT`]. Its 52 digits of five bits
//!   each say how far each chain is opened, and they sum to 806 in every signature.
//! - **The signature.** The public seed, the value of each chain at its digit and the counter:
//!   1,728 bytes.

use std::ops::Range;

use kaa_devkit::wallet::Word;

/// A one-time signature. It is valid only if the digits of its challenge sum to
/// [`Signature::TARGET_SUM`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The public seed of the key that signed, which every hash of the signature starts with.
    pub public_seed: Word,
    /// The value of each of the [`Signature::CHAINS`] chains at its digit, 32 bytes each.
    pub chain_values: Vec<u8>,
    /// The counter of the signed challenge, a big-endian number.
    pub counter: Word,
}

impl Signature {
    /// Whether this is a signature over `hash` by the key with the public key `public_key`.
    pub fn verify(&self, public_key: &Word, hash: &Word) -> bool {
        if self.chain_values.len() != Self::CHAINS * 32 {
            return false;
        }
        let digits = Self::digits_of(&Self::challenge(&self.public_seed, hash, &self.counter));
        if !Self::has_target_sum(&digits) {
            return false;
        }
        let mut ends = Vec::with_capacity(self.chain_values.len());
        let values = self.chain_values.as_chunks::<32>().0;
        for (chain, (value, digit)) in values.iter().zip(digits).enumerate() {
            let steps = usize::from(digit)..Self::MAX_DIGIT;
            ends.extend_from_slice(&Self::advance(&self.public_seed, *value, chain, steps));
        }
        *public_key == Self::compress(&self.public_seed, &ends)
    }

    /// The bytes `OpWotsC` takes as the signature: the public seed, the chain values and the
    /// counter.
    pub fn bytes(&self) -> Vec<u8> {
        [&self.public_seed[..], &self.chain_values[..], &self.counter[..]].concat()
    }

    /// The challenge of a signature over `hash`: keyed BLAKE3 of the public seed, the hash and the
    /// counter.
    pub fn challenge(public_seed: &Word, hash: &Word, counter: &Word) -> Word {
        let key = blake3::derive_key(MESSAGE_CONTEXT, &[]);
        Self::keyed_hash(&key, &[public_seed, hash, counter])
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
    pub fn has_target_sum(digits: &[u8; Self::CHAINS]) -> bool {
        digits.iter().copied().map(u16::from).sum::<u16>() == Self::TARGET_SUM
    }

    /// The value of chain `chain` after `steps.end` steps, from `word`, its value after
    /// `steps.start` steps, under `public_seed`.
    pub fn advance(public_seed: &Word, mut word: Word, chain: usize, steps: Range<usize>) -> Word {
        for step in steps {
            let key = blake3::derive_key(CHAIN_CONTEXT, &[chain as u8, step as u8]);
            word = Self::keyed_hash(&key, &[public_seed, &word]);
        }
        word
    }

    /// The commitment to `public_seed` and to `ends`, the chain ends in order: a public key.
    pub fn compress(public_seed: &Word, ends: &[u8]) -> Word {
        Self::keyed_hash(&blake3::derive_key(COMPRESSION_CONTEXT, &[]), &[public_seed, ends])
    }

    /// Keyed BLAKE3 of `pieces`, one after the other, under `key`.
    fn keyed_hash(key: &Word, pieces: &[&[u8]]) -> Word {
        let mut hasher = blake3::Hasher::new_keyed(key);
        for piece in pieces {
            hasher.update(piece);
        }
        *hasher.finalize().as_bytes()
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

/// The context BLAKE3 derives the key of a chain step from. The index of the chain and the index of
/// the step follow as the two bytes of key material.
const CHAIN_CONTEXT: &str = "Kaspa WOTS+C BLAKE3 chain key v1";
/// The context BLAKE3 derives the key of the challenge from, with no key material.
const MESSAGE_CONTEXT: &str = "Kaspa WOTS+C BLAKE3 message key v1";
/// The context BLAKE3 derives the key of the public key from, with no key material.
const COMPRESSION_CONTEXT: &str = "Kaspa WOTS+C BLAKE3 compression key v1";
