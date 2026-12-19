//! The key that makes one-time signatures: a seed and the chains it starts.

use kaa_devkit::wallet::Word;
use kaa_examples_sigscheme_ots_contract::Signature;

/// A single-use signing handle. Reconstructing it from a reused seed bypasses the type-level
/// protection.
///
/// A key is 32 secret bytes. The chain starts and the public seed are keyed BLAKE3 under them, each
/// under a byte of its own.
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
            let steps = 0..Signature::MAX_DIGIT;
            let end = Signature::advance(&public_seed, self.start(chain), chain, steps);
            ends.extend_from_slice(&end);
        }
        Signature::compress(&public_seed, &ends)
    }

    /// Consume this key and sign the 32 bytes `hash`. The same key and hash give the same
    /// signature.
    pub fn sign(self, hash: &Word) -> Signature {
        let public_seed = self.public_seed();
        for trial in 0..=u64::MAX {
            let mut counter = [0; 32];
            counter[24..].copy_from_slice(&trial.to_be_bytes());
            let digits = Signature::digits_of(&Signature::challenge(&public_seed, hash, &counter));
            if Signature::has_target_sum(&digits) {
                let chain_values = self.values(&public_seed, &digits);
                return Signature { public_seed, chain_values, counter };
            }
        }
        panic!("exhausted all 2^64 fixed-sum signature counter trials");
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
            let steps = 0..usize::from(*digit);
            let value = Signature::advance(public_seed, self.start(chain), chain, steps);
            values.extend_from_slice(&value);
        }
        values
    }

    /// The start of chain `chain`, under the seed.
    fn start(&self, chain: usize) -> Word {
        Self::keyed_hash(&self.seed, &[&[Self::START], &[chain as u8]])
    }

    /// The public seed, under the seed: what every hash of this key's signature starts with.
    fn public_seed(&self) -> Word {
        Self::keyed_hash(&self.seed, &[&[Self::SEED]])
    }

    /// What a chain start starts with under the seed.
    const START: u8 = 0x08;
    /// What the public seed is the hash of under the seed.
    const SEED: u8 = 0x09;
}
