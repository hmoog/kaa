//! The one-time signature: fixed-sum, base-16 hash chains over BLAKE3.
//!
//! This is a copy of the signature of kaspa-ots-chain
//! (`github.com/michaelsutton/kaspa-ots-chain`), its `src/ots.rs` at commit
//! `1ceab42`. That project's `docs/cryptography.md` describes the
//! structure: BLAKE3 with 32-byte outputs, 64 chains that end after 15
//! steps, a digit sum of 480, a 32-byte salt, a proof of 2,048 bytes, the
//! keyed derivation of the chain starts, the nonce and the salt, the
//! commitment to the chain ends, and the link that chains guards. All of
//! that is kept here.
//!
//! What differs: only the profile this crate signs in is copied, the one
//! kaspa-ots-chain calls KOC2, so the functions that take a message domain
//! are folded into `sign` and `verify`, which kaspa-ots-chain calls
//! `sign_v2` and `verify_v2`. The hasher of the key commitment is called
//! `key_hasher`. The tags are kaspa-ots-chain's.
//!
//! `contracts/ots.ag` is the verifier in script.

use kaa_account::Word;

pub const CHAINS: usize = 64;
pub const TARGET_SUM: u16 = 480;
pub const PROOF_BYTES: usize = CHAINS * 32;
const MESSAGE_DOMAIN: &[u8] = b"KOC2/msg";
const CHAIN_END: u8 = 15;

/// A single-use signing handle. Reconstructing it from a reused seed bypasses
/// the type-level protection. A wallet must durably retire the key before release.
pub struct SigningKey {
    seed: Word,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub salt: Word,
    pub proof: Vec<u8>,
}

fn keyed_hash(key: &Word, pieces: &[&[u8]]) -> Word {
    let mut hasher = blake3::Hasher::new_keyed(key);
    for piece in pieces {
        hasher.update(piece);
    }
    *hasher.finalize().as_bytes()
}

fn chain(mut state: Word, steps: u8) -> Word {
    for _ in 0..steps {
        state = *blake3::hash(&state).as_bytes();
    }
    state
}

fn challenge(salt: &Word, transcript: &[u8]) -> [u8; CHAINS] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(MESSAGE_DOMAIN);
    hasher.update(salt);
    hasher.update(transcript);
    let digest = hasher.finalize();
    let mut digits = [0; CHAINS];
    for (&byte, pair) in digest.as_bytes().iter().zip(digits.as_chunks_mut::<2>().0) {
        pair[0] = byte >> 4;
        pair[1] = byte & 15;
    }
    digits
}

fn valid_sum(digits: &[u8; CHAINS]) -> bool {
    digits.iter().copied().map(u16::from).sum::<u16>() == TARGET_SUM
}

fn key_hasher() -> blake3::Hasher {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"KOC1/pk");
    hasher
}

impl SigningKey {
    /// Import 32 secret, uniformly random bytes dedicated to this key.
    pub fn from_seed(seed: Word) -> Self {
        Self { seed }
    }

    fn start(&self, index: u8) -> Word {
        keyed_hash(&self.seed, &[b"KOC1/start", &[index]])
    }

    pub fn public_key(&self) -> Word {
        let mut pk = key_hasher();
        for index in 0..CHAINS as u8 {
            pk.update(&chain(self.start(index), CHAIN_END));
        }
        *pk.finalize().as_bytes()
    }

    /// Consume this key and sign one message.
    pub fn sign(self, transcript: &[u8]) -> Signature {
        let nonce_key = keyed_hash(&self.seed, &[b"KOC1/nonce", transcript]);
        for attempt in 0..=u64::MAX {
            let salt = keyed_hash(&nonce_key, &[b"KOC1/trial", &attempt.to_le_bytes()]);
            let digits = challenge(&salt, transcript);
            if valid_sum(&digits) {
                let mut proof = Vec::with_capacity(PROOF_BYTES);
                for (index, digit) in digits.into_iter().enumerate() {
                    proof.extend_from_slice(&chain(self.start(index as u8), digit));
                }
                return Signature { salt, proof };
            }
        }
        panic!("exhausted all 2^64 fixed-sum signature nonce trials");
    }
}

/// Authenticate this one-time public key and its predecessor guard together.
pub fn link(previous: Word, pk: Word) -> Word {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"KOC1/link");
    hasher.update(&previous);
    hasher.update(&pk);
    *hasher.finalize().as_bytes()
}

pub fn verify(pk: Word, transcript: &[u8], sig: &Signature) -> bool {
    if sig.proof.len() != PROOF_BYTES {
        return false;
    }
    let digits = challenge(&sig.salt, transcript);
    if !valid_sum(&digits) {
        return false;
    }
    let mut recovered = key_hasher();
    for (state, digit) in sig.proof.as_chunks::<32>().0.iter().zip(digits) {
        recovered.update(&chain(*state, CHAIN_END - digit));
    }
    pk == *recovered.finalize().as_bytes()
}
