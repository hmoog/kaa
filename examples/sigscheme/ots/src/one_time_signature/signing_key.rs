//! The key that makes one-time signatures: a seed and the chains it starts.

use std::ops::Range;

use kaa_devkit_wallet::Word;

use crate::{
    Signature,
    one_time_signature::{CHAIN_CONTEXT, COMPRESSION_CONTEXT, LINK, SEED, START},
};

/// A single-use signing handle. Reconstructing it from a reused seed bypasses the type-level
/// protection.
pub struct SigningKey {
    /// The 32 secret bytes every chain start and the public seed derive from.
    seed: Word,
}

impl SigningKey {
    /// Import 32 secret, uniformly random bytes dedicated to this key.
    pub fn from_seed(seed: Word) -> Self {
        Self { seed }
    }

    /// The one-time public key: the commitment to the public seed and the chain ends.
    pub fn public_key(&self) -> Word {
        let public_seed = self.public_seed();
        let mut ends = Vec::with_capacity(Signature::CHAINS * 32);
        for chain in 0..Signature::CHAINS {
            let end =
                Self::advance(&public_seed, self.start(chain), chain, 0..Signature::MAX_DIGIT);
            ends.extend_from_slice(&end);
        }
        Self::compress(&public_seed, &ends)
    }

    /// The guard that authenticates the one-time public key `pk` and its predecessor guard
    /// together: `BLAKE3(LINK || previous || pk)`.
    pub fn link(previous: Word, pk: Word) -> Word {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[LINK]);
        hasher.update(&previous);
        hasher.update(&pk);
        *hasher.finalize().as_bytes()
    }

    /// Consume this key and sign one message. The same key and message give the same signature.
    pub fn sign(self, message: &[u8]) -> Signature {
        let (public_seed, digest) = (self.public_seed(), Signature::spend_digest(message));
        for trial in 0..=u64::MAX {
            let mut counter = [0; 32];
            counter[24..].copy_from_slice(&trial.to_be_bytes());
            let digits =
                Signature::digits_of(&Signature::challenge(&public_seed, &digest, &counter));
            if Signature::has_target_sum(&digits) {
                return Signature {
                    public_key: self.public_key(),
                    public_seed,
                    chain_values: self.values(&public_seed, &digits),
                    counter,
                };
            }
        }
        panic!("exhausted all 2^64 fixed-sum signature counter trials");
    }

    /// The value of each chain at its digit, in order, whatever the sum of `digits`.
    // Only behind the feature: values for a second set of digits can reveal enough to forge.
    #[cfg(feature = "test-hooks")]
    pub fn chain_values(&self, digits: &[u8; Signature::CHAINS]) -> Vec<u8> {
        self.values(&self.public_seed(), digits)
    }

    /// The value of chain `chain` after `steps.end` steps, from `word`, its value after
    /// `steps.start` steps, under `public_seed`.
    pub(super) fn advance(
        public_seed: &Word,
        mut word: Word,
        chain: usize,
        steps: Range<usize>,
    ) -> Word {
        for step in steps {
            let key = blake3::derive_key(CHAIN_CONTEXT, &[chain as u8, step as u8]);
            word = Self::keyed_hash(&key, &[public_seed, &word]);
        }
        word
    }

    /// The commitment to `public_seed` and to `ends`, the chain ends in order: a public key.
    pub(super) fn compress(public_seed: &Word, ends: &[u8]) -> Word {
        Self::keyed_hash(&blake3::derive_key(COMPRESSION_CONTEXT, &[]), &[public_seed, ends])
    }

    /// Keyed BLAKE3 of `pieces`, one after the other, under `key`.
    pub(crate) fn keyed_hash(key: &Word, pieces: &[&[u8]]) -> Word {
        let mut hasher = blake3::Hasher::new_keyed(key);
        for piece in pieces {
            hasher.update(piece);
        }
        *hasher.finalize().as_bytes()
    }

    /// The value of each chain at its digit, in order, under `public_seed`: the chain values of a
    /// signature over a challenge with these digits.
    fn values(&self, public_seed: &Word, digits: &[u8; Signature::CHAINS]) -> Vec<u8> {
        let mut values = Vec::with_capacity(Signature::CHAINS * 32);
        for (chain, digit) in digits.iter().enumerate() {
            let value =
                Self::advance(public_seed, self.start(chain), chain, 0..usize::from(*digit));
            values.extend_from_slice(&value);
        }
        values
    }

    /// The start of chain `chain`, under the seed.
    fn start(&self, chain: usize) -> Word {
        Self::keyed_hash(&self.seed, &[&[START], &[chain as u8]])
    }

    /// The public seed, under the seed: what every hash of this key's signature starts with.
    fn public_seed(&self) -> Word {
        Self::keyed_hash(&self.seed, &[&[SEED]])
    }
}
