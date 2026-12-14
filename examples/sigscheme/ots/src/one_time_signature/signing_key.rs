//! The key that makes one-time signatures: a seed and the chains it starts.

use kaa_devkit_wallet::Word;

use crate::{
    Signature,
    one_time_signature::{CHAIN_END, KEY, LINK, NONCE, SALT, START},
};

/// A single-use signing handle. Reconstructing it from a reused seed bypasses the type-level
/// protection. A wallet must durably retire the key before release.
pub struct SigningKey {
    /// The 32 secret bytes every chain start and the nonce key derive from.
    seed: Word,
}

impl SigningKey {
    /// Import 32 secret, uniformly random bytes dedicated to this key.
    pub fn from_seed(seed: Word) -> Self {
        Self { seed }
    }

    /// The commitment to the 64 chain ends: the one-time public key.
    pub fn public_key(&self) -> Word {
        let mut pk = Self::key_hasher();
        for index in 0..Signature::CHAINS as u8 {
            pk.update(&Self::chain(self.start(index), CHAIN_END));
        }
        *pk.finalize().as_bytes()
    }

    /// The guard that authenticates the one-time public key `pk` and its predecessor guard
    /// together: `BLAKE3(LINK || previous || pk)`. `contracts/sigscheme.ag` computes the same
    /// bytes, and so does `link` of `contracts/ots.ag`.
    pub fn link(previous: Word, pk: Word) -> Word {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[LINK]);
        hasher.update(&previous);
        hasher.update(&pk);
        *hasher.finalize().as_bytes()
    }

    /// Consume this key and sign one message.
    pub fn sign(self, message: &[u8]) -> Signature {
        let nonce_key = self.nonce_key(message);
        for attempt in 0..=u64::MAX {
            let salt = Self::salt(&nonce_key, attempt);
            let digits = Signature::digits_of(&Signature::spend_digest(&salt, message));
            if Signature::has_target_sum(&digits) {
                return Signature { salt, proof: self.chain_values(&digits) };
            }
        }
        panic!("exhausted all 2^64 fixed-sum signature nonce trials");
    }

    /// The value of each chain at its digit, in order: the proof of a signature over a digest with
    /// these digits, whatever their sum. [`SigningKey::sign`] reveals them once, for one digest
    /// whose digits sum to 480. Values for a second set of digits can reveal enough to forge. Only
    /// tests call this, to make what an honest signer never would.
    #[doc(hidden)]
    pub fn chain_values(&self, digits: &[u8; Signature::CHAINS]) -> Vec<u8> {
        let mut proof = Vec::with_capacity(Signature::PROOF_LEN);
        for (index, digit) in digits.iter().enumerate() {
            proof.extend_from_slice(&Self::chain(self.start(index as u8), *digit));
        }
        proof
    }

    /// The start of chain `index`, under the seed.
    fn start(&self, index: u8) -> Word {
        Self::keyed_hash(&self.seed, &[&[START], &[index]])
    }

    /// The nonce key for `message`, under the seed: what the salt trials derive from.
    fn nonce_key(&self, message: &[u8]) -> Word {
        Self::keyed_hash(&self.seed, &[&[NONCE], message])
    }

    /// Salt trial `attempt` under `nonce_key`.
    fn salt(nonce_key: &Word, attempt: u64) -> Word {
        Self::keyed_hash(nonce_key, &[&[SALT], &attempt.to_le_bytes()])
    }

    /// The hasher of the key commitment, `BLAKE3(KEY || end 0 || ... || end 63)`, with the tag in
    /// it: the chain ends follow. `contracts/sigscheme.ag` computes the commitment, and so does
    /// `recover_key` of `contracts/ots.ag`.
    pub(super) fn key_hasher() -> blake3::Hasher {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[KEY]);
        hasher
    }

    /// `state` hashed `steps` times: a chain's value `steps` steps on.
    pub(super) fn chain(mut state: Word, steps: u8) -> Word {
        for _ in 0..steps {
            state = *blake3::hash(&state).as_bytes();
        }
        state
    }

    /// Keyed BLAKE3 of `pieces`, one after the other, under `key`.
    fn keyed_hash(key: &Word, pieces: &[&[u8]]) -> Word {
        let mut hasher = blake3::Hasher::new_keyed(key);
        for piece in pieces {
            hasher.update(piece);
        }
        *hasher.finalize().as_bytes()
    }
}
