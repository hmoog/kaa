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
//! What differs:
//!
//! - **The tags.** kaspa-ots-chain tags each of its hashes with a string,
//!   such as `"KOC1/link"`. Here each is tagged with one byte of this
//!   package's own: a private constant below, spelled in one function and
//!   nowhere else in Rust. The three a script computes have a function of
//!   the same name in `contracts/ots.ag`, with the same byte, and this
//!   package's script, `contracts/sigscheme.ag`, writes the three out with
//!   the same bytes.
//! - **One tag for what a key signs.** In kaspa-ots-chain the digest is
//!   `BLAKE3("KOC2/msg" || salt || message)`, and this crate's message
//!   began with a tag of its own. Here the digest is
//!   `BLAKE3(SPEND || salt || message)` ([`spend_digest`]), and the message
//!   holds no tag.
//! - **One profile.** Only the profile this crate signs in is copied, the
//!   one kaspa-ots-chain calls KOC2. Its `sign_v2` and `verify_v2` are
//!   [`SigningKey::sign`] and [`verify`] here.
//! - **Names.** The hasher of the key commitment is `key_hasher`, and the
//!   nonce key and a salt trial have a function each (`nonce_key`,
//!   `salt`), where kaspa-ots-chain computes them in place.
//!
//! So the same seed gives another public key here than in
//! kaspa-ots-chain, and no signature of the one verifies under the other.

use kaa_account::Word;

pub const CHAINS: usize = 64;
pub const TARGET_SUM: u16 = 480;
pub const PROOF_BYTES: usize = CHAINS * 32;
const CHAIN_END: u8 = 15;

// The tags of this package. Each is one byte, no two are the same, and
// each is spelled in one function only. A format that changes gets a new
// byte, and a byte that is retired is never used again.
//
// A script computes these three too, with the same bytes: in the function
// of the same name in contracts/ots.ag (the key commitment in
// `recover_key`), for other packages, and written out in
// contracts/sigscheme.ag, this package's own script.
/// The digest a one-time key signs: [`spend_digest`].
const SPEND: u8 = 0x01;
/// A guard: [`link`].
const LINK: u8 = 0x02;
/// The commitment to the 64 chain ends, which is the public key:
/// [`key_hasher`].
const KEY: u8 = 0x03;
// Only the signer computes these, in keyed BLAKE3.
/// A chain start, under the key's seed: [`SigningKey::start`].
const START: u8 = 0x04;
/// The nonce key, under the key's seed: [`SigningKey::nonce_key`].
const NONCE: u8 = 0x05;
/// One salt trial, under the nonce key: [`salt`].
const SALT: u8 = 0x06;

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

/// The digest a one-time key signs for `message` under `salt`:
/// `BLAKE3(SPEND || salt || message)`. `contracts/sigscheme.ag` computes
/// the same bytes, and so does `spend_digest` of `contracts/ots.ag`.
pub fn spend_digest(salt: &Word, message: &[u8]) -> Word {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[SPEND]);
    hasher.update(salt);
    hasher.update(message);
    *hasher.finalize().as_bytes()
}

/// The 64 base-16 digits of a digest, the high nibble of each byte first.
/// A signature opens chain `i` at digit `i`.
pub fn digits_of(digest: &Word) -> [u8; CHAINS] {
    let mut digits = [0; CHAINS];
    for (&byte, pair) in digest.iter().zip(digits.as_chunks_mut::<2>().0) {
        pair[0] = byte >> 4;
        pair[1] = byte & 15;
    }
    digits
}

fn valid_sum(digits: &[u8; CHAINS]) -> bool {
    digits.iter().copied().map(u16::from).sum::<u16>() == TARGET_SUM
}

/// The hasher of the key commitment, `BLAKE3(KEY || end 0 || ... || end
/// 63)`, with the tag in it: the chain ends follow. `contracts/sigscheme.ag`
/// computes the commitment, and so does `recover_key` of
/// `contracts/ots.ag`.
fn key_hasher() -> blake3::Hasher {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[KEY]);
    hasher
}

/// Salt trial `attempt` under `nonce_key`.
fn salt(nonce_key: &Word, attempt: u64) -> Word {
    keyed_hash(nonce_key, &[&[SALT], &attempt.to_le_bytes()])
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

/// Authenticate this one-time public key and its predecessor guard
/// together: `BLAKE3(LINK || previous || pk)`. `contracts/sigscheme.ag`
/// computes the same bytes, and so does `link` of `contracts/ots.ag`.
pub fn link(previous: Word, pk: Word) -> Word {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[LINK]);
    hasher.update(&previous);
    hasher.update(&pk);
    *hasher.finalize().as_bytes()
}

pub fn verify(pk: Word, message: &[u8], sig: &Signature) -> bool {
    if sig.proof.len() != PROOF_BYTES {
        return false;
    }
    let digits = digits_of(&spend_digest(&sig.salt, message));
    if !valid_sum(&digits) {
        return false;
    }
    let mut recovered = key_hasher();
    for (state, digit) in sig.proof.as_chunks::<32>().0.iter().zip(digits) {
        recovered.update(&chain(*state, CHAIN_END - digit));
    }
    pk == *recovered.finalize().as_bytes()
}
