//! The key that makes one-time signatures: a seed and the chains it
//! starts.
//!
//! Part of the copy of kaspa-ots-chain that `src/one_time_signature.rs`
//! describes, and outside KAA's license with it.

use kaa_account::Word;

use crate::{
    Signature,
    one_time_signature::{
        CHAIN_END, CHAINS, NONCE, PROOF_BYTES, START, chain, digits_of, key_hasher, keyed_hash, salt, spend_digest, valid_sum,
    },
};

/// A single-use signing handle. Reconstructing it from a reused seed bypasses
/// the type-level protection. A wallet must durably retire the key before release.
pub struct SigningKey {
    seed: Word,
}

impl SigningKey {
    /// Import 32 secret, uniformly random bytes dedicated to this key.
    pub fn from_seed(seed: Word) -> Self {
        Self { seed }
    }

    fn start(&self, index: u8) -> Word {
        keyed_hash(&self.seed, &[&[START], &[index]])
    }

    fn nonce_key(&self, message: &[u8]) -> Word {
        keyed_hash(&self.seed, &[&[NONCE], message])
    }

    pub fn public_key(&self) -> Word {
        let mut pk = key_hasher();
        for index in 0..CHAINS as u8 {
            pk.update(&chain(self.start(index), CHAIN_END));
        }
        *pk.finalize().as_bytes()
    }

    /// Consume this key and sign one message.
    pub fn sign(self, message: &[u8]) -> Signature {
        let nonce_key = self.nonce_key(message);
        for attempt in 0..=u64::MAX {
            let salt = salt(&nonce_key, attempt);
            let digits = digits_of(&spend_digest(&salt, message));
            if valid_sum(&digits) {
                return Signature { salt, proof: self.chain_values(&digits) };
            }
        }
        panic!("exhausted all 2^64 fixed-sum signature nonce trials");
    }

    /// The value of each chain at its digit, in order: the proof of a
    /// signature over a digest with these digits, whatever their sum.
    /// [`SigningKey::sign`] reveals them once, for one digest whose digits
    /// sum to 480. Values for a second set of digits can reveal enough to
    /// forge. Only tests call this, to make what an honest signer never
    /// would.
    #[doc(hidden)]
    pub fn chain_values(&self, digits: &[u8; CHAINS]) -> Vec<u8> {
        let mut proof = Vec::with_capacity(PROOF_BYTES);
        for (index, digit) in digits.iter().enumerate() {
            proof.extend_from_slice(&chain(self.start(index as u8), *digit));
        }
        proof
    }
}
