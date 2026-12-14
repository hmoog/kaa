//! What a masked Schnorr sigscheme holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use kaa_devkit_wallet::{Result, Word};
use serde::{Deserialize, Serialize};

/// The tag of the commitment, the one tag of this crate: one byte, spelled here and in
/// [`SchnorrMaskedState::commitment`] only. In script, `key_commitment` of
/// `contracts/commitment.ag` spells the same byte, and so does `contracts/sigscheme.ag`, which
/// writes the commitment out. A format that changes gets a new byte, and a byte that is retired is
/// never used again.
const KEY: u8 = 0x01;

/// What a masked Schnorr sigscheme holds: the commitment to the key that spends it next,
/// [`SchnorrMaskedState::commitment`] of that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrMaskedState {
    /// The commitment to the x-only public key that spends the sigscheme next.
    pub commitment: Word,
}

impl SchnorrMaskedState {
    /// The state that commits to the x-only public key `key`.
    pub fn of_key(key: &Word) -> Self {
        Self { commitment: Self::commitment(key) }
    }

    /// `BLAKE3(KEY || key)`, all 32 bytes, with this crate's one-byte key tag: what a sigscheme
    /// holds for the x-only public key `key`. The script computes the same bytes, and so does
    /// `key_commitment` of `contracts/commitment.ag`.
    pub fn commitment(key: &Word) -> Word {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[KEY]);
        hasher.update(key);
        *hasher.finalize().as_bytes()
    }

    /// The state as the Argent runtime takes it, for code that builds a transaction with this
    /// controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { commitment: self.commitment }
    }

    /// Whether the commitment is nonzero. The script holds any 32 bytes. Zero is what a wallet
    /// writes when it forgot to write anything, and it is the commitment of no key anybody holds: a
    /// controller holding it never signs again.
    pub fn check(&self) -> Result<()> {
        if self.commitment == [0; 32] {
            return Err("a masked Schnorr sigscheme holds a nonzero commitment".into());
        }
        Ok(())
    }
}
